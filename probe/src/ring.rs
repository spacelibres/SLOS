//! Cached, finite two-bank trials. No RF lock or stream claim.
use super::{Read, Result, Write, ask, fields};
pub(super) const KEYS: [&str; 8] = [
    "RGPATH", "RGTIME", "RGFIRST", "RGSECOND", "RGRUN", "RGTHIRD", "RGFOURTH", "RGREPEAT",
];
pub(crate) mod endurance;
mod reuse;
pub(super) const LONG: [&str; 14] = [
    "RGLONG",
    "RGLONGTIME",
    "RGLONGEDGE",
    "RGNEAR",
    "RGNEARTIME",
    "RGNEAREDGE",
    "RGMISS",
    "RGMISSTIME",
    "RGMISSEDGE",
    "RGBACK",
    "RGBACKTIME",
    "RGBACKEDGE",
    "RGCOUNTS",
    "RGSTAMPS",
];
pub(super) const EXTRA: [&str; 21] = [
    "RGBENCH", "RGFAST", "RGSEGA", "RGSEGB", "RGSEGC", "RGSEGD", "RGSEGE", "RGSEGF", "RGSEGG",
    "RGSEGH", "RGSEGI", "RGSEGJ", "RGSEGK", "RGSEGL", "RGSEGM", "RGSEGN", "RGSEGO", "RGSEGP",
    "RGLATE", "RGSLOWA", "RGSLOWB",
];
type Row = [u32; 11];
type Rows = [Row; 8];

fn verify(rows: &Rows) -> Result<[u32; 3]> {
    if rows[0] != [1, 0, 1, 2, 16384, 10240, 16, 7, 1, 1, 1] {
        return Err("ring preconditions or cleanup failed".into());
    }
    let t = rows[1];
    if t[8..] != [4, 4096, 1]
        || t[..4].iter().any(|x| !(254..=266).contains(x))
        || t[4..7].iter().any(|x| !(1..=50000).contains(x))
        || t[..7].iter().sum::<u32>() != t[7]
    {
        return Err("snapshot times inconsistent".into());
    }
    let mut total = 0;
    let mut run_us = 0;
    for [a, b, run] in rows[2..].as_chunks::<3>().0 {
        for &[first, end, n, written, i, q, rails, nz, cpu, begin, work] in [a, b] {
            if first >= 16384
                || end >= 16384
                || !(9600..=11000).contains(&n)
                || (first + n) % 16384 != end
                || written != n
                || !(1..n).contains(&i)
                || !(1..n).contains(&q)
                || rails != 0
                || nz > n
                || i.max(q) > 2 * nz
                || cpu != 1
                || begin > 50000
                || !(1..=50000).contains(&work)
            {
                return Err("invalid consumer bank".into());
            }
        }
        let [
            initial,
            one,
            two,
            swap,
            stop,
            count,
            busy,
            live,
            cleared,
            restored,
            done,
        ] = *run;
        if [busy, live, cleared, restored, done] != [1; 5]
            || initial > 128
            || !(10240..=10800).contains(&one)
            || !(10240..=10800).contains(&two)
            || !(580..=800).contains(&swap)
            || !(1200..=1500).contains(&stop)
            || !(580..=800).contains(&(stop - swap))
            || a[0] != 0
            || a[1] != b[0]
            || count != a[2] + b[2]
            || count != 16384 + b[1]
            || count.abs_diff(16 * stop) > 128
            || a[2].abs_diff(16 * swap) > 128
            || a[2].abs_diff(initial + one) > 128
            || count.abs_diff(initial + one + two) > 128
            || !(swap..stop).contains(&a[9])
            || a[9] + a[10] <= stop
            || b[9] < a[9] + a[10]
        {
            return Err("ring boundary, timing or backpressure failure".into());
        }
        total += count;
        run_us += stop;
    }
    Ok([t[4..7].iter().sum(), total, run_us])
}

