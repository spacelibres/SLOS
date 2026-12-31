//! DC-independent statistics of one stopped 16K bank. No allocation.
use crate::window::signed10;
const N: usize = 16384;
fn lanes(word: u32) -> [i64; 2] {
    [signed10(word), signed10(word >> 10)].map(i64::from)
}
/// Variances, signed covariance (two's complement), and complex squared
/// differences at 1, 2, 4 and 16. All are in 1/4096 code squared units.
/// Compare circular neighbours so that the unknown stop index is irrelevant.
/// At lag k exactly k pairs cross the seam of the finite record.
pub fn moments(words: &[u32; N]) -> [u32; 7] {
    let (mut si, mut sq, mut ii, mut qq, mut iq) = (0i64, 0i64, 0i64, 0i64, 0i64);
    let mut dif = [0i64; 4];
    for (n, &w) in words.iter().enumerate() {
        let [i, q] = lanes(w);
        si += i;
        sq += q;
        ii += i * i;
        qq += q * q;
        iq += i * q;
        for (v, k) in dif.iter_mut().zip([1, 2, 4, 16]) {
            let [a, b] = lanes(words[(n + k) & (N - 1)]);
            *v += (i - a) * (i - a) + (q - b) * (q - b);
        }
    }
    let center = |s: i64, x: i64, y: i64| ((s * N as i64 - x * y) / 65536) as i32 as u32;
    let mut out = [0; 7];
    out[..3].copy_from_slice(&[center(ii, si, si), center(qq, sq, sq), center(iq, si, sq)]);
    for (dst, d) in out[3..].iter_mut().zip(dif) {
        *dst = (d / 4).min(i64::from(u32::MAX)) as u32;
    }
    out
}

/// Readback for selector 1 on the tested C6. Configuration 73 is a
/// separate automatic response to the ADC field, without a PBUS pulse.
pub fn selector(mode: u32) -> Option<u32> {
    Some(match mode {
        73 => 80 << 9,
        76 | 79 => 393 << 9,
        77 | 80..=82 => (393 << 9) | 256,
        83 => 256,
        70..=72 | 74 | 75 | 78 | 84 | 85 => 0,
        _ => return None,
    })
}

/// One nonconstant bank. Covariance is signed, squared differences are
/// circular. All seven moments are in 1/4096 squared code units.
#[derive(Debug, Clone, Copy, Default)]
pub struct Observation {
    pub phase: u32,
    pub mode: u32,
    pub rate: u32,
    pub var: [u32; 2],
    pub covariance: i32,
    pub difference: [u32; 4],
}
#[derive(Debug, Default)]
pub struct CycleReport {
    pub elapsed: [u32; 3],
    pub positions: [u32; 3],
    pub peak: [u32; 3],
    pub active: [Observation; 24],
}
/// A full ABBA experiment. Reject timeouts, missing/duplicate rows,
/// implausible cursor steps, non-zero blanks and impossible moments.
pub fn verify<'a>(mut rows: impl Iterator<Item = &'a str>) -> Option<CycleReport> {
    let mut report = CycleReport::default();
    let mut samples = report.active.iter_mut();
    for phase in 0..4 {
        for (index, (div, rate)) in [(3, 16), (1, 40), (0, 80)].into_iter().enumerate() {
            for mode in [70, 77, 78, 79, 80, 83, 85] {
                let mut fields = rows
                    .next()?
                    .strip_prefix("C6Y ")?
                    .strip_suffix(" rf=0")?
                    .split_ascii_whitespace();
                let mut r = [0u32; 17];
                for x in &mut r {
                    *x = fields.next()?.parse().ok()?;
                }
                let (us, advance, peak) = (r[4], r[5], r[6]);
                let blank = matches!(mode, 70 | 85);
                if fields.next().is_some()
                    || r[..4] != [phase * 100 + mode, div, selector(mode)?, 8]
                    || !(1..=12000).contains(&us)
                    || !(1..=rate * 11).contains(&peak)
                    || advance.abs_diff(8 * N as u32) > peak + rate * 2
                    || advance.abs_diff(rate * us) > rate * 3
                    || r[7] != if blank { 0 } else { N as u32 }
                {
                    return None;
                }
                report.elapsed[index] += us;
                report.positions[index] += advance;
                report.peak[index] = report.peak[index].max(peak);
                if !matches!(mode, 79 | 80) {
                    if r[8..].iter().any(|&x| x != 0) {
                        return None;
                    }
                    continue;
                }
                let (a, b, c) = (r[10], r[11], r[12] as i32);
                // Ten-bit lane variance is at most 1023^2/4. Allow
                // truncation toward zero in the covariance bound.
                if !r[8..10].iter().all(|&v| (1..N as u32).contains(&v))
                    || ![a, b]
                        .iter()
                        .all(|&v| (1..=1023 * 1023 * 1024).contains(&v))
                    || i64::from(c).pow(2) > i64::from(a + 1) * i64::from(b + 1)
                    || r[13..].iter().any(|&v| {
                        v == 0 || v == u32::MAX || u64::from(v) > 4 * u64::from(a + b + 2)
                    })
                {
                    return None;
                }
                *samples.next()? = Observation {
                    phase,
                    mode,
                    rate,
                    var: [a, b],
                    covariance: c,
                    difference: r[13..].try_into().ok()?,
                };
            }
        }
    }
    (rows.next().is_none() && samples.next().is_none()).then_some(report)
}
