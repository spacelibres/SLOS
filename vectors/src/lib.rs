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
/// Cases 74..78 target the 16th band. Cases 79..82 repeat tone 1
/// with unequal cuts. All retain the same output endpoints.
/// Cases 83..87 cover ticks 510..514 around the 32nd harmonic.
/// Cases 88..92 cover ticks 1022..1026 around the 64th harmonic.
/// Cases 93..97 repeat 88..92 with signed linear interpolation.
pub const CASES: u32 = 97;

pub fn segment(case: u32, index: usize) -> (usize, usize) {
    if case == 82 && index < 15 {
        // Each triple covers exactly 3*LEN, with both admitted extremes.
        let (offset, len) = [(0, 11000), (11000, 9600), (20600, 10120)][index % 3];
        return (index / 3 * 3 * LEN + offset, len);
    }
    let skew = match case {
        79 => 640,
        80 => 1,
        81 => [17, 129, 255, 511, 97, 383, 513, 317][index / 2],
        _ => 0,
    };
    if index.is_multiple_of(2) {
        (index * LEN, LEN - skew)
    } else {
        (index * LEN - skew, LEN + skew)
    }
}
pub type Trace = [u32; OUTPUTS];

/// Nearest entry from a 1024-phase sinusoid of amplitude 480.
fn knot(p: u32) -> i32 {
    let p = p & 1023;
    let i = (p & 255) as usize;
    let v = table::QUARTER[if p & 256 == 0 { i } else { 256 - i }];
    i32::from(if p < 512 { v } else { -v })
}
fn sine(phase: u32, fine: bool) -> u32 {
    let signed = if fine {
        let p = phase >> 6;
        let f = (phase & 63) as i32;
        let total = (64 - f) * knot(p) + f * knot(p + 1);
        // Symmetric nearest integer; ties away from zero.
        (total + 32 * total.signum()) / 64
    } else {
        knot((phase + 32) >> 6)
    };
    signed as u32 & 1023
}
pub fn word(tick: u32, index: usize) -> u32 {
    let fine = matches!(tick, 93..=97);
    let tick = match tick {
        65..=69 => tick + 61,
        70 => return 0,
        71 => return 0x7fe00,
        72 => return (index as u32) & 1023,
        73 => return ((index as u32) & 1023) << 10,
        74..=78 => tick + 180,
        79..=82 => 1,
        83..=87 => tick + 427,
        88..=92 => tick + 934,
        93..=97 => tick + 929,
        other => other,
    };
    let phase = (index as u32).wrapping_mul(tick) & 65535;
    sine(phase + 16384, fine) | (sine(phase, fine) << 10)
}
pub fn run(tick: u32, bank: &mut [u32; 16384]) -> Trace {
    assert!((1..=CASES).contains(&tick));
    bank.fill(MARK);
    let mut filter = Filter::default();
    let mut result = [0; OUTPUTS];
    let mut n = 0;
    for segment in 0..SEGMENTS {
        let (start, len) = self::segment(tick, segment);
        for k in start..start + len {
            bank[k % 16384] = word(tick, k);
        }
        filter
            .consume(
                bank,
                (start % 16384) as u32,
                ((start + len) % 16384) as u32,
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
