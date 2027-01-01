//! Offline acquisition for a single long-preamble burst in a bounded record.
//! Explicit complex sample clock required. Never infer it from DMA throughput.
use super::{Chip, Error, Report, correlate, demod};
pub mod lab;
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

#[derive(Clone, Copy, Default)]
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
    ranked::<false>(input, clock)
}

/// Identical ranking, but carry the whole sample advance once per symbol.
/// After a valid PLCP, discard a trial if even its last chip cannot fit.
pub fn acquire_compact(input: &[Chip], clock: Clock) -> Result<Acquisition, Error> {
    ranked::<true>(input, clock)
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

fn ranked<const COMPACT: bool>(input: &[Chip], clock: Clock) -> Result<Acquisition, Error> {
    let start = onset(input)?;
    let body = &input[start..];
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
    for trial in best {
        if trial.score == 0 {
            break;
        }
        let mut index = (trial.phase >> 20) as usize;
        let mut fraction = trial.phase & 0xfffff;
        let fits = |octets: usize| {
            let last = (192 + 8 * octets) * 11 - 1;
            !COMPACT
                || ((u64::from(trial.phase) + last as u64 * u64::from(trial.step)) >> 20)
                    < body.len() as u64
        };
        if let Ok(frame) = super::demod_checked(
            0,
            || symbol::<COMPACT>(body, &mut index, &mut fraction, trial.step),
            fits,
        ) {
            return Ok(Acquisition {
                start_sample: start,
                trial_ppm: trial.ppm,
                frame,
            });
        }
    }
    Err(Error::Sync)
}
