//! Passive C6 modem clocks. The host independently checks every full
//! readback including unmodified high bits. Never infer oscillation here.
use crate::c6_reference::fields;

const FULL: u32 = 0x00f9_ffff;
const LOW: u32 = 0x1ffff;
const BASE: u32 = FULL & !0x8200;
const FE_PAIR: u32 = 0x1800;
pub const WORDS: usize = 13;

/// Expected low 17 bits of ENABLE and FORCE in each running window.
pub fn active(mode: &str, i: usize) -> Option<[u32; 2]> {
    match (mode, i) {
        (
            "free6" | "fe6" | "analog6" | "index6" | "reverse6" | "bbadc6" | "rate6" | "speed6"
            | "edge6" | "flip6" | "rfpath6" | "bbseq6" | "bbrev6" | "bbread6" | "iqctrl6"
            | "iqstep6" | "gaincode6" | "pbus6" | "rfsel6" | "aux6" | "cfg6" | "track6" | "sdm6"
            | "noise6" | "stream6" | "pace6",
            0 | 3,
        ) => Some([LOW, LOW]),
        ("free6", 1) => Some([LOW, BASE & LOW]),
        ("free6", 2) | ("fe6", 1) => Some([LOW, 0]),
        ("fe6", 2)
        | (
            "analog6" | "index6" | "reverse6" | "bbadc6" | "rate6" | "speed6" | "edge6" | "flip6"
            | "rfpath6" | "bbseq6" | "bbrev6" | "bbread6" | "iqctrl6" | "iqstep6" | "gaincode6"
            | "pbus6" | "rfsel6" | "aux6" | "cfg6" | "track6" | "sdm6" | "noise6" | "stream6"
            | "pace6",
            1 | 2,
        ) => Some([LOW & !FE_PAIR, 0]),
        _ => None,
    }
}

pub fn verify(line: &str, mode: &str, i: usize) -> Option<[u32; WORDS]> {
    let [en, fo] = active(mode, i)?;
    let r = fields(line, "RXCLK", i)?;
    let start = if matches!(i, 1 | 2) { BASE } else { FULL };
    let enable = (FULL & !LOW) | en;
    let force = (FULL & !LOW) | fo;
    (r == [
        FULL, start, FULL, force, enable, force, enable, force, FULL, force, FULL, start, 250,
    ])
    .then_some(r)
}
