//! Overlap-free one-shot capture alongside a live C6 receive chain.
//! Statistics only. The two signed fields are candidate components.
use crate::{
    c6_noise,
    window::{Window, signed10},
};
pub const BASE: usize = c6_noise::BASE + c6_noise::WORDS;
pub const LAGS: [usize; 6] = [8, 16, 32, 64, 128, 256];
pub const WORDS: usize = 28 + LAGS.len();
pub type Row = [u32; WORDS];
pub const N: usize = 16384;
pub const HALF: usize = 2 * N;
pub const MARK: u32 = 0xd96a99c3;
pub const START: u32 = 80000;
pub const LIMIT: u32 = 2000;
pub const LANES: u32 = 0x0c2040;

/// MAC owns its full 128 KiB half even when both slots fit in fewer bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub offset: usize,
    pub owner: u8,
}
pub fn layout(bank: usize, head: u32) -> Option<Layout> {
    match (bank, head) {
        (0, 0x40820100) => Some(Layout {
            offset: HALF,
            owner: 4,
        }),
        (1, 0x40840100) => Some(Layout {
            offset: 0,
            owner: 2,
        }),
        _ => None,
    }
}

/// Inspect returned SRAM in physical order. Never export the samples.
pub fn summarize(words: &[u32; N]) -> [u32; WORDS - 11] {
    let (mut and, mut or) = (u32::MAX, 0);
    let mut mismatch = [0u32; LAGS.len()];
    let mut w = Window::default();
    let mut high = 0;
    let mut upper_changes = 0;
    let mut prev = None;
    let mut activity = 0;
    let mut lo = [511i16; 2];
    let mut hi = [-512i16; 2];
    let mut bytes_equal = 0;
    let mut quarters = [0; 4];
    for (j, &v) in words.iter().enumerate() {
        if v == MARK {
            w.push(None, -512, 511);
            prev = None;
            continue;
        }
        and &= v;
        or |= v;
        for (k, lag) in LAGS.into_iter().enumerate() {
            if j >= lag && words[j - lag] != MARK && (v ^ words[j - lag]) >> 20 != 0 {
                mismatch[k] += 1;
            }
        }
        high += u32::from(v >> 20 != 0);
        bytes_equal += u32::from(v.rotate_left(8) == v);
        if let Some(old) = prev {
            let delta: u32 = v ^ old;
            activity |= delta & 0xfffff;
            upper_changes += u32::from(delta >> 20 != 0);
            if !j.is_multiple_of(N / 4) && delta & 0xfffff != 0 {
                quarters[j / (N / 4)] += 1;
            }
        }
        prev = Some(v);
        let p = [signed10(v), signed10(v >> 10)];
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        w.push(Some((p[0], p[1])), -512, 511);
    }
    [
        w.written,
        w.nonzero,
        w.changes[0],
        w.changes[1],
        lo[0].abs_diff(hi[0]) as u32,
        lo[1].abs_diff(hi[1]) as u32,
        w.rails,
        high,
        upper_changes,
        activity,
        bytes_equal,
        quarters[0],
        quarters[1],
        quarters[2],
        quarters[3],
        and,
        or,
        mismatch[0],
        mismatch[1],
        mismatch[2],
        mismatch[3],
        mismatch[4],
        mismatch[5],
    ]
}

pub fn parse(line: &str, i: usize) -> Option<Row> {
    let r: Row = crate::c6_reference::fields(line, "FLOW", i)?;
    let [
        owner,
        start,
        elapsed,
        done,
        polls,
        moves,
        peak,
        armed,
        restored,
        guard,
        dirty,
        n,
        nz,
        a,
        b,
        sa,
        sb,
        rails,
        high,
        upper,
        activity,
        equal,
        q0,
        q1,
        q2,
        q3,
        and,
        or,
        lag @ ..,
    ] = r;
    let q = [q0, q1, q2, q3];
    if i >= 4
        || owner != if i.is_multiple_of(2) { 4 } else { 2 }
        || !(START..START + 500).contains(&start)
        || !(1..=LIMIT).contains(&elapsed)
        || done != 1
        || polls == 0
        || moves > polls
        || peak >= N as u32
        || (moves == 0) != (peak == 0)
        || armed != 3
        || restored != 1
        || guard | dirty != 0
        || n != N as u32
        || nz > n
        || a >= n
        || b >= n
        || sa > 1023
        || sb > 1023
        || (a == 0) != (sa == 0)
        || (b == 0) != (sb == 0)
        || rails > 2 * n
        || (nz == 0 && a | b | rails != 0)
        || and & !or != 0
        || (and ^ or) & 0xfffff != activity
        || (or & 0xfffff == 0) != (nz == 0)
        || (and & 0xfffff != 0 && nz != n)
        || (and >> 20 != 0 && high != n)
        || (or >> 20 == 0) != (high == 0)
        || ((and ^ or) >> 20 == 0) != (upper == 0)
        || upper >= n
        || lag
            .into_iter()
            .zip(LAGS)
            .any(|(v, d)| v > n - d as u32 || v > upper * d as u32)
        // A discrepancy at 2d requires at least one discrepancy at d.
        || lag.windows(2).any(|p| p[1] > 2 * p[0])
        || high > n
        || (high == 0 && upper != 0)
        || activity > 0xfffff
        || (activity & 1023 == 0) != (a == 0)
        || (activity >> 10 == 0) != (b == 0)
        || equal > n
        || q.iter().any(|&v| v >= n / 4)
    {
        return None;
    }
    let changes = q.iter().sum::<u32>();
    if changes > a + b || changes + 3 < a.max(b) {
        return None;
    }
    Some(r)
}
