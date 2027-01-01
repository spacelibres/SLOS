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

/// Route 15 brackets a complete sweep of 0..14. The second group reverses it.
pub fn route44(i: usize) -> u32 {
    match i % 17 {
        0 | 16 => 15,
        k if i < 34 => (k - 1) as u32,
        k => (15 - k) as u32,
    }
}

/// Compare exact 64-word cycles in SRAM order. 64 denotes no match.
/// This offset has no carrier phase or timestamp interpretation.
pub fn rotation(reference: &[u32; 64], current: &[u32; 64]) -> u32 {
    (0..64)
        .find(|&k| {
            current
                .iter()
                .enumerate()
                .all(|(j, v)| reference[(j + k) % 64] == *v)
        })
        .unwrap_or(64) as u32
}

/// Both ten-bit lane variances and signed covariance, scaled by 4096.
pub fn lane_stats(words: &[u32; 16384]) -> [u32; 3] {
    use crate::window::signed10;
    let (mut a, mut b, mut aa, mut bb, mut ab) = (0i64, 0i64, 0i64, 0i64, 0i64);
    for &w in words {
        let x = i64::from(signed10(w));
        let y = i64::from(signed10(w >> 10));
        a += x;
        b += y;
        aa += x * x;
        bb += y * y;
        ab += x * y;
    }
    let centered = |s: i64, x: i64, y: i64| ((16384 * s - x * y) / 65536) as i32 as u32;
    [centered(aa, a, a), centered(bb, b, b), centered(ab, a, b)]
}

pub fn route_record(line: &str, i: usize) -> Option<[u32; 28]> {
    let row: [u32; 28] = crate::c6_reference::fields(line, "ROUTE", i)?;
    validate(row[..22].try_into().ok()?, i, (route44(i), 0))?;
    let [x, y, cov, shift, before, after]: [u32; 6] = row[22..].try_into().ok()?;
    let expected = if i % 34 < 17 { 0x23d } else { 0xbd };
    if before != expected || after != expected || (row[21] != 64 && shift != 64) {
        return None;
    }
    valid_stats(&row, i, x, y, cov, shift).then_some(row)
}
fn valid_stats(row: &[u32], i: usize, x: u32, y: u32, cov: u32, shift: u32) -> bool {
    let bound = 1023 * 1023 * 1024;
    !(i >= 68
        || shift > 64
        || (i.is_multiple_of(17) && row[21] == 64 && shift != 0)
        || x > bound
        || y > bound
        || i64::from(cov as i32).pow(2) > i64::from(x + 1) * i64::from(y + 1)
        || (row[8] == 0 && x != 0)
        || (row[9] == 0 && y != 0))
}

/// Source, divider field, SRAM ownership field. Only one changes per step.
pub fn path45(i: usize) -> (u32, u32, u8) {
    let j = i % 17;
    let (a, b) = if i < 34 { (4, 6) } else { (6, 4) };
    let route = match j {
        3..=5 | 9 => a,
        6..=8 | 10 => b,
        _ => 15,
    };
    let div = match j {
        12 => 1,
        14 => 3,
        _ => 0,
    };
    let owner = if matches!(j, 1 | 4 | 7) { 2 } else { 4 };
    (route, div, owner)
}

/// Predict the stored cycle at 80, 40 or 16 positions per microsecond.
/// No inferred RF sample rate. 64 means no exact match.
pub fn decimation45(base: &[u32; 64], cycle: &[u32; 64], div: u32) -> u32 {
    let step = match div {
        0 => 1,
        1 => 2,
        3 => 5,
        _ => return 64,
    };
    (0..64)
        .find(|k| {
            cycle
                .iter()
                .enumerate()
                .all(|(j, v)| base[(k + step * j) % 64] == *v)
        })
        .unwrap_or(64) as u32
}

pub fn path_record(line: &str, i: usize) -> Option<[u32; 30]> {
    let row: [u32; 30] = crate::c6_reference::fields(line, "PATH45", i)?;
    let (route, div, owner) = path45(i);
    validate(row[..22].try_into().ok()?, i, (route, div))?;
    let [x, y, cov, shift, before, after, bank, jumps]: [u32; 8] = row[22..].try_into().ok()?;
    let expected = if i % 34 < 17 { 573 } else { 189 };
    (valid_stats(&row, i, x, y, cov, shift)
        && before == expected
        && after == expected
        && bank == u32::from(owner)
        && jumps <= row[8]
        && (row[10] > 8 || jumps == 0)
        && (shift == 64 || row[21] == if div == 1 { 32 } else { 64 }))
    .then_some(row)
}

/// Four blocks of six front-end windows, followed by four baseband controls.
/// Swap 4/6 between the two runs without changing the bank or clock.
pub fn source46(i: usize) -> u32 {
    let j = i % 28;
    if matches!(j, 6..=17 | 25 | 26) ^ (i >= 28) {
        6
    } else {
        4
    }
}

/// SRAM order only. No invented adjacency between words 16383 and 0.
/// Positions are the indices after a jump. Zero is the absent sentinel.
pub fn jumps46(words: &[u32; 16384]) -> [u32; 6] {
    use crate::window::signed10;
    let mut result = [0u32; 6];
    let mut initial = 0;
    let mut prev = signed10(words[0]);
    for (j, &w) in words.iter().enumerate().skip(1) {
        let x = signed10(w);
        let delta = u32::from(x.abs_diff(prev));
        if delta > 8 {
            match result[0] {
                0 => {
                    result[1] = j as u32;
                    initial = prev;
                }
                1 => {
                    result[2] = j as u32;
                    result[5] = u32::from(x.abs_diff(initial));
                }
                _ => {}
            }
            result[0] += 1;
            result[3] = j as u32;
            result[4] = result[4].max(delta);
        }
        prev = x;
    }
    result
}

pub fn focus46(line: &str, i: usize) -> Option<[u32; 32]> {
    if i >= 56 {
        return None;
    }
    let r: [u32; 32] = crate::c6_reference::fields(line, "FOCUS", i)?;
    validate(r[..22].try_into().ok()?, i, (source46(i), 0))?;
    let expected = if i % 28 < 24 { 573 } else { 189 };
    let [
        before,
        after,
        bank,
        cursor,
        n,
        first,
        second,
        last,
        peak,
        residual,
    ]: [u32; 10] = r[22..].try_into().ok()?;
    if before != expected
        || after != before
        || bank != 4
        || cursor >= 16384
        || n > r[8]
        || last >= 16384
        || peak > r[10]
        || residual > r[10]
    {
        return None;
    }
    let valid = match n {
        0 => first | second | last | peak | residual == 0,
        1 => first > 0 && last == first && second | residual == 0 && peak > 8,
        _ => {
            first > 0
                && first < second
                && second <= last
                && n - 2 <= last - second
                && (n == 2) == (second == last)
                && peak > 8
        }
    };
    valid.then_some(r)
}
