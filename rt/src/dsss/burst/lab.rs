//! Synthetic 16 MS/s rectangular test records. These are not C6 captures.
use super::{Chip, Clock, PREFIX, acquire};
use crate::c6_wifi::Kind;
pub const PHASE: [u8; 72] = [
    42, 237, 242, 28, 117, 103, 239, 99, 205, 192, 166, 67, 255, 122, 144, 219, 143, 113, 166, 198,
    16, 150, 78, 71, 216, 241, 135, 123, 31, 107, 6, 54, 29, 250, 76, 141, 33, 189, 10, 90, 57,
    111, 161, 250, 82, 236, 24, 210, 8, 203, 246, 187, 185, 40, 249, 76, 134, 244, 165, 216, 241,
    135, 244, 165, 70, 70, 88, 148, 66, 126, 30, 50,
];
const SIN: [i8; 64] = [
    0, 5, 9, 14, 18, 23, 27, 30, 34, 37, 40, 42, 44, 46, 47, 48, 48, 48, 47, 46, 44, 42, 40, 37,
    34, 30, 27, 23, 18, 14, 9, 5, 0, -5, -9, -14, -18, -23, -27, -30, -34, -37, -40, -42, -44, -46,
    -47, -48, -48, -48, -47, -46, -44, -42, -40, -37, -34, -30, -27, -23, -18, -14, -9, -5,
];
pub const SIZE: usize = PREFIX + 576 * 16 + 8;
pub type Buffer = [Chip; SIZE];
pub const VALID: usize = 12;
pub const COUNT: usize = 16;
const START: [usize; COUNT] = [
    0, 1, 9, 37, 96, 157, 211, 258, 304, 401, 497, 512, 37, 123, 0, 512,
];
const PPM: [i32; VALID] = [0, 0, 0, 0, 100, -100, 200, -200, 50, -50, 150, -150];
/// Frequency is in steps of 16 MHz / 1024. Includes both rotation signs.
const FREQ: [i32; VALID] = [0, 3, -3, 6, -6, 5, -5, 3, -4, 4, 6, -6];

pub fn fill(buf: &mut Buffer, i: usize) -> Option<&[Chip]> {
    let start = *START.get(i)?;
    let ppm = PPM[i % VALID];
    let rot = FREQ[i % VALID];
    let mut seed = 0x73552u32 + i as u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 28) as i8 - 8
    };
    for (n, z) in buf.iter_mut().enumerate() {
        *z = [noise(), noise()];
        if n < start || i == 12 || i == 13 {
            continue;
        }
        let t = n - start;
        let k = ((4 * t as u64 + 1) * 11_000_000 / (64 * (1_000_000 + ppm) as u64)) as usize;
        if k >= 6336 {
            continue;
        }
        let phase = (PHASE[k / 88] >> ((k / 11) % 8)) & 1;
        let sign = if ((0b10110111000 >> (10 - k % 11)) & 1)
            == i32::from(phase ^ u8::from(i == 14 && k / 11 == 400))
        {
            -1
        } else {
            1
        };
        let p = (((t as i32 * rot + 77 * i as i32) >> 4) & 63) as usize;
        z[0] += SIN[(p + 16) & 63] * sign;
        z[1] += SIN[p] * sign;
    }
    if i == 13 {
        buf.fill([0; 2]);
        buf[start] = [100, 0];
    }
    Some(if i == 15 {
        &buf[..SIZE - 128]
    } else {
        &buf[..]
    })
}

pub fn check(input: &[Chip], i: usize) -> bool {
    check_with(input, i, false)
}
pub fn check_with(input: &[Chip], i: usize, fast: bool) -> bool {
    check_method(input, i, usize::from(fast))
}
pub fn check_method(input: &[Chip], i: usize, method: usize) -> bool {
    check_work(input, i, method, &mut [0; 5])
}
pub fn check_work(input: &[Chip], i: usize, method: usize, work: &mut [u32; 5]) -> bool {
    let input = core::hint::black_box(input);
    let got = match method {
        0 => acquire(input, Clock::M16),
        1 => super::acquire_fast(input, Clock::M16),
        2 => super::acquire_compact(input, Clock::M16),
        3 => super::acquire_cached(input, Clock::M16, work),
        4 => super::acquire_fixed(input, Clock::M16),
        5 => super::acquire_shared(input, Clock::M16),
        _ => return false,
    };
    if i >= VALID {
        return i < COUNT && got.is_err();
    }
    got.is_ok_and(|r| {
        r.start_sample == START[i]
            && r.frame.kind == Kind::Beacon
            && r.frame.octets == 48
            && r.frame.channel == Some(6)
    })
}
/// Accept a full test run, never classify synthetic input as RF.
pub fn verify(line: &str) -> Option<[u32; 3]> {
    let [mask, total, peak] = crate::c6_reference::fields(line, "BURST", 0)?;
    (mask == (1 << COUNT) - 1
        && peak > 0
        && peak <= total
        && total <= peak.saturating_mul(COUNT as u32))
    .then_some([mask, total, peak])
}

