//! Check state retention, single-trigger coverage and comparative
//! baseband response. No calibration or physical source is assumed.
use super::{Read, Result, Write, fields, moments};
pub(crate) const KEYS: [&str; 18] = [
    "RXHLOW",
    "RXHLSTART",
    "RXHLFIX",
    "RXHHIGH",
    "RXHHSTART",
    "RXHHFIX",
    "RXGA",
    "RXGB",
    "RXGC",
    "RXGD",
    "RXGE",
    "RXGF",
    "RXGG",
    "RXGEND",
    "RXGSET",
    "RXGLEN",
    "RXLONG",
    "RXLONGIQ",
];
type Row = [u32; 11];
type Rows = [Row; 18];
struct Report {
    old: [f64; 2],
    fixed: [f64; 2],
    ratios: [f64; 2],
    held: [f64; 2],
}
fn stats([n, a, b, c, d, e, f, g, h, i, q]: Row, single: bool) -> Result<[(f64, f64); 2]> {
    let edges = if single { 1..=4095 } else { 4..=4092 };
    if n != 4096 || !edges.contains(&i) || !edges.contains(&q) {
        return Err("invalid burst edges".into());
    }
    Ok([moments([a, b, c, d])?, moments([e, f, g, h])?])
}
fn verify(r: &Rows, start: &Row) -> Result<Report> {
    if r[14] != [1, 240, 272, 1, 33, 33, 1, 1, 33, 33, 1]
        || r[15][8..] != [8, 4096, 1]
        || r[15][..8].iter().any(|us| !(254..=266).contains(us))
    {
        return Err("RX control order or elapsed time".into());
    }
    let boot = stats(*start, false)?;
    let mut history = [[0.; 2]; 6];
    for (dst, row) in history.iter_mut().zip(r) {
        *dst = stats(*row, false)?.map(|x| x.0);
    }
    let mut old = [0.; 2];
    let mut fixed = [0.; 2];
    for axis in 0..2 {
        let [low, lo_start, lo_fix, high, hi_start, hi_fix] = history.map(|v| v[axis]);
        old[axis] = hi_start - lo_start;
        fixed[axis] = (hi_fix - lo_fix).abs();
        if (low - lo_start).abs() > 2.
            || (high - hi_start).abs() > 2.
            || old[axis] < 24.
            || fixed[axis] > 2.
            || (lo_fix - boot[axis].0).abs() > 2.
            || (hi_fix - boot[axis].0).abs() > 2.
        {
            return Err("RX history test or midpoint recovery".into());
        }
    }
    let mut ratios = [0.; 2];
    for (batch, ratio) in r[6..14].as_chunks::<4>().0.iter().zip(&mut ratios) {
        let mut power = [0.; 2];
        for (index, row) in batch.iter().enumerate() {
            let [(.., i), (.., q)] = stats(*row, true)?;
            // Subtract each window's own DC before combining its two variances.
            power[usize::from(matches!(index, 1 | 2))] += i * i + q * q;
        }
        *ratio = power[1] / power[0];
        if *ratio < 1.10 {
            return Err("RX word contrast below trial threshold".into());
        }
    }
    let d = r[16];
    if !matches!(
        d,
        [
            2,
            463,
            65536,
            1,
            254..=266,
            4096,
            1..=4095,
            1..=4095,
            0,
            1,
            0..=4096
        ]
    ) || d[6..8] != r[17][9..]
        || d[6].max(d[7]) > 2 * d[10]
    {
        return Err("RX long window coverage".into());
    }
    let held = stats(r[17], true)?.map(|x| x.0);
    if held.iter().any(|x| x.abs() > 2.) {
        return Err("RX long window residual".into());
    }
    Ok(Report {
        old,
        fixed,
        ratios,
        held,
    })
}
pub(super) fn check(link: &mut (impl Read + Write), start: &Row) -> Result<()> {
    let mut rows = [[0; 11]; 18];
    for (key, row) in KEYS.into_iter().zip(&mut rows) {
        *row = fields(link, key)?;
    }
    for (key, row) in KEYS.into_iter().zip(rows) {
        if fields::<11>(link, key)? != row {
            return Err("RX history cache changed".into());
        }
    }
    let Report {
        old,
        fixed,
        ratios,
        held,
    } = verify(&rows, start)?;
    println!(
        "HISTORY old={:.4?} fixed={:.4?} variance_ratios={:.4?} held={:.4?} rf=0",
        old, fixed, ratios, held
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOGS: [&str; 6] = [
        include_str!("../../../verification/v13/rx.txt"),
        include_str!("../../../verification/v13/rx2.txt"),
        include_str!("../../../verification/v13/rx3.txt"),
        include_str!("../../../verification/v13/rx4.txt"),
        include_str!("../../../verification/v13/rx5.txt"),
        include_str!("../../../verification/v13/rx6.txt"),
    ];

    fn load(log: &str) -> (Rows, Row) {
        let parse = |key: &str| -> Row {
            let mut lines = log
                .lines()
                .filter_map(|s| s.strip_prefix(key)?.strip_prefix(' '));
            let first = lines.next().unwrap();
            assert_eq!(lines.next(), Some(first));
            assert_eq!(lines.next(), None);
            first
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap()
        };
        (KEYS.map(parse), parse("RXSTATS"))
    }

    #[test]
    fn reproduce_history_and_gain_contrast() {
        for log in LOGS {
            let (rows, start) = load(log);
            let v = verify(&rows, &start).unwrap();
            // Independent integer calculation of both ABBA comparisons.
            for (batch, ratio) in rows[6..14].as_chunks::<4>().0.iter().zip(v.ratios) {
                let [a, b, c, d] = batch.map(|r| {
                    let var = |k: usize| 4096 * u64::from(r[k + 1]) - u64::from(r[k]).pow(2);
                    var(3) + var(7)
                });
                assert!(10 * (b + c) >= 11 * (a + d));
                assert!((ratio - (b + c) as f64 / (a + d) as f64).abs() < 1e-12);
            }
            println!(
                "pre={:.6?} post={:.6?} ratios={:.6?} held={:.6?}",
                v.old, v.fixed, v.ratios, v.held
            );
        }
    }

    #[test]
    fn reject_damaged_or_swapped_records() {
        let (rows, start) = load(LOGS[0]);
        for (r, c, x) in [
            (0, 0, 4095),
            (3, 9, 4093),
            (6, 10, 0),
            (14, 5, 1),
            (15, 3, 267),
            (15, 8, 7),
            (16, 4, 70),
            (16, 8, 1),
            (16, 9, 0),
            (16, 10, 0),
            (17, 9, 1),
            (17, 1, 0),
        ] {
            let mut bad = rows;
            bad[r][c] = x;
            assert!(verify(&bad, &start).is_err(), "{r} {c}");
        }
        for (a, b) in [(0, 3), (1, 2), (2, 4), (4, 5), (6, 7), (11, 12)] {
            let mut bad = rows;
            if a == 11 {
                bad[11] = bad[10];
                bad[12] = bad[13];
            } else if a == 6 {
                bad[7] = bad[6];
                bad[8] = bad[9];
            } else {
                bad.swap(a, b)
            }
            assert!(verify(&bad, &start).is_err(), "{a} {b}");
        }
    }
}
