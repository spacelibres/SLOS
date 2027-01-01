//! Receive index experiment. The adjacent FE field is consistent with a second
//! segment, not an independently selectable Wi-Fi gain.
use crate::c6_reference::fields;

pub const MASK: u32 = 0xff00_0000;
pub const WORDS: usize = 7;
const FORCE: u32 = 1 << 23;
const SECOND_BASE: u8 = 80;
const MAX_OFFSET: u8 = 79;

/// Offline only. A reset field outside the generated range does not attest
/// to any table contents. The upper boundary is not an MMIO write value.
pub fn secondary_offset(bound: u8) -> Option<u8> {
    bound.checked_sub(SECOND_BASE).filter(|&x| x <= MAX_OFFSET)
}

/// Fixed paired experiment. Deliberately omit an arbitrary index API.
pub fn selected(mode: &str, window: usize) -> Option<u32> {
    match (mode, window) {
        ("index6", 1) | ("reverse6", 2) => Some(48),
        ("index6", 2) | ("reverse6", 1) => Some(50),
        _ => None,
    }
}

pub fn armed(mode: &str, window: usize, original: u32, limits: u32) -> Option<u32> {
    let index = selected(mode, window)?;
    if original >> 24 != 48
        || original & FORCE != 0
        || (original >> 8) & 127 != 79
        || limits != 0xc04f
    {
        return None;
    }
    Some((original & !MASK) | (index << 24))
}

pub fn verify(line: &str, mode: &str, window: usize) -> Option<[u32; WORDS]> {
    let row = fields(line, "INDEX", window)?;
    let [before, on, tail, after, limits, restored, polls] = row;
    let expected = armed(mode, window, before, limits)?;
    (on == expected && tail == expected && after == before && restored == limits && polls == 250)
        .then_some(row)
}

pub fn running(line: &str, mode: &str, i: usize) -> Option<crate::c6_analog::Pair> {
    let pair = crate::c6_analog::pure(line, i)?;
    let index = match i / 5 {
        0 | 3 => 48,
        w => selected(mode, w)?,
    };
    if !matches!(mode, "index6" | "reverse6") {
        return None;
    }
    (pair[3] >> 8 == (index << 8) | 192 && pair[7] >> 8 == (index << 8) | 192).then_some(pair)
}
