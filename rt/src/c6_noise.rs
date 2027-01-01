//! C6 receive noise observation. Same read as the adjacent 7-bit estimator.
//! No mapping to calibrated antenna power, RF lock or a decoded packet.
use crate::c6_agc_watch::{self, COUNT};
pub const BASE: usize = c6_agc_watch::BASE + c6_agc_watch::WORDS;
pub const WORDS: usize = 13;
pub type Row = [u32; WORDS];
pub const FIRST: u32 = 1 << 23;
pub const SECOND: u32 = 1 << 28;
pub const MASK: u32 = FIRST | SECOND;

/// The observed ROM subtracts 4096 before the arithmetic right shift.
/// Keep quarter steps in the original record. Units remain unverified.
pub const fn projection(raw: u32) -> i32 {
    (((raw & 4095) as i32) - 4096) >> 2
}

pub const fn stages(initial: u32, enable: bool) -> [u32; 5] {
    let step = if enable { initial | FIRST } else { initial };
    let active = if enable { step | SECOND } else { step };
    [initial, step, active, active, initial]
}
pub fn push(row: &mut Row, raw: u32, control: u32) {
    let code = raw & 4095;
    let [
        _,
        _,
        expected,
        _,
        _,
        n,
        lo,
        hi,
        first,
        last,
        changes,
        drift,
        xor,
    ] = row;
    if *n >= COUNT {
        return;
    }
    if *n == 0 {
        *lo = code;
        *hi = code;
        *first = code;
    } else {
        *lo = (*lo).min(code);
        *hi = (*hi).max(code);
        *changes += u32::from(*last != code);
    }
    *last = code;
    *xor |= code ^ *first;
    *drift |= control ^ *expected;
    *n += 1;
}
pub fn parse(line: &str, i: usize) -> Option<Row> {
    let r: Row = crate::c6_reference::fields(line, "NOISE", i)?;
    let [
        initial,
        _,
        _,
        _,
        _,
        n,
        lo,
        hi,
        first,
        last,
        changes,
        drift,
        xor,
    ] = r;
    if i >= 4
        || r[..5] != stages(initial, i == 2)
        || n != COUNT
        || drift != 0
        || lo > hi
        || hi > 4095
        || xor > 4095
        || !(lo..=hi).contains(&first)
        || !(lo..=hi).contains(&last)
        || changes >= n
        || (changes == 0) != (lo == hi)
        || (xor == 0) != (lo == hi)
        || ((first ^ last) | (first ^ lo) | (first ^ hi)) & !xor != 0
        || (changes == 1 && (first.min(last) != lo || first.max(last) != hi || xor != first ^ last))
        || (lo != hi && xor.leading_zeros() != (lo ^ hi).leading_zeros())
    {
        return None;
    }
    Some(r)
}
