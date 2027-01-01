//! Digital route diagnostics. Position rate is deliberately not an ADC rate.
/// A structural check only. Unknown upper bits disqualify the 20-bit format.
pub fn packed20(row: &[u32; 22]) -> bool {
    row[12] == 0 && row[16..20] == [0; 4]
}

pub fn verify(line: &str, i: usize) -> Option<[u32; 22]> {
    validate(crate::c6_reference::fields(line, "TAP", i)?, i, plan(i))
}
pub fn split_source(i: usize) -> u32 {
    if matches!(i % 18, 2 | 13 | 16) { 0 } else { 15 }
}

/// Control word includes front flags, the test selector and MAC readiness.
/// Selector 20 is exercised exclusively before tuning.
pub fn split(line: &str, i: usize) -> Option<[u32; 24]> {
    let row: [u32; 24] = crate::c6_reference::fields(line, "SPLIT", i)?;
    validate(row[..22].try_into().ok()?, i, (split_source(i), 0))?;
    let stage = i % 18;
    let active = matches!(i / 18, 1 | 2);
    let control = if !active {
        0
    } else {
        match stage {
            0 | 4 | 6 => 0x3d,
            1..=3 => 0x23d,
            5 | 7 | 8 => 0xbd,
            9 | 11 => 0x8d,
            _ => 0x81,
        }
    } | (u32::from(stage >= 15) << 10);
    (row[22] == control && row[23] == control).then_some(row)
}

fn validate(row: [u32; 22], i: usize, (s, d): (u32, u32)) -> Option<[u32; 22]> {
    let [
        div,
        laps,
        us,
        advance,
        peak,
        gap,
        n,
        nz,
        a,
        b,
        sa,
        sb,
        high,
        guard,
        residue,
        rails,
        delta,
        any,
        all,
        ones,
        source,
        period,
    ] = row;
    let rate = match d {
        3 => 16,
        1 => 40,
        _ => 80,
    };
    if i >= 72
        || s != source
        || period > 256
        || (period == 1) != (a | b | delta == 0)
        || div != d
        || laps != 8
        || !(1..=12000).contains(&us)
        || !(1..=10).contains(&gap)
        || !(1..=rate * 11).contains(&peak)
        || advance.abs_diff(8 * 16384) > peak + rate * 2
        || advance.abs_diff(rate * us) > 3 * rate
        || n != 16384
        || nz > n
        || a >= n
        || b >= n
        || sa > 1023
        || sb > 1023
        || (a == 0) != (sa == 0)
        || (b == 0) != (sb == 0)
        || guard | residue != 0
        || high > n
        || delta >= n
        || any > 12
        || all > any
        || ones > high.min(nz)
        || (high == 0) != (any == 0)
        || (high < n && all != 0)
        || (delta == 0) != (all == any)
        || (ones > 0 && (any != 12 || rails < 2 * ones))
        || rails > 2 * n
        || (nz == 0 && a | b | rails != 0)
    {
        return None;
    }
    Some(row)
}

/// First three rows compare divisors of source 15, then routes 0..14.
pub fn plan(i: usize) -> (u32, u32) {
    match i % 18 {
        0 => (15, 3),
        1 => (15, 1),
        2 => (15, 0),
        j => ((j - 3) as u32, 0),
    }
}

/// Exact repeats over all stored words. A zero result only rules out
/// periods 1..=256 in this memory order. The circular seam can hide repeats.
pub fn period(words: &[u32; 16384]) -> u32 {
    // KMP prefix lengths on the first 512 words bound the candidate count.
    let mut border = [0u16; 512];
    for i in 1..512 {
        let mut n = border[i - 1] as usize;
        while n != 0 && words[i] != words[n] {
            n = border[n - 1] as usize;
        }
        border[i] = n as u16 + u16::from(words[i] == words[n]);
    }
    let k = 512 - border[511] as usize;
    if k <= 256 && words[k..] == words[..words.len() - k] {
        k as u32
    } else {
        0
    }
}
