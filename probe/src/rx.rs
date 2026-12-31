//! Static startup evidence only. A second read must match, never retrigger.
pub(crate) mod dc;
pub(crate) mod gain;
use super::{Read, Result, Write, ask, fields};

pub(super) const KEYS: [&str; 13] = [
    "RXPATH", "RXBASE", "RXCLOCK", "RXPBUS", "RXON", "RXOFF", "RXAGAIN", "RXNEXT", "RXLAST",
    "RXMID", "RXFAST", "RXBACK", "RXSTATS",
];
type Rows = [[u32; 11]; 13];

fn moments([lo, hi, sum, sq]: [u32; 4]) -> Result<(f64, f64)> {
    const N: u64 = 4096;
    if lo == 0 || lo >= hi || hi >= 1023 {
        return Err("RX range or clipping".into());
    }
    let (l, h, s, q) = (u64::from(lo), u64::from(hi), u64::from(sum), u64::from(sq));
    // Both extrema occurred. Bound s before squaring it.
    if s < (N - 1) * l + h
        || s > (N - 1) * h + l
        || q + N * l * h > (l + h) * s
        || N * q <= s * s
        || 2 * (N * q - s * s) < N * (h - l) * (h - l)
        || (q ^ s) & 1 != 0
    {
        return Err("RX inconsistent moments".into());
    }
    Ok((
        s as f64 / N as f64 - 512.,
        ((N * q - s * s) as f64).sqrt() / N as f64,
    ))
}

fn verify(rows: &Rows) -> Result<[(f64, f64); 2]> {
    if rows[0] != [1, 80, 49232, 16826448, 7, 388, 393, 1, 256, 1, 1] {
        return Err("RX path or restore".into());
    }
    let mut changes = [0; 2];
    for (idx, &[state, flags, rate, done, elapsed, n, i, q, rails, guard, nz]) in
        rows.iter().enumerate().take(12).skip(1)
    {
        let active = matches!(idx, 4 | 6..=10);
        let (setting, nominal) = match idx {
            9 => (32768, 26),
            10 => (0, 13),
            _ => (65536, 64),
        };
        if [state, flags, rate, done, n, rails, guard] != [2, 463, setting, 1, 1024, 0, 1]
            || !(nominal - 2..=nominal + 10).contains(&elapsed)
            || nz > n
            || i >= n
            || q >= n
            || i > 2 * nz
            || q > 2 * nz
            || (active && (i == 0 || q == 0))
            || (!active && (i != 0 || q != 0 || nz != if idx == 1 { 0 } else { 1024 }))
        {
            return Err(format!("invalid RX window {}", KEYS[idx]).into());
        }
        if active && setting == 65536 {
            changes[0] += i;
            changes[1] += q;
        }
    }
    let [n, a, b, c, d, e, f, g, h, i, q] = rows[12];
    if n != 4096 || [i, q] != changes || rows[8][4] <= rows[9][4] || rows[9][4] <= rows[10][4] {
        return Err("RX counts or timing".into());
    }
    Ok([moments([a, b, c, d])?, moments([e, f, g, h])?])
}
pub(super) fn check(link: &mut (impl Read + Write)) -> Result<()> {
    let mut rows = [[0; 11]; 13];
    for (key, row) in KEYS.into_iter().zip(&mut rows) {
        *row = fields(link, key)?;
    }
    for (key, row) in KEYS.into_iter().zip(rows) {
        if fields::<11>(link, key)? != row {
            return Err("RX cache changed".into());
        }
    }
    gain::check(link, &rows[12])?;
    dc::check(link)?;
    for key in [
        "RXGSET 1", "GAIN", "RXHLOW 1", "RXLONG 1", "RXDSET 1", "RXTRIM", "RXSTART", "RXON 1",
        "TX", "TUNE", "WRITEREG",
    ] {
        if ask(link, key.as_bytes())? != "ERR DENIED" {
            return Err("RX mutation accepted".into());
        }
    }
    let [(mi, si), (mq, sq)] = verify(&rows)?;
    println!(
        "RX changing=6 constant=5 slow_pairs=4096 mean_i={mi:.3} sd_i={si:.3} mean_q={mq:.3} sd_q={sq:.3} rf=0"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Rows {
        let mut rows = [[0; 11]; 13];
        rows[0] = [1, 80, 49232, 16826448, 7, 388, 393, 1, 256, 1, 1];
        for (idx, r) in rows.iter_mut().enumerate().take(12).skip(1) {
            let c = if matches!(idx, 4 | 6..=10) { 1023 } else { 0 };
            let (rate, t) = match idx {
                9 => (32768, 27),
                10 => (0, 14),
                _ => (65536, 65),
            };
            *r = [
                2,
                463,
                rate,
                1,
                t,
                1024,
                c,
                c,
                0,
                1,
                if idx == 1 { 0 } else { 1024 },
            ];
        }
        // Alternating offset codes 1 and 3, with no cross-window edge.
        rows[12] = [4096, 1, 3, 8192, 20480, 1, 3, 8192, 20480, 4092, 4092];
        rows
    }

    #[test]
    fn constant_controls_and_alternating_windows() {
        assert_eq!(verify(&example()).unwrap(), [(-510., 1.); 2])
    }

    #[test]
    fn reject_one_sided_activity_bad_controls_timing_and_cache_fields() {
        for (i, j, v) in [
            (0, 9, 0),
            (0, 10, 0),
            (4, 6, 0),
            (5, 7, 1),
            (3, 6, 1),
            (6, 8, 1),
            (7, 5, 1023),
            (8, 9, 0),
            (9, 4, 65),
            (10, 3, 0),
            (11, 6, 1),
            (12, 0, 4095),
            (12, 9, 4093),
            (12, 10, 0),
            (12, 5, 0),
            (12, 1, 3),
            (12, 3, u32::MAX),
            (12, 4, u32::MAX),
            (12, 4, 16384),
            (12, 4, 20479),
        ] {
            let mut rows = example();
            rows[i][j] = v;
            assert!(verify(&rows).is_err(), "{i} {j}");
        }
    }
}

#[cfg(test)]
#[test]
fn recheck_five_board_boots_without_counting_cached_reads() {
    let logs = [
        include_str!("../../verification/v11/rx.txt"),
        include_str!("../../verification/v11/rx2.txt"),
        include_str!("../../verification/v11/rx3.txt"),
        include_str!("../../verification/v11/rx4.txt"),
        include_str!("../../verification/v11/rx5.txt"),
    ];
    let mut reference = None;
    let mut worst = [0.0_f64; 2];
    for log in logs {
        let mut rows = [[0; 11]; 13];
        for (key, row) in KEYS.into_iter().zip(&mut rows) {
            let mut lines = log
                .lines()
                .filter_map(|line| line.strip_prefix(key)?.strip_prefix(' '));
            let first = lines.next().unwrap();
            assert_eq!(lines.next(), Some(first));
            assert_eq!(lines.next(), None);
            *row = first
                .split_whitespace()
                .map(|x| x.parse::<u32>().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
        }
        let stats = verify(&rows).unwrap();
        let center = reference.get_or_insert(stats);
        for side in 0..2 {
            worst[side] = worst[side].max((stats[side].0 - center[side].0).abs());
        }
    }
    // Historical observations in ADC codes, never a hard-coded receiver correction.
    assert_eq!(worst, [4725. / 4096., 2406. / 4096.]);
}