pub(super) fn check(link: &mut (impl Read + Write)) -> Result<()> {
    let mut rows = [[0; 11]; 8];
    for (key, row) in KEYS.into_iter().zip(&mut rows) {
        *row = fields(link, key)?
    }
    for (key, row) in KEYS.into_iter().zip(rows) {
        if fields::<11>(link, key)? != row {
            return Err("ring cache changed".into());
        }
    }
    for key in ["RGSTART", "RGRUN 1", "RGSET", "TX", "TUNE", "WRITEREG"] {
        if ask(link, key.as_bytes())? != "ERR DENIED" {
            return Err("ring mutation accepted".into());
        }
    }
    endurance::check(link)?;
    reuse::check(link)?;
    let [gaps, total, elapsed] = verify(&rows)?;
    println!(
        "RING trials=2 pairs={total} span_us={elapsed} snapshot_gap_sum_us={gaps} reuse_denied=2 sustained=0 rf=0"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOOTS: [&str; 6] = [
        include_str!("../../verification/v14/ring.txt"),
        include_str!("../../verification/v14/ring2.txt"),
        include_str!("../../verification/v14/ring3.txt"),
        include_str!("../../verification/v14/ring4.txt"),
        include_str!("../../verification/v14/ring5.txt"),
        include_str!("../../verification/v14/ring6.txt"),
    ];

    pub(super) fn parse_keys<const N: usize>(log: &str, keys: [&str; N]) -> [Row; N] {
        keys.map(|key| {
            let mut rows = log
                .lines()
                .filter_map(|line| line.strip_prefix(key)?.strip_prefix(' '));
            let first = rows.next().unwrap();
            assert_eq!(rows.next(), Some(first));
            assert_eq!(rows.next(), None);
            let mut fields = first.split_whitespace();
            let row = std::array::from_fn(|_| fields.next().unwrap().parse().unwrap());
            assert_eq!(fields.next(), None);
            row
        })
    }

    #[test]
    fn reproduce_ring() {
        let mut sum = [0; 3];
        let mut work = Vec::new();
        let mut budget = Vec::new();
        let mut trials = Vec::new();
        for log in BOOTS {
            let rows = parse_keys(log, KEYS);
            let [gap, pairs, elapsed] = verify(&rows).unwrap();
            assert!(log.lines().any(|line| line == format!("RING trials=2 pairs={pairs} span_us={elapsed} snapshot_gap_sum_us={gap} reuse_denied=2 sustained=0 rf=0")));
            sum[0] += gap;
            sum[1] += pairs;
            sum[2] += elapsed;
            for [a, b, run] in rows[2..].as_chunks::<3>().0 {
                work.extend([a[10], b[10]]);
                budget.push(run[4] - run[3]);
                trials.push(run[5]);
            }
            println!(
                "durations and gaps {:?}, counts {} {} elapsed {elapsed}",
                &rows[1][..7],
                rows[4][5],
                rows[7][5]
            );
        }
        work.sort_unstable();
        budget.sort_unstable();
        trials.sort_unstable();
        println!("totals {sum:?}, work {work:?}, second bank time {budget:?}, trials {trials:?}");
    }

    #[test]
    fn reject_corrupt_metadata_and_unobserved_backpressure() {
        let rows = parse_keys(BOOTS[0], KEYS);
        for (r, c, wrong) in [
            (0, 8, 0),
            (1, 0, 0),
            (1, 4, 0),
            (1, 7, 1),
            (2, 3, 0),
            (2, 4, 0),
            (2, 5, 0),
            (2, 6, 1),
            (2, 7, 0),
            (2, 8, 0),
            (2, 9, rows[4][4]),
            (2, 10, 1),
            (3, 9, rows[2][9]),
            (4, 3, 579),
            (4, 4, 1501),
            (4, 5, 0),
            (4, 6, 0),
            (4, 7, 0),
            (5, 0, 1),
            (6, 1, 0),
            (7, 8, 0),
            (7, 9, 0),
            (7, 10, 0),
        ] {
            let mut bad = rows;
            bad[r][c] = wrong;
            assert!(verify(&bad).is_err(), "accepted row {r} column {c}");
        }
        for r in 0..8 {
            for c in 0..11 {
                let mut bad = rows;
                bad[r][c] = u32::MAX;
                assert!(verify(&bad).is_err(), "accepted max in row {r} column {c}");
            }
        }
        // Each bank is individually valid, but the handoff skips or duplicates one index.
        for offset in [-1, 1] {
            let mut bad = rows;
            bad[3][0] = bad[3][0].checked_add_signed(offset).unwrap();
            bad[3][2] = bad[3][2].checked_add_signed(-offset).unwrap();
            bad[3][3] = bad[3][2];
            bad[3][7] = bad[3][2];
            bad[4][5] = bad[2][2] + bad[3][2];
            assert!(verify(&bad).is_err());
        }
    }
}
