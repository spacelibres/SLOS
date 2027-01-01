//! Frozen live C6 input controls. Neither a callback nor a control word is an FCS.
use crate::{c6_analog::Pair, c6_reference::fields};
pub const WORDS: usize = 9;
pub const BASE: usize = 383;
pub const WINDOW: usize = WORDS * crate::c6_live::TICKS.len();
pub type Row = [u32; WORDS];
pub const LIMIT: usize = 32;

#[derive(Debug, PartialEq, Eq)]
pub struct Capture {
    pub inputs: [Row; 4],
    calls: [Row; LIMIT],
    saved: usize,
}

pub fn input(line: &str, i: usize, analog: Pair) -> Option<Row> {
    let row: Row = fields(line, "INPUT", i)?;
    let ctrl = ((row[0] & 2) << 12) | ((row[5] >> 29 & 1) << 12);
    (i < 20
        && row != [u32::MAX; WORDS]
        && [analog[1], analog[5]].iter().all(|v| v & 0x3000 == ctrl))
    .then_some(row)
}

impl Capture {
    pub(crate) fn new() -> Self {
        Self {
            inputs: [[0; WORDS]; 4],
            calls: [[0; WORDS]; LIMIT],
            saved: 0,
        }
    }
    pub(crate) fn read_calls(
        &mut self,
        lines: &mut core::str::Lines<'_>,
        count: u32,
    ) -> Option<()> {
        self.saved = (count as usize).min(LIMIT);
        for (i, row) in self.calls[..self.saved].iter_mut().enumerate() {
            *row = fields(lines.next()?, "CALL", i)?;
            if *row == [u32::MAX; WORDS] || row[0] & 2 == 0 {
                return None;
            }
        }
        Some(())
    }
    pub fn calls(&self) -> &[Row] {
        &self.calls[..self.saved]
    }
}

/// Compute bits set in every sample, and bits that changed at least once.
/// An absent callback must not be represented as a zero-valued observation.
pub fn summarize(rows: &[Row]) -> Option<(Row, Row)> {
    let mut all = *rows.first()?;
    let mut any = all;
    for row in &rows[1..] {
        for i in 0..WORDS {
            all[i] &= row[i];
            any[i] |= row[i];
        }
    }
    Some((all, core::array::from_fn(|i| any[i] ^ all[i])))
}

pub fn stable_difference(a: &[Row], b: &[Row]) -> Option<Row> {
    let (x, xvar) = summarize(a)?;
    let (y, yvar) = summarize(b)?;
    Some(core::array::from_fn(|i| {
        (x[i] ^ y[i]) & !(xvar[i] | yvar[i])
    }))
}