/// Both algorithms process identical input, with their call order alternated.
/// Columns: success mask, accepted microseconds, rejected microseconds, peak.
pub fn timing(line: &str) -> Option<[[u32; 4]; 2]> {
    let row: [u32; 8] = crate::c6_reference::fields(line, "SEARCH", 0)?;
    let times: [[u32; 4]; 2] = [row[..4].try_into().ok()?, row[4..].try_into().ok()?];
    for [mask, yes, no, peak] in times {
        if mask != (1 << COUNT) - 1
            || !(1..1_000_000).contains(&peak)
            || !(VALID as u32..=peak * VALID as u32).contains(&yes)
            || !((COUNT - VALID) as u32..=peak * (COUNT - VALID) as u32).contains(&no)
            || peak > yes.max(no)
        {
            return None;
        }
    }
    Some(times)
}

/// Reference, ranked and compact. Per row: mask, positives, negatives,
/// maximum, damaged and truncated record times in microseconds.
pub fn timing44(line: &str) -> Option<[[u32; 6]; 3]> {
    let row: [u32; 18] = crate::c6_reference::fields(line, "COST", 0)?;
    let times = *row.as_chunks::<6>().0.first_chunk::<3>()?;
    for t in times {
        valid_time(t)?;
    }
    Some(times)
}
fn valid_time([mask, yes, no, peak, damaged, short]: [u32; 6]) -> Option<()> {
    if mask != (1 << COUNT) - 1
        || !(1..1_000_000).contains(&peak)
        || !(12..=12 * peak).contains(&yes)
        || !(1..=peak).contains(&damaged)
        || !(1..=peak).contains(&short)
        || !(2..=2 * peak).contains(&no.checked_sub(damaged + short)?)
        || (peak > damaged.max(short) && yes < peak + 11 && no - damaged - short < peak + 1)
    {
        return None;
    }
    Some(())
}
/// Recompute all synthetic results and the damaged-frame work counters.
pub fn cached45(line: &str) -> Option<[u32; 11]> {
    let r: [u32; 11] = crate::c6_reference::fields(line, "CACHE", 0)?;
    valid_time(r[..6].try_into().ok()?)?;
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let input = fill(&mut buf, i)?;
        let mut work = [0; 5];
        if !check_work(input, i, 3, &mut work) || (i == 14 && work != r[6..]) {
            return None;
        }
    }
    Some(r)
}

/// Count identical chip positions at the same symbol in each later
/// candidate against its best prior match. Diagnostic only, outside timing.
pub fn overlap46() -> Option<[u32; 12]> {
    let mut buf = [[0; 2]; SIZE];
    let input = fill(&mut buf, 14)?;
    let body = &input[super::onset(input).ok()?..];
    let best = super::candidates::<true>(body, Clock::M16).ok()?;
    let mut histogram = [0; 12];
    for i in 1..3 {
        for j in 0..576u64 {
            let pos =
                |t: &super::Timing, k: u64| (t.phase as u64 + (j * 11 + k) * t.step as u64) >> 20;
            let n = best[..i]
                .iter()
                .map(|prev| {
                    (0..11)
                        .filter(|&k| pos(prev, k) == pos(&best[i], k))
                        .count()
                })
                .max()?;
            histogram[n] += 1;
        }
    }
    Some(histogram)
}

/// Single-pass costs followed by two eight-pass batch measurements:
/// mask, total microseconds and slowest block of eight identical records.
pub fn fixed46(line: &str) -> Option<[u32; 12]> {
    let row: [u32; 12] = crate::c6_reference::fields(line, "FIXED", 0)?;
    valid_time(row[..6].try_into().ok()?)?;
    for &[mask, total, peak] in row[6..].as_chunks::<3>().0 {
        if mask != 65535
            || !(1..1_000_000).contains(&peak)
            || !(peak + 15..=peak * 16).contains(&total)
        {
            return None;
        }
    }
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let input = fill(&mut buf, i)?;
        if !check_method(input, i, 4)
            || super::acquire_fixed(input, Clock::M16)
                != super::acquire_cached(input, Clock::M16, &mut [0; 5])
        {
            return None;
        }
    }
    Some(row)
}

