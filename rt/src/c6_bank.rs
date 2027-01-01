//! Read-only audit of the C6 staging-port and AGC limit experiment.
//! A staged tuple cannot authenticate or restore the underlying gain SRAM.
pub const BASE: [u8; 4] = [81, 66, 66, 96];
pub const LIMITS: [u8; 4] = [79, 78, 78, 79];
pub const SHIFTS: [u32; 4] = [8, 18, 2, 4];
pub const MASKS: [u32; 4] = [127 << 8, 127 << 18, 127 << 2, 255 << 4];

pub fn unpack(v: [u32; 4]) -> [u8; 4] {
    core::array::from_fn(|i| ((v[i] & MASKS[i]) >> SHIFTS[i]) as u8)
}
pub fn adjusted(v: [u32; 4]) -> [u32; 4] {
    core::array::from_fn(|i| (v[i] & !MASKS[i]) | (u32::from(LIMITS[i]) << SHIFTS[i]))
}
/// Neither the legacy bit 17 nor the newer bit 19 may be asserted.
pub fn address(i: u32) -> Option<u32> {
    (i < 64).then_some(0x7ff | (i << 11))
}
#[derive(Debug, PartialEq, Eq)]
pub struct Audit {
    pub applied: [[u8; 4]; 2],
    pub at_50: u32,
    pub restored: u32,
}
pub fn verify(rows: [&str; 2]) -> Option<Audit> {
    let mut audit = Audit {
        applied: [[0; 4]; 2],
        at_50: 0,
        restored: 0,
    };
    for (i, row) in rows.into_iter().enumerate() {
        let mut fields = row
            .strip_prefix("BANK ")?
            .strip_suffix(" rf=0")?
            .split_ascii_whitespace();
        if fields.next()?.parse::<usize>().ok()? != i + 1 {
            return None;
        }
        let mut r = [0u32; 16];
        for v in &mut r {
            *v = fields.next()?.parse().ok()?;
        }
        let applied = r[7].to_le_bytes();
        if fields.next().is_some()
            || r[..6] != [64, 0, 1, 158, 0, 1]
            || r[6].to_le_bytes() != BASE
            || applied != [BASE, LIMITS][i]
            || r[8..10] != [250, 1]
            || !(1..=0x3ffff).contains(&r[10])
            || r[10] != r[11]
            || i == 1 && r[10] != audit.at_50
            || r[12..] != [1, 1, 250, 1]
        {
            return None;
        }
        audit.applied[i] = applied;
        audit.at_50 = r[10];
        audit.restored += r[9];
    }
    Some(audit)
}
