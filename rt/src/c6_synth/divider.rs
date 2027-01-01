//! Fixed channel 6, 40 MHz reference. Conditional arithmetic only.
//! There is no PLL lock or carrier-frequency measurement in this model.
use super::{RESET, check, packed};
use crate::c6_reference::fields;

const SCALE: u64 = 1 << 19;
const STEP: u64 = 60_000_000;
const OFFSET: u64 = 37_000_000;
const TAIL: u8 = 7;

/// Holding the bottom three bits fixed, round to the nearest pair of
/// middle bytes. The board accepts only the observed reset tail of seven.
pub const fn nearest(tail: u8) -> Option<u16> {
    if tail > 7 {
        return None;
    }
    Some(((OFFSET * SCALE - tail as u64 * STEP + 4 * STEP) / (8 * STEP)) as u16)
}
pub const TARGET: u16 = match nearest(TAIL) {
    Some(v) => v,
    None => panic!("invalid tail"),
};
const _: () = assert!(packed(RESET) ^ packed(TARGET) == 1 << 22);

/// Register bytes in bus order, with the local reset integer and tail.
pub const fn modeled_hz(value: u32) -> Option<u32> {
    let [integer, hi, lo, low3] = value.to_be_bytes();
    if integer != 8 || low3 > 7 {
        return None;
    }
    let frac = u16::from_be_bytes([hi, lo]) as u64 * 8 + low3 as u64;
    Some(2_400_000_000 + ((frac * STEP + SCALE / 2) / SCALE) as u32)
}

/// Two separate projections. Never copy readback into the control port.
pub const fn readback(low: u8, flags: u8) -> u16 {
    low as u16 | (((flags as u16 >> 2) & 1) << 8)
}
pub const fn control(low: u8, flags: u8) -> u16 {
    low as u16 | (((flags as u16 >> 4) & 1) << 8)
}

/// Each word consists of two consecutive reads of the same control pair.
/// All ones is reserved as an I/O error. No particular coarse code is required.
pub fn stable(word: u32) -> Option<u16> {
    (word != u32::MAX && word >> 16 == word & 65535).then_some(word as u16)
}

#[derive(Debug, Eq, PartialEq)]
pub struct Trial {
    pub control: [u16; 2],
    pub readback: [[u16; 4]; 2],
    pub restored: usize,
}
impl core::fmt::Display for Trial {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let hz = modeled_hz(packed(TARGET)).ok_or(core::fmt::Error)?;
        write!(
            f,
            "DIV55 word={TARGET} modeled_hz={hz} restored={} control={},{}",
            self.restored, self.control[0], self.control[1]
        )?;
        for [a, b, c, d] in self.readback {
            write!(f, " {a},{b},{c},{d}")?;
        }
        write!(f, " lock=unknown rf=0")
    }
}

/// Reject mixed releases, changed controls and a retained reference profile.
pub fn verify(rows: [&str; 4], nrx: &str, controls: [&str; 4]) -> Option<Trial> {
    if nrx.split_ascii_whitespace().nth(1)? != "386151343" {
        return None;
    }
    let audit = check(rows, nrx, 99, TARGET)?;
    let mut codes = [0; 2];
    for (i, row) in controls.into_iter().enumerate() {
        let pair: [u32; 4] = fields(row, "COARSE", i)?;
        if matches!(i, 0 | 3) {
            if pair != [0; 4] {
                return None;
            }
        } else {
            let initial = stable(pair[0])?;
            if pair != [pair[0]; 4] {
                return None;
            }
            let [low, flags] = initial.to_le_bytes();
            codes[i - 1] = control(low, flags);
        }
    }
    Some(Trial {
        control: codes,
        readback: audit.code,
        restored: audit.restored,
    })
}
