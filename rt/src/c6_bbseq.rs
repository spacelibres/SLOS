//! C6 receive-only digital baseband sequencing. All words are observations.
//! Only the already used bit 1 can change during the late enable trial.
use crate::c6_reference::fields;

pub const ENABLE: u32 = 2;
pub const GATE_WORDS: usize = 14;
pub const INPUTS: usize = 8;
pub const WORDS: usize = GATE_WORDS + 2 * INPUTS;
pub const OBSERVED: u32 = (1 << 28) | (1 << 11) | ENABLE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Audit {
    pub edge: bool,
    pub gate: [u32; GATE_WORDS],
    pub before: [u32; INPUTS],
    pub stopped: [u32; INPUTS],
}

pub fn edge(reverse: bool, profile: u32) -> bool {
    profile == if reverse { 23 } else { 24 }
}

pub fn verify(lines: [&str; 2], mode: &str, i: usize) -> Option<Audit> {
    let reverse = match mode {
        "bbseq6" => false,
        "bbrev6" => true,
        _ => return None,
    };
    if i > 3 {
        return None;
    }
    let gate: [u32; GATE_WORDS] = fields(lines[0], "BBSEQ", i)?;
    let inputs: [u32; 2 * INPUTS] = fields(lines[1], "BBIN", i)?;
    let active = matches!(i, 1 | 2);
    let edge = active && edge(reverse, 22 + i as u32);
    let initial = gate[1];
    let armed = initial | if active { ENABLE } else { 0 };
    if gate[0] & ENABLE != 0
        || initial & ENABLE != 0
        || (i != 0 && gate[0] != initial)
        || gate[2] != armed
        || gate[3] != armed
        || gate[4] != if edge { initial } else { armed }
        || gate[5..12] != [armed; 7]
        || gate[12] != initial
        || gate[13] != 250
    {
        return None;
    }
    let [before, stopped] = *inputs.as_chunks::<INPUTS>().0.first_chunk::<2>()?;
    Some(Audit {
        edge,
        gate,
        before,
        stopped,
    })
}

impl Audit {
    pub fn matches_boundary(&self, controls: [u32; 9]) -> bool {
        self.gate[5] & 0x802 == controls[5] && self.gate[11] & 0x802 == controls[6]
    }

    pub fn matches_analog(&self, pair: crate::c6_analog::Pair, tick: usize) -> bool {
        tick < 5
            && [pair[1], pair[5]]
                .iter()
                .all(|v| v >> 13 == ((self.gate[6 + tick] >> 1) & 1))
    }
}
