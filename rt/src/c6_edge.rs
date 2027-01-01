//! C6 front end ADC edge observation. Register state only, no frequency claim.
use crate::c6_reference::fields;
pub const MASK: u32 = 3 << 8;
pub const STEPS: [u32; 3] = [2 << 8, 3 << 8, 0];
pub const WORDS: usize = 10;
pub type Row = [u32; WORDS];

pub fn selected(mode: &str, i: usize) -> Option<bool> {
    match (mode, i) {
        ("edge6", 1 | 2) => Some(i == 2),
        ("flip6", 1 | 2) => Some(i == 1),
        _ => None,
    }
}
pub const fn initial(v: u32) -> bool {
    v & 0x8000_c300 == 0
}
pub fn verify(line: &str, mode: &str, i: usize) -> Option<Row> {
    let pulse = selected(mode, i)?;
    let row: Row = fields(line, "EDGE", i)?;
    let [
        before,
        first,
        second,
        released,
        elapsed1,
        elapsed2,
        count,
        drift,
        tail,
        writes,
    ] = row;
    let [lo, hi, _] = if pulse { STEPS } else { [0; 3] };
    (initial(before)
        && first == before | lo
        && second == before | hi
        && released == before
        && (1..=20).contains(&elapsed1)
        && (1..=20).contains(&elapsed2)
        && count == 250
        && drift == 0
        && tail == before
        && writes == if pulse { 3 } else { 0 })
    .then_some(row)
}
