//! Cross-check bounded summaries without assuming that the host saw raw IQ.
use super::{LONG, Read, Result, Row, Write, fields};
type Records = [Row; LONG.len()];

fn check_trial(rows: &[Row], base: u32, n: u32, delay: u32, feeds: u32) -> Result<()> {
    let [
        segments,
        reused,
        pairs,
        elapsed,
        wraps,
        cursor,
        gaps,
        denied,
        clean,
        observed,
        strokes,
    ] = rows[0];
    let [
        slack,
        tightest,
        peak,
        slowest,
        checks,
        cause,
        at,
        fault_bank,
        lag,
        short,
        long,
    ] = rows[1];
    let [
        id,
        bank,
        start,
        end,
        count,
        flags,
        begin,
        work,
        free,
        cut,
        poll,
    ] = rows[2];
    let miss = delay == 245;
    if segments != n
        || reused != n - 2
        || !(n * 9600..=n * 11000).contains(&pairs)
        || !(n * 580..=n * 812).contains(&elapsed)
        || pairs.abs_diff(16 * elapsed) > 128
        || wraps != pairs / 16384
        || cursor != pairs % 16384
        || gaps != 0
        || denied != u32::from(miss)
        || clean != 1
        || observed != n
        || strokes != feeds
        || lag != delay
        || checks != n - 1
        || !(1..n).contains(&tightest)
        || !(1..=n).contains(&slowest)
        || !(580..=812).contains(&short)
        || !(short..=812).contains(&long)
        || !(n * short..=n * long).contains(&elapsed)
        || !(1..=50000).contains(&peak)
    {
        return Err(format!("bad endurance totals for {base}").into());
    }
    if id != base + tightest - 1
        || bank != (tightest - 1) % 2
        || start >= 16384
        || !(9600..=11000).contains(&count)
        || (start + count) % 16384 != end
        || flags != 3
        || !(tightest * short..=tightest * long).contains(&cut)
        || !(cut + 580..=cut + 800).contains(&poll)
        || poll > elapsed
        || !(cut..poll).contains(&begin)
        || !(1..=peak).contains(&work)
        || (tightest == slowest && work != peak)
        || !(begin + work..=elapsed + 50000).contains(&free)
        || slack != poll.saturating_sub(free)
    {
        return Err(format!("bad margin witness for {base}").into());
    }
    let offset = (16 * cut) % 16384;
    let distance = end.abs_diff(offset);
    if distance.min(16384 - distance) > 128 {
        return Err("cursor/timer disagreement".into());
    }
    if miss {
        if [cause, at, fault_bank, tightest, slowest, slack] != [2, 33, 0, 33, 33, 0]
            || work <= delay
            || begin + work <= elapsed
            || elapsed - poll > 12
        {
            return Err("late reader not confirmed at first fault".into());
        }
    } else if cause != 0
        || at != 0
        || fault_bank != 0
        || slack == 0
        || work <= delay
        || peak >= long
        || (delay > 0 && slack > 60)
    {
        return Err("unexpected deadline or fault".into());
    }
    Ok(())
}

