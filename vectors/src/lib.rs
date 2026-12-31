//! Reproducible integer inputs. The phase step is a multiple of Fout/16.
//! No target-specific trigonometry is used by the three executors.
#![no_std]
#![forbid(unsafe_code)]
mod table;
use slos_rt::decimate::{Filter, STEP};
pub const MARK: u32 = 0xd96a99c3;
pub const LEN: usize = 10240;
pub const SEGMENTS: usize = 16;
pub const OUTPUTS: usize = LEN * SEGMENTS / (STEP as usize) - 3;
pub const TONES: u32 = 64;
/// Cases 65..69 cover the 8th folding band, 70..73 exercise steady lanes.
pub const CASES: u32 = 73;
pub type Trace = [u32; OUTPUTS];

/// Nearest entry from a 1024-phase sinusoid of amplitude 480.
fn sine(phase: u32) -> u32 {
    let p = ((phase + 32) >> 6) & 1023;
    let i = (p & 255) as usize;
    let v = table::QUARTER[if p & 256 == 0 { i } else { 256 - i }];
    let signed = if p < 512 { v } else { -v };
    signed as u32 & 1023
}
pub fn word(tick: u32, index: usize) -> u32 {
    let tick = match tick {
        65..=69 => tick + 61,
        70 => return 0,
        71 => return 0x7fe00,
        72 => return (index as u32) & 1023,
        73 => return ((index as u32) & 1023) << 10,
        other => other,
    };
    let phase = (index as u32).wrapping_mul(tick) & 65535;
    sine(phase + 16384) | (sine(phase) << 10)
}
pub fn run(tick: u32, bank: &mut [u32; 16384]) -> Trace {
    assert!((1..=CASES).contains(&tick));
    bank.fill(MARK);
    let mut filter = Filter::default();
    let mut result = [0; OUTPUTS];
    let mut n = 0;
    for segment in 0..SEGMENTS {
        let start = segment * LEN;
        for k in start..start + LEN {
            bank[k % 16384] = word(tick, k);
        }
        filter
            .consume(
                bank,
                (start % 16384) as u32,
                ((start + LEN) % 16384) as u32,
                MARK,
                |at, w| {
                    assert_eq!(at, (n as u32 + 4) * STEP);
                    result[n] = w;
                    n += 1;
                },
            )
            .expect("synthetic bank");
    }
    assert_eq!(n, OUTPUTS);
    result
}

pub fn energy(trace: &Trace) -> u64 {
    trace
        .iter()
        .flat_map(|w| [*w as i16, (w >> 16) as i16])
        .map(|v| i64::from(v).pow(2) as u64)
        .sum()
}
