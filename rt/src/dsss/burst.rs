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
pub fn acquire(input: &[Chip], clock: Clock) -> Result<Acquisition, Error> {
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