fn verify(rows: &Records) -> Result<()> {
    check_trial(&rows[..3], 1001, 4096, 0, 7)?;
    check_trial(&rows[3..6], 10001, 64, 175, 0)?;
    check_trial(&rows[6..9], 20001, 34, 245, 0)?;
    check_trial(&rows[9..12], 30001, 128, 0, 0)?;
    if rows[4][0] >= rows[1][0] {
        return Err("delay contrast".into());
    }
    checkpoints(rows, 4096)
}
pub(crate) fn delivery(
    link: &mut (impl Read + Write),
    received: Option<[u32; 2]>,
    rate: bool,
) -> Result<()> {
    if fields::<11>(link, "RGPATH")? != [2, 0, 1, 1, 16384, 10240, 16, 7, 1, 1, 1] {
        return Err("delivery path failed".into());
    }
    let mut rows = Records::default();
    for i in [0, 1, 2, 12, 13] {
        rows[i] = fields(link, LONG[i])?;
        if fields::<11>(link, LONG[i])? != rows[i] {
            return Err("unstable delivery report".into());
        }
    }
    if received.is_some_and(|v| v != rows[0][2..4]) {
        return Err("delivery run mismatch".into());
    }
    let n = if rate {
        slos_ipc::delivery::RATE_SEGMENTS
    } else {
        4096
    };
    check_trial(&rows[..3], 1001, n, 0, n / 512 - 1)?;
    checkpoints(&rows, n)
}
fn checkpoints(rows: &Records, n: u32) -> Result<()> {
    let step = n / 8;
    let totals = rows[12];
    let times = rows[13];
    if totals[8..] != [step, n, 16384]
        || times[8..] != [step, n, n / 512 - 1]
        || totals[7] != rows[0][2]
        || times[7] != rows[0][3]
    {
        return Err("inconsistent checkpoints or delay contrast".into());
    }
    let mut last = (0, 0);
    for (&pairs, &time) in totals[..8].iter().zip(&times) {
        if !(last.0 + step * 9600..=last.0 + step * 11000).contains(&pairs)
            || !(last.1 + step * rows[1][9]..=last.1 + step * rows[1][10]).contains(&time)
            || pairs.abs_diff(16 * time) > 128
            || (pairs - last.0).abs_diff(16 * (time - last.1)) > 256
        {
            return Err("inconsistent checkpoint interval".into());
        }
        last = (pairs, time);
    }
    Ok(())
}
fn result(rows: &Records) -> String {
    format!(
        "ENDURANCE segments=4096 reused=4094 pairs={} span_us={} peak_us={} min_slack_us={} near_slack_us={} first_busy=33 recovery=128 index_gaps=0 raw_export=0 rf=0",
        rows[0][2], rows[0][3], rows[1][2], rows[1][0], rows[4][0]
    )
}
pub(super) fn check(link: &mut (impl Read + Write)) -> Result<()> {
    let mut rows = Records::default();
    for (key, row) in LONG.into_iter().zip(&mut rows) {
        *row = fields(link, key)?
    }
    for (key, row) in LONG.into_iter().zip(rows) {
        if fields::<11>(link, key)? != row {
            return Err("unstable endurance cache".into());
        }
    }
    verify(&rows)?;
    println!("{}", result(&rows));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::tests::parse_keys;
    const BOOTS: [&str; 6] = [
        include_str!("../../../verification/v16/ring.txt"),
        include_str!("../../../verification/v16/ring2.txt"),
        include_str!("../../../verification/v16/ring3.txt"),
        include_str!("../../../verification/v16/ring4.txt"),
        include_str!("../../../verification/v16/ring5.txt"),
        include_str!("../../../verification/v16/ring6.txt"),
    ];

    #[test]
    fn reproduce_endurance() {
        let mut totals = [0u64; 6];
        for log in BOOTS {
            let rows = parse_keys(log, LONG);
            verify(&rows).unwrap();
            let line = result(&rows);
            assert_eq!(log.lines().filter(|&s| s == line).count(), 1);
            let r = rows[0];
            for (slot, field) in totals.iter_mut().zip([r[0], r[1], r[2], r[3], r[4], r[10]]) {
                *slot += u64::from(field);
            }
            println!(
                "{} {} {} {} {} {} {} {} {} {} {}",
                r[2],
                r[3],
                r[4],
                rows[1][2],
                rows[1][0],
                rows[4][0],
                rows[7][2],
                rows[8][8] - rows[8][10],
                rows[9][2],
                rows[9][3],
                rows[10][0]
            );
        }
        println!("segments, reuse, pairs, summed durations, wraps, feeds: {totals:?}");
    }

    #[test]
    fn replay_board_segments_through_constant_space_audit() {
        use slos_rt::ring::audit::{Audit, Failure};
        for log in BOOTS {
            let records = parse_keys(log, crate::ring::EXTRA);
            for (base, summary, segments) in [
                (1, records[1], &records[2..18]),
                (101, records[18], &records[19..]),
            ] {
                let mut audit = Audit::default();
                for (i, &row) in segments.iter().enumerate() {
                    assert_eq!(audit.validate(&row, base), Ok(()));
                    audit.record(row, base, segments.get(i + 1).map(|r| r[10]));
                }
                let s = audit.summary();
                assert_eq!(
                    [s.segments, s.total, s.gaps],
                    [summary[0], summary[2], summary[4]]
                );
                assert_eq!(s.end, s.total % 16384);
                assert_eq!(s.wraps, s.total / 16384);
                assert_eq!(s.checks, s.segments - 1);
                assert_eq!(s.peak, segments.iter().map(|r| r[7]).max().unwrap());
                assert_eq!(
                    s.min_slack,
                    segments
                        .windows(2)
                        .map(|w| w[1][10].saturating_sub(w[0][8]))
                        .min()
                        .unwrap()
                );
                // Only the live controller observes the failed reservation.
                // Replaying timestamps alone can establish a missed deadline.
                assert_eq!(
                    s.first,
                    if base == 101 {
                        Some((Failure::Deadline, 1))
                    } else {
                        None
                    }
                );
            }
        }
    }

    #[test]
    fn reject_forged_endurance_evidence() {
        let rows = parse_keys(BOOTS[0], LONG);
        for (r, c, wrong) in [
            (0, 0, 4095),
            (0, 1, 4095),
            (0, 4, 0),
            (0, 6, 1),
            (0, 8, 0),
            (0, 10, 8),
            (1, 0, 0),
            (1, 4, 4096),
            (1, 5, 2),
            (2, 1, 1 - rows[2][1]),
            (2, 8, rows[2][10]),
            (3, 7, 1),
            (4, 8, 0),
            (5, 7, 174),
            (6, 7, 0),
            (6, 9, 33),
            (7, 5, 0),
            (7, 6, 32),
            (7, 7, 1),
            (8, 6, rows[8][10]),
            (9, 1, 125),
            (9, 8, 0),
            (10, 5, 2),
            (11, 0, rows[2][0]),
            (12, 3, rows[12][2]),
            (12, 7, rows[12][7] - 1),
            (13, 2, rows[13][2] + 32),
            (13, 10, 8),
        ] {
            let mut changed = rows;
            changed[r][c] = wrong;
            assert!(verify(&changed).is_err(), "accepted row {r} field {c}");
        }
        for r in 0..rows.len() {
            for c in 0..11 {
                let mut changed = rows;
                changed[r][c] = u32::MAX;
                assert!(verify(&changed).is_err(), "accepted max row {r} field {c}");
            }
        }
    }
}
