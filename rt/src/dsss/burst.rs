//! Offline acquisition for a single long-preamble burst in a bounded record.
//! Explicit complex sample clock required. Never infer it from DMA throughput.
use super::{Chip, Error, Report, correlate, demod};
pub mod lab;
mod reuse;
pub use reuse::acquire_shared;
pub const PREFIX: usize = 512;
const Q: u64 = 1 << 20;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    M16,
    M22,
    M40,
    M80,
}
impl Clock {
    pub fn mhz(self) -> u32 {
        match self {
            Self::M16 => 16,
            Self::M22 => 22,
            Self::M40 => 40,
            Self::M80 => 80,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Acquisition {
    pub start_sample: usize,
    /// First successful clock hypothesis. This does not measure oscillator error.
    pub trial_ppm: i32,
    pub frame: Report,
}
fn power(&[i, q]: &Chip) -> i32 {
    i32::from(i).pow(2) + i32::from(q).pow(2)
}
fn onset(input: &[Chip]) -> Result<usize, Error> {
    let lead = input.get(..PREFIX + 64).ok_or(Error::Truncated)?;
    let peak = lead.iter().map(power).max().ok_or(Error::Sync)?;
    if peak < 64 {
        return Err(Error::Sync);
    }
    // An isolated spike cannot declare a start. Intended for a quiet prefix,
    // no clipping, and enough amplitude for four consecutive above-gate samples.
    let start = lead
        .windows(4)
        .take(PREFIX + 1)
        .position(|w| w.iter().all(|v| 4 * power(v) >= peak))
        .ok_or(Error::Sync)?;
    Ok(start)
}
/// Reference search, retaining the original trial order.
pub fn acquire(input: &[Chip], clock: Clock) -> Result<Acquisition, Error> {
    let start = onset(input)?;
    let body = &input[start..];
    for ppm in [0, -100, 100, -200, 200, -50, 50, -150, 150] {
        let step =
            (Q * u64::from(clock.mhz()) * ((1_000_000 + ppm) as u64) + 5_500_000) / 11_000_000;
        // First sample is up to one sample past the true leading edge. Test the
        // middle of that uncertainty interval, followed by its two quartiles.
        for phase in [Q / 2, 3 * Q / 4, Q / 4] {
            let mut t = step / 2 + Q / 2 - phase;
            let mut next = || {
                let mut symbol = [[0; 2]; 11];
                for x in &mut symbol {
                    *x = *body.get((t >> 20) as usize)?;
                    t += step;
                }
                Some(correlate(&symbol))
            };
            if let Ok(frame) = demod(0, &mut next) {
                return Ok(Acquisition {
                    start_sample: start,
                    trial_ppm: ppm,
                    frame,
                });
            }
        }
    }
    Err(Error::Sync)
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Timing {
    ppm: i32,
    phase: u32,
    step: u32,
    score: i32,
}

// Only the fractional part carries over. At 80 MS/s the integer advance
// fits in four bits. No wide division or multiplication in the chip loop.
#[inline(always)]
fn matched(body: &[Chip], index: &mut usize, phase: &mut u32, step: u32) -> Option<[i32; 2]> {
    let mut z = [0; 2];
    for sign in super::BARKER {
        let &[i, q] = body.get(*index)?;
        z[0] += sign * i32::from(i);
        z[1] += sign * i32::from(q);
        *phase += step;
        *index += (*phase >> 20) as usize;
        *phase &= (1 << 20) - 1;
    }
    Some(z)
}

/// Bounded alternative for one isolated burst. Rank by sparse Barker energy,
/// then run the unchanged preamble, PLCP and MPDU checks at most three times.
/// Can miss frames under interference. Use acquire for exhaustive replay.
pub fn acquire_fast(input: &[Chip], clock: Clock) -> Result<Acquisition, Error> {
    ranked::<false, false, false>(input, clock, &mut [0; 5])
}

/// Identical ranking, but carry the whole sample advance once per symbol.
/// After a valid PLCP, discard a trial if even its last chip cannot fit.
pub fn acquire_compact(input: &[Chip], clock: Clock) -> Result<Acquisition, Error> {
    ranked::<true, false, false>(input, clock, &mut [0; 5])
}

#[inline(always)]
fn symbol<const COMPACT: bool>(
    body: &[Chip],
    index: &mut usize,
    phase: &mut u32,
    step: u32,
) -> Option<[i32; 2]> {
    if !COMPACT {
        return matched(body, index, phase, step);
    }
    // Fraction < 2^20. Even 11 advances at 80 MHz +200 ppm fit u32.
    let mut t = *phase;
    let mut z = [0; 2];
    let samples = body.get(*index..)?;
    for sign in super::BARKER {
        let &[i, q] = samples.get((t >> 20) as usize)?;
        z[0] += sign * i32::from(i);
        z[1] += sign * i32::from(q);
        t += step;
    }
    *index += (t >> 20) as usize;
    *phase = t & 0xfffff;
    Some(z)
}

/// Counts complete symbols per ranked candidate, template hits and rebuilds.
/// Only the sample offsets are cached. Signal values and the FCS are recomputed.
pub fn acquire_cached(
    input: &[Chip],
    clock: Clock,
    work: &mut [u32; 5],
) -> Result<Acquisition, Error> {
    *work = [0; 5];
    ranked::<true, true, false>(input, clock, work)
}

#[derive(Default)]
struct Template {
    lower: u32,
    upper: u32,
    taps: [usize; 11],
}
impl Template {
    // With a fixed step, tap j selects floor((frac + j*step) / Q).
    // Intersect its 11 half-open validity intervals. The next symbol
    // can reuse the offsets only inside the intersection.
    fn rebuild(&mut self, frac: u32, step: u32) {
        self.lower = 0;
        self.upper = 1 << 20;
        let mut t = frac;
        for k in &mut self.taps {
            *k = (t >> 20) as usize;
            let rem = t & 0xfffff;
            self.lower = self.lower.max(frac.saturating_sub(rem));
            self.upper = self.upper.min(frac + 0x100000 - rem);
            t += step;
        }
    }
    #[inline(always)]
    fn apply(&self, samples: &[Chip; 16]) -> [i32; 2] {
        // At M16, 0<=floor((frac + 10*step)/Q)<=15. Index masking
        // allows a single checked 16-sample load window per symbol.
        let mut z = [0i32; 2];
        macro_rules! tap {
            ($i:literal) => {
                let [a, b] = samples[self.taps[$i] & 15];
                z[0] += super::BARKER[$i] * i32::from(a);
                z[1] += super::BARKER[$i] * i32::from(b);
            };
        }
        tap!(0);
        tap!(1);
        tap!(2);
        tap!(3);
        tap!(4);
        tap!(5);
        tap!(6);
        tap!(7);
        tap!(8);
        tap!(9);
        tap!(10);
        z
    }
}

/// Reuse compile-time tap layouts only after all eleven offsets agree.
pub fn acquire_fixed(input: &[Chip], clock: Clock) -> Result<Acquisition, Error> {
    ranked::<true, true, true>(input, clock, &mut [0; 5])
}

fn layout(taps: &[usize; 11]) -> usize {
    let k = taps.iter().sum::<usize>().saturating_sub(75);
    if k < 11
        && taps
            .iter()
            .enumerate()
            .all(|(j, &t)| t == (16 * j + k) / 11)
    {
        k
    } else {
        11
    }
}

#[inline(always)]
fn fixed<const K: usize>(samples: &[Chip; 16]) -> [i32; 2] {
    let mut z = [0; 2];
    macro_rules! tap {
        ($i:literal) => {
            let [i, q] = samples[(16 * $i + K) / 11];
            z[0] += super::BARKER[$i] * i32::from(i);
            z[1] += super::BARKER[$i] * i32::from(q);
        };
    }
    tap!(0);
    tap!(1);
    tap!(2);
    tap!(3);
    tap!(4);
    tap!(5);
    tap!(6);
    tap!(7);
    tap!(8);
    tap!(9);
    tap!(10);
    z
}
fn candidates<const COMPACT: bool>(body: &[Chip], clock: Clock) -> Result<[Timing; 3], Error> {
    let symbols = (body.len() / clock.mhz() as usize).min(192 + 8 * 1504);
    if symbols < 191 {
        return Err(Error::Truncated);
    }
    let mut best = [Timing::default(); 3];
    for ppm in [0, -100, 100, -200, 200, -50, 50, -150, 150] {
        let step = ((Q * u64::from(clock.mhz()) * ((1_000_000 + ppm) as u64) + 5_500_000)
            / 11_000_000) as u32;
        for bias in [0, -262144, 262144] {
            let phase = (step as i32 / 2 + bias) as u32;
            let mut score = 0;
            for n in 1..=8 {
                let k = (n * symbols / 9) * 11;
                let t = u64::from(phase) + k as u64 * u64::from(step);
                let mut index = (t >> 20) as usize;
                let mut fraction = t as u32 & 0xfffff;
                let z = symbol::<COMPACT>(body, &mut index, &mut fraction, step)
                    .ok_or(Error::Truncated)?;
                score += super::dot(z, z);
            }
            let mut candidate = Timing {
                ppm,
                phase,
                step,
                score,
            };
            for slot in &mut best {
                if candidate.score > slot.score {
                    core::mem::swap(slot, &mut candidate)
                }
            }
        }
    }

    Ok(best)
}

fn ranked<const COMPACT: bool, const CACHE: bool, const FIXED: bool>(
    input: &[Chip],
    clock: Clock,
    work: &mut [u32; 5],
) -> Result<Acquisition, Error> {
    let start = onset(input)?;
    let body = &input[start..];
    let best = candidates::<COMPACT>(body, clock)?;
    decode_ranked::<COMPACT, CACHE, FIXED>(body, clock, start, best, work)
}

fn decode_ranked<const COMPACT: bool, const CACHE: bool, const FIXED: bool>(
    body: &[Chip],
    clock: Clock,
    start: usize,
    best: [Timing; 3],
    work: &mut [u32; 5],
) -> Result<Acquisition, Error> {
    for (candidate, trial) in best.into_iter().enumerate() {
        if trial.score == 0 {
            break;
        }
        let fits = |octets: usize| {
            let last = (192 + 8 * octets) * 11 - 1;
            !COMPACT
                || ((u64::from(trial.phase) + last as u64 * u64::from(trial.step)) >> 20)
                    < body.len() as u64
        };
        let mut next = correlator::<COMPACT, CACHE, FIXED>(body, clock, trial, candidate, work);
        if let Ok(frame) = super::demod_checked(0, &mut next, fits) {
            return Ok(Acquisition {
                start_sample: start,
                trial_ppm: trial.ppm,
                frame,
            });
        }
    }
    Err(Error::Sync)
}

#[inline(always)]
fn correlator<'a, const COMPACT: bool, const CACHE: bool, const FIXED: bool>(
    body: &'a [Chip],
    clock: Clock,
    trial: Timing,
    candidate: usize,
    work: &'a mut [u32; 5],
) -> impl FnMut() -> Option<[i32; 2]> + 'a {
    let mut index = (trial.phase >> 20) as usize;
    let mut fraction = trial.phase & 0xfffff;
    let mut cache = Template::default();
    let mut key = 11;
    move || {
        let z = if CACHE
            && clock == Clock::M16
            && let Some(window) = body.get(index..)?.first_chunk::<16>()
        {
            if fraction >= cache.lower && fraction < cache.upper {
                work[3] += 1;
            } else {
                cache.rebuild(fraction, trial.step);
                if FIXED {
                    key = layout(&cache.taps);
                }
                work[4] += 1;
            }
            let v = match key {
                0 => fixed::<0>(window),
                1 => fixed::<1>(window),
                2 => fixed::<2>(window),
                3 => fixed::<3>(window),
                4 => fixed::<4>(window),
                5 => fixed::<5>(window),
                6 => fixed::<6>(window),
                7 => fixed::<7>(window),
                8 => fixed::<8>(window),
                9 => fixed::<9>(window),
                10 => fixed::<10>(window),
                _ => cache.apply(window),
            };
            let t = fraction + 11 * trial.step;
            index += (t >> 20) as usize;
            fraction = t & 0xfffff;
            v
        } else {
            symbol::<COMPACT>(body, &mut index, &mut fraction, trial.step)?
        };
        if CACHE {
            work[candidate] += 1;
        }
        Some(z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn template_boundaries() {
        // Every change of any of the eleven floor functions starts a new
        // interval. Check each side of every boundary for all M16 trials.
        for ppm in [0, -100, 100, -200, 200, -50, 50, -150, 150] {
            let step = ((Q * 16 * ((1_000_000 + ppm) as u64) + 5_500_000) / 11_000_000) as u32;
            assert!(step <= 1_526_000);
            for chip in 0..11u32 {
                let boundary = (chip * step).wrapping_neg() & 0xfffff;
                for frac in [boundary, boundary.wrapping_sub(1) & 0xfffff] {
                    let mut plan = Template::default();
                    plan.rebuild(frac, step);
                    assert!(plan.lower <= frac && frac < plan.upper && plan.upper <= 1 << 20);
                    let offsets =
                        |p: u32| core::array::from_fn(|j| ((p + j as u32 * step) >> 20) as usize);
                    assert_eq!(plan.taps, offsets(plan.lower));
                    assert_eq!(plan.taps, offsets(plan.upper - 1));
                    assert!(plan.taps.iter().all(|&x| x < 16));
                    assert!(layout(&plan.taps) < 11);
                    if plan.lower != 0 {
                        assert_ne!(plan.taps, offsets(plan.lower - 1));
                    }
                    if plan.upper != 1 << 20 {
                        assert_ne!(plan.taps, offsets(plan.upper));
                    }
                }
            }
        }
    }
}
