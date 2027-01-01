//! Fixed read-only paired control observations. No inference of RF lock.
use crate::c6_reference::fields;
pub const WORDS: usize = 8;
pub const WINDOW: usize = WORDS * crate::c6_live::TICKS.len();
pub type Pair = [u32; WORDS];

pub(crate) fn parse(line: &str, i: usize, power: u32) -> Option<Pair> {
    let r: Pair = fields(line, "ANALOG", i)?;
    for half in r.as_chunks::<4>().0 {
        if half[0] > 0x1ffff
            || half[1] > 0x3fff
            || half[1] & 15 != power
            || half[2] > 0x3ffff
            || half[3] > 0xffffff
        {
            return None;
        }
    }
    // The wait predicate, live selector and CCA byte can change. Do not
    // require these fields to agree or turn them into a packet count.
    (r[0] as u16 == r[4] as u16 && r[1] == r[5] && (r[3] >> 8) == (r[7] >> 8)).then_some(r)
}
pub fn pure(line: &str, i: usize) -> Option<Pair> {
    if i >= 20 {
        return None;
    }
    let active = (5..15).contains(&i);
    let r = parse(line, i, if active { 14 } else { 0 })?;
    (!active || r[1] & 8192 != 0).then_some(r)
}
