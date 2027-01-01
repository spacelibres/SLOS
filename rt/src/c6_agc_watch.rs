//! Read-only statistics for the seven-bit 0x708c projection. Each software
//! poll is one observation, with no assumption about RF or sample rates.
pub const WORDS: usize = 8;
pub const BASE: usize = crate::c6_pbus::BASE + crate::c6_pbus::WINDOW;
pub type Row = [u32; WORDS];
pub const COUNT: u32 = 7500;

pub fn push(row: &mut Row, raw: u32, inhibited: bool) {
    let code = (raw >> 12) & 127;
    let [n, min, max, first, last, changes, below, held] = row;
    if *n == COUNT {
        return;
    }
    if *n == 0 {
        *first = code;
        *min = code;
        *max = code;
    } else {
        *changes += u32::from(*last != code);
        *min = (*min).min(code);
        *max = (*max).max(code);
    }
    *last = code;
    *below += u32::from(code < 70);
    *held += u32::from(inhibited);
    *n += 1;
}

pub fn release(mode: &str, profile: u32) -> bool {
    matches!(
        (mode, profile),
        ("track6", 24) | ("sdm6" | "noise6" | "stream6" | "pace6", 23 | 24)
    )
}

pub fn parse(line: &str, i: usize) -> Option<Row> {
    parse_for("track6", line, i)
}

pub fn parse_for(mode: &str, line: &str, i: usize) -> Option<Row> {
    if !matches!(mode, "track6" | "sdm6" | "noise6" | "stream6" | "pace6") {
        return None;
    }
    let r: Row = crate::c6_reference::fields(line, "AGCW", i)?;
    let [n, min, max, first, last, changes, below, held] = r;
    if i >= 4
        || n != COUNT
        || min > max
        || max > 127
        || !(min..=max).contains(&first)
        || !(min..=max).contains(&last)
        || changes >= n
        || (min == max) != (changes == 0)
        || (changes == 1 && (first.min(last) != min || first.max(last) != max))
        || (changes == 2 && first == last && first != min && first != max)
        || below > n
        || (below == 0) != (min >= 70)
        || (below == n) != (max < 70)
        || held != if i == 1 && mode == "track6" { n } else { 0 }
    {
        return None;
    }
    Some(r)
}

pub const fn gate(tracking: bool) -> u32 {
    if tracking { 0xb1 } else { 0xf1 }
}
pub const fn control(tracking: bool) -> u32 {
    if tracking { 68 } else { 100 }
}
