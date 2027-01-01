//! C6 digital baseband boundary. No aggregate can prove a valid frame.
use crate::c6_reference::fields;

pub const NAMES: [&str; 10] = [
    "brx_agc",
    "brx_error",
    "nrx_error",
    "nrx_abort",
    "nrx_bb_off",
    "mpdu",
    "end",
    "fcs_error",
    "buffer_full",
    "fifo_overflow",
];

#[derive(Debug, PartialEq, Eq)]
pub struct Audit {
    pub controls: [u32; 9],
    pub before: [u32; 10],
    pub after: [u32; 10],
    /// Changed between equal, repeated endpoint readings with stable controls.
    /// Does not establish a monotonic count or physical origin.
    pub changed: u32,
    /// Divergent adjacent reads or controls. Do not calculate a delta.
    pub ambiguous: u32,
}
pub fn ready(line: &str, i: usize) -> Option<[[u32; 5]; 4]> {
    crate::c6_queue::checkpoints(line, i, matches!(i, 1 | 2), false)
}
pub fn verify(lines: [&str; 3], i: usize) -> Option<Audit> {
    boundary(lines, i, false, false, false)
}

/// Check the CKGEN-only experiment separately from v52's BB reset.
pub fn verify_clock(lines: [&str; 3], i: usize) -> Option<Audit> {
    boundary(lines, i, true, false, false)
}

pub fn verify_hold(lines: [&str; 3], i: usize) -> Option<Audit> {
    boundary(lines, i, true, true, false)
}

pub fn clock(line: &str, i: usize) -> Option<[u32; 5]> {
    supply(line, i, false)
}

pub fn held_clock(line: &str, i: usize) -> Option<[u32; 5]> {
    supply(line, i, true)
}
fn supply(line: &str, i: usize, both: bool) -> Option<[u32; 5]> {
    let seen = fields(line, "CKGEN", i)?;
    let base = match i {
        0 | 3 => 0,
        1 | 2 => 10,
        _ => return None,
    };
    let during = if i == 2 || (both && i == 1) { 14 } else { base };
    (seen == [base, during, during, base, 250]).then_some(seen)
}

/// Only the initial off window pulses reset. The RF supplies are off.
pub fn verify_sequence(lines: [&str; 3], i: usize) -> Option<Audit> {
    boundary(lines, i, true, true, true)
}
fn boundary(lines: [&str; 3], i: usize, clock: bool, both: bool, sequence: bool) -> Option<Audit> {
    let controls = fields(lines[0], "BBGATE", i)?;
    let [off, held, released, start, end, bb0, bb1, ctrl0, ctrl1] = controls;
    let active = matches!(i, 1 | 2);
    let power = if clock && (i == 2 || (both && i == 1)) {
        14
    } else if active {
        10
    } else {
        0
    };
    if i >= 4
        || [off, held, released, start, end]
            != [
                0,
                u32::from((!clock && i == 2) || (sequence && i == 0)) << 8,
                0,
                power,
                power,
            ]
        || (bb0 | bb1) & !0x802 != 0
        || bb0 & 2 != 2 * u32::from(active)
        || bb1 & 2 != bb0 & 2
        || (ctrl0 | ctrl1) > 15
    {
        return None;
    }
    let before: [u32; 10] = fields(lines[1], "BBPRE", i)?;
    let after: [u32; 10] = fields(lines[2], "BBPOST", i)?;
    let (changed, ambiguous) = compare(before, after, ctrl0 == ctrl1 && bb0 == bb1)?;
    Some(Audit {
        controls,
        before,
        after,
        changed,
        ambiguous,
    })
}

/// Compare only stable adjacent reads with unchanged control projections.
pub(crate) fn compare(before: [u32; 10], after: [u32; 10], stable: bool) -> Option<(u32, u32)> {
    let mut changed = 0;
    let mut ambiguous = 0;
    for (j, (a, b)) in before.into_iter().zip(after).enumerate() {
        let max = if j < 5 { 1023 } else { 65535 };
        if ((a | b) & 0xffff) > max || (a | b) >> 16 > max {
            return None;
        }
        if !stable || a >> 16 != a & 65535 || b >> 16 != b & 65535 {
            ambiguous |= 1 << j;
        } else if a != b {
            changed |= 1 << j;
        }
    }
    Some((changed, ambiguous))
}