/// Run the same ranked decoder, then separately replay exactly the successful
/// symbol reads. Replay time overlaps decoding work and is never added to it.
/// Noise and impulse stay in the complete five-method correctness tests.
pub const PROFILE_CASES: [usize; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 14, 15];
pub fn profile47(input: &[Chip], i: usize, mut now: impl FnMut() -> u64) -> Option<[u32; 5]> {
    use super::{Clock::M16, candidates, correlator, decode_ranked, onset};
    if !PROFILE_CASES.contains(&i) || input.len() > SIZE {
        return None;
    }
    let mut work = [0; 5];
    let t = now();
    let start = onset(core::hint::black_box(input)).ok()?;
    let body = &input[start..];
    let best = core::hint::black_box(candidates::<true>(body, M16).ok()?);
    let rank = now();
    let got = core::hint::black_box(decode_ranked::<true, true, true>(
        body, M16, start, best, &mut work,
    ));
    let end = now();
    if got != super::acquire_fixed(input, M16) || !check_method(input, i, 4) {
        return None;
    }
    let mut counts = [0; 5];
    let mut digest = 0u32;
    let begin = now();
    for (j, trial) in best.into_iter().enumerate() {
        let mut next = correlator::<true, true, true>(body, M16, trial, j, &mut counts);
        for _ in 0..work[j] {
            let [a, b] = next()?;
            digest = digest.rotate_left(5) ^ (a as u32).wrapping_mul(65537) ^ b as u32;
        }
    }
    core::hint::black_box(digest);
    let stop = now();
    if counts[..3] != work[..3] {
        return None;
    }
    let elapsed = |a: u64, b: u64| u32::try_from(b.checked_sub(a)?).ok();
    Some([
        elapsed(t, rank)?,
        elapsed(rank, end)?,
        elapsed(begin, stop)?,
        work[..3].iter().sum(),
        digest,
    ])
}

/// Validate a board report by recomputing the fixture, work count and digest.
/// Only check the bounds of measured times. A host cannot reproduce board time.
pub fn stages47(line: &str, i: usize) -> Option<[u32; 5]> {
    let r: [u32; 5] = crate::c6_reference::fields(line, "STAGE", i)?;
    let mut buf = [[0; 2]; SIZE];
    let replay = profile47(fill(&mut buf, i)?, i, || 0)?;
    (r[..3].iter().all(|t| (1..1_000_000).contains(t)) && r[3..] == replay[3..]).then_some(r)
}

/// Timestamp onset separately. Alternate the old and new ranking order.
/// Only the shared ranking is passed to the timed decoder. Validate afterward.
pub fn profile48(input: &[Chip], i: usize, mut now: impl FnMut() -> u64) -> Option<[u32; 5]> {
    use super::{Clock::M16, candidates, decode_ranked, onset, reuse::rank};
    use core::hint::black_box;
    if !PROFILE_CASES.contains(&i) || input.len() > SIZE {
        return None;
    }
    let start = now();
    let offset = black_box(onset(black_box(input)).ok()?);
    let after = now();
    let body = &input[offset..];
    let mut costs = [0u32; 5];
    let mut best = [super::Timing::default(); 3];
    for k in [i % 2, 1 - i % 2] {
        let t = now();
        let (hypotheses, hits) = if k == 0 {
            (black_box(candidates::<true>(black_box(body), M16).ok()?), 0)
        } else {
            black_box(rank(black_box(body)).ok()?)
        };
        costs[k + 1] = u32::try_from(now().checked_sub(t)?).ok()?;
        if k == 1 {
            costs[4] = hits;
        }
        if k == i % 2 {
            best = hypotheses;
        } else if best != hypotheses {
            return None;
        }
    }
    let t = now();
    let got = black_box(decode_ranked::<true, true, true>(
        body,
        M16,
        offset,
        best,
        &mut [0; 5],
    ));
    costs[3] = u32::try_from(now().checked_sub(t)?).ok()?;
    costs[0] = u32::try_from(after.checked_sub(start)?).ok()?;
    (got == super::acquire_fixed(input, M16) && check_method(input, i, 5)).then_some(costs)
}
pub fn rank48(line: &str, i: usize) -> Option<[u32; 5]> {
    let r: [u32; 5] = crate::c6_reference::fields(line, "RANK", i)?;
    let mut buf = [[0; 2]; SIZE];
    let expected = profile48(fill(&mut buf, i)?, i, || 0)?;
    (r[..4].iter().all(|t| (1..1_000_000).contains(t)) && r[4] == expected[4] && r[4] <= 208)
        .then_some(r)
}
pub fn shared48(line: &str) -> Option<[u32; 9]> {
    let r: [u32; 9] = crate::c6_reference::fields(line, "SHARED", 0)?;
    valid_time(r[..6].try_into().ok()?)?;
    let [mask, total, peak] = [r[6], r[7], r[8]];
    if mask != 65535 || !(1..1_000_000).contains(&peak) || !(peak + 15..=peak * 16).contains(&total)
    {
        return None;
    }
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let input = fill(&mut buf, i)?;
        if !check_method(input, i, 5)
            || super::acquire_shared(input, Clock::M16) != super::acquire_fixed(input, Clock::M16)
        {
            return None;
        }
    }
    Some(r)
}
