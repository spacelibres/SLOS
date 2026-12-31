//! Independent reconstruction of the two post-control runs.
use super::{EXTRA, Read, Result, Row, Write, fields};
type Rows = [Row; EXTRA.len()];

#[derive(Debug, PartialEq)]
struct Metrics {
    pairs: u32,
    elapsed: u32,
    peak: u32,
    min_slack: u32,
}
fn trial(summary: Row, segments: &[Row], late: bool) -> Result<Metrics> {
    let (base, expected, reuses, lag) = if late {
        (101, 2, 0, 1000)
    } else {
        (1, 16, 14, 0)
    };
    let mut prior = 0;
    let mut total = 0;
    let mut peak = 0;
    let mut slack = u32::MAX;
    let mut cut = 0;
    let mut previous_end = 0;
    if segments.len() != expected {
        return Err("segment count".into());
    }
    for (
        i,
        &[
            id,
            bank,
            start,
            end,
            count,
            flags,
            begin,
            work,
            free,
            switched,
            poll,
        ],
    ) in segments.iter().enumerate()
    {
        if id != base + i as u32
            || bank != (i % 2) as u32
            || start != prior
            || end >= 16384
            || !(9600..=11000).contains(&count)
            || (start + count) % 16384 != end
            || flags != 3
            || !(cut + 580..=cut + 800).contains(&poll)
            || !(poll..=poll + 12).contains(&switched)
            || count.abs_diff(16 * (switched - cut)) > 128
            || !(switched..=50000).contains(&begin)
            || begin < previous_end
            || !(1..=50000).contains(&work)
            || !(begin + work..=50000).contains(&free)
        {
            return Err(format!("invalid handoff {id}").into());
        }
        prior = end;
        cut = switched;
        previous_end = begin + work;
        total += count;
        peak = peak.max(work);
        if let Some(next) = segments.get(i + 1) {
            let deadline = next[10];
            if late {
                if work < lag || begin >= deadline || previous_end <= next[9] {
                    return Err("delay did not span stop".into());
                }
            } else {
                if free >= deadline {
                    return Err("late consumer".into());
                }
                slack = slack.min(deadline - free);
            }
        }
    }
    if summary
        != [
            expected as u32,
            reuses,
            total,
            cut,
            0,
            u32::from(late),
            lag,
            1,
            1,
            1,
            1,
        ]
        || total.abs_diff(16 * cut) > 128
        || total % 16384 != prior
    {
        return Err("mismatched run or cleanup".into());
    }
    Ok(Metrics {
        pairs: total,
        elapsed: cut,
        peak,
        min_slack: if late { 0 } else { slack },
    })
}
fn verify(rows: &Rows) -> Result<Metrics> {
    let b = rows[0];
    if b[0] != 4096
        || b[1..=4].iter().any(|t| !(1..=50000).contains(t))
        || b[1..=4].iter().sum::<u32>() != b[5]
        || b[6] != 4096
        || !(1..4096).contains(&b[7])
        || !(1..4096).contains(&b[8])
        || b[9..] != [0, 1]
    {
        return Err("bad component benchmark".into());
    }
    trial(rows[18], &rows[19..], true)?;
    trial(rows[1], &rows[2..18], false)
}

pub(super) fn check(link: &mut (impl Read + Write)) -> Result<()> {
    let mut rows = Rows::default();
    for (key, row) in EXTRA.into_iter().zip(&mut rows) {
        *row = fields(link, key)?;
    }
    for (key, row) in EXTRA.into_iter().zip(rows) {
        if fields::<11>(link, key)? != row {
            return Err("unstable reuse cache".into());
        }
    }
    let Metrics {
        pairs,
        elapsed,
        peak,
        min_slack,
    } = verify(&rows)?;
    println!(
        "REUSE segments=16 reused=14 pairs={pairs} span_us={elapsed} peak_us={peak} min_slack_us={min_slack} index_gaps=0 delay_denied=1 sustained=0 rf=0"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::{KEYS, tests::parse_keys};
    const BOOTS: [&str; 6] = [
        include_str!("../../../verification/v15/ring.txt"),
        include_str!("../../../verification/v15/ring2.txt"),
        include_str!("../../../verification/v15/ring3.txt"),
        include_str!("../../../verification/v15/ring4.txt"),
        include_str!("../../../verification/v15/ring5.txt"),
        include_str!("../../../verification/v15/ring6.txt"),
    ];
    #[test]
    fn reproduce_reuse() {
        let mut total = 0;
        let mut span = 0;
        let mut late = 0;
        let mut controls = 0;
        let mut work = Vec::new();
        let mut margins = Vec::new();
        let mut baseline = Vec::new();
        let mut injected = Vec::new();
        for log in BOOTS {
            let full = parse_keys(log, KEYS);
            controls += crate::ring::verify(&full).unwrap()[1];
            baseline.extend([full[2][10], full[3][10], full[5][10], full[6][10]]);
            let rows = parse_keys(log, EXTRA);
            let m = verify(&rows).unwrap();
            let Metrics {
                pairs,
                elapsed,
                peak,
                min_slack,
            } = m;
            assert!(log.lines().any(|line|line==format!("REUSE segments=16 reused=14 pairs={pairs} span_us={elapsed} peak_us={peak} min_slack_us={min_slack} index_gaps=0 delay_denied=1 sustained=0 rf=0")));
            println!(
                "{m:?} costs {:?} delayed {} late_work {} full {}",
                &rows[0][1..6],
                rows[18][2],
                rows[19][7],
                full[4][5] + full[7][5]
            );
            total += m.pairs;
            span += m.elapsed;
            late += rows[18][2];
            injected.push(rows[19][7]);
            work.extend(rows[2..18].iter().map(|r| r[7]));
            margins.extend(rows[2..18].windows(2).map(|ab| ab[1][10] - ab[0][8]));
        }
        println!("pairs {total} time {span} delayed {late} controls {controls}");
        for (name, values) in [
            ("work", work),
            ("slack", margins),
            ("baseline", baseline),
            ("injected", injected),
        ] {
            println!(
                "{} {} values {}..{}",
                name,
                values.len(),
                values.iter().min().unwrap(),
                values.iter().max().unwrap()
            );
        }
    }

    #[test]
    fn reject_ambiguous_or_fabricated_reuse() {
        let rows = parse_keys(BOOTS[0], EXTRA);
        for (r, c, v) in [
            (0, 1, 0),
            (0, 5, 1),
            (0, 9, 1),
            (1, 1, 15),
            (1, 4, 1),
            (1, 7, 0),
            (1, 8, 0),
            (2, 0, 2),
            (2, 1, 1),
            (2, 5, 1),
            (2, 8, rows[3][10]),
            (3, 2, rows[2][3] + 1),
            (3, 2, rows[2][3] - 1),
            (4, 6, rows[4][9] - 1),
            (8, 4, 10000),
            (12, 10, rows[12][9] + 1),
            (17, 8, rows[17][6]),
            (18, 5, 0),
            (18, 6, 0),
            (19, 7, 999),
            (20, 6, rows[19][6]),
        ] {
            let mut bad = rows;
            bad[r][c] = v;
            assert!(verify(&bad).is_err(), "accepted {r} {c}");
        }
        for r in 0..rows.len() {
            for c in 0..11 {
                let mut bad = rows;
                bad[r][c] = u32::MAX;
                assert!(verify(&bad).is_err(), "accepted max {r} {c}");
            }
        }
        let mut bad = rows;
        bad.swap(5, 6);
        assert!(verify(&bad).is_err());
    }
}
