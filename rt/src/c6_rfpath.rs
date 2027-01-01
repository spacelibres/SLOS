//! Receive-path control reads. Never treat a window comparator as a lock detector.
use crate::c6_reference::fields;

pub const WORDS: usize = 8;
pub type Capture = [u32; WORDS];
pub const MASK: [u8; 8] = [0x20, 0x40, 0x0b, 2, 1, 0x20, 0x20, 0x20];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    /// 62.0,3,16; 63.1,2; 67.2,24,25 in bus order.
    pub controls: [u8; 8],
    pub coarse: [u8; 2],
    pub table3: u8,
    pub bbpll4: u8,
    /// 62.5,6,7,12. Status can change between consecutive reads.
    pub status: [[u8; 4]; 2],
}
impl Sample {
    pub fn selected(self) -> [u8; 8] {
        core::array::from_fn(|i| self.controls[i] & MASK[i])
    }
}

pub fn decode(row: Capture) -> Option<Sample> {
    let [a, b, c, d, e, f, g, h] = row;
    if a != e || b != f || (c ^ g) & 0xff00_ffff != 0 || (d ^ h) >> 24 != 0 {
        return None;
    }
    let [lo, hi, first, table3] = c.to_le_bytes();
    let controls = (a as u64 | (b as u64) << 32).to_le_bytes();
    // Reject unresponsive banks even if the two reads match.
    for bank in [&controls[..3], &controls[3..5], &controls[5..]] {
        if bank.iter().all(|&v| v == 0) || bank.iter().all(|&v| v == 255) {
            return None;
        }
    }
    let status = |word: u32, cmp| {
        let [x, y, z, _] = word.to_le_bytes();
        [x, y, z, cmp]
    };
    let bbpll4 = (d >> 24) as u8;
    if !matches!(bbpll4, 0x63 | 0x6b) {
        return None;
    }
    Some(Sample {
        controls,
        coarse: [lo, hi],
        table3,
        bbpll4,
        status: [status(d, first), status(h, (g >> 16) as u8)],
    })
}

pub fn verify(line: &str, i: usize) -> Option<Sample> {
    if i > 4 {
        return None;
    }
    decode(fields(line, "RFPATH", i)?)
}

/// Startup, then armed and stopped in each of two active windows.
pub fn check(rows: [Sample; 5]) -> bool {
    let first = rows[0];
    rows.iter().all(|s| {
        s.controls == first.controls
            && s.coarse == first.coarse
            && s.table3 == first.table3
            && s.bbpll4 == 0x63
    })
}
