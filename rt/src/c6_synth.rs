//! C6 synthesizer register model for a single receive-only channel.
pub mod divider;
pub mod sdm;
/// Historical two-byte approximation. Kept for unchanged log replay.
pub const CHANNEL6: u16 = ((37u32 * 65536 + 30) / 60) as u16;

/// Nearest Hz in the nominal model. This does not measure the local oscillator.
pub const fn nominal_hz(word: u16) -> u32 {
    2_400_000_000 + ((word as u64 * 60_000_000 + 32768) / 65536) as u32
}
pub const RESET: u16 = 0xdddd;
pub const fn packed(word: u16) -> u32 {
    0x0800_0007 | ((word as u32) << 8)
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Audit {
    pub status: [u8; 4],
    pub restored: usize,
    /// Projected readback at baseline, programmed, stopped and restored.
    /// Neither a command nor a lock indication.
    pub code: [[u16; 4]; 2],
}
impl core::fmt::Display for Audit {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "DIV target_mhz=2437 word={CHANNEL6} modeled_hz={} restored={} status={},{},{},{} lock=unknown rf=0",
            nominal_hz(CHANNEL6),
            self.restored,
            self.status[0],
            self.status[1],
            self.status[2],
            self.status[3]
        )
    }
}
/// RX ratio for 80 MHz at 2437 MHz, truncated in Q23.
pub const NRX6: u32 = (23 << 24) | ((80 << 23) / 2437);
pub const MASK: u32 = 0x1fff_ffff;
pub fn verify(rows: [&str; 4], nrx: &str) -> Option<Audit> {
    check(rows, nrx, 99, CHANNEL6)
}
/// Only the isolated reference campaign observed both reset profiles.
/// Require a single BBPLL reference byte throughout all 16 snapshots.
pub fn verify_reference(rows: [&str; 4], nrx: &str) -> Option<Audit> {
    let reference = rows[0].split_ascii_whitespace().nth(2)?.parse().ok()?;
    let initial = match reference {
        99 => 386151343,
        107 => 386154197,
        _ => return None,
    };
    if nrx.split_ascii_whitespace().nth(1)?.parse::<u32>().ok()? != initial {
        return None;
    }
    check(rows, nrx, reference, CHANNEL6)
}
fn check(rows: [&str; 4], nrx: &str, reference: u32, target: u16) -> Option<Audit> {
    let mut words = nrx
        .strip_prefix("NRX ")?
        .strip_suffix(" rf=0")?
        .split_ascii_whitespace();
    let mut initial = None;
    for i in 0..4 {
        let mut r = [0u32; 4];
        for v in &mut r {
            *v = words.next()?.parse().ok()?;
        }
        let original = *initial.get_or_insert(r[0]);
        let expected = if matches!(i, 1 | 2) {
            original & !MASK | NRX6
        } else {
            original
        };
        if r != [original, expected, expected, original] {
            return None;
        }
    }
    if words.next().is_some() {
        return None;
    }

    let mut a = Audit::default();
    for (i, row) in rows.into_iter().enumerate() {
        let mut fields = row
            .strip_prefix("SYN ")?
            .strip_suffix(" rf=0")?
            .split_ascii_whitespace();
        if fields.next()?.parse::<usize>().ok()? != i {
            return None;
        }
        for phase in 0..4 {
            let mut r = [0u32; 5];
            for v in &mut r {
                *v = fields.next()?.parse().ok()?;
            }
            if i == 0 || i == 3 {
                if r != [reference, 0, 32, 0, 0] {
                    return None;
                }
                continue;
            }
            let tuned = matches!(phase, 1 | 2);
            if r[0] != (0x5b700300 | reference)
                || r[1] != packed(if tuned { target } else { RESET })
                || r[2] != 42
                || r[4] != 0x0100ab24
            {
                return None;
            }
            let [low, _, status, _] = r[3].to_le_bytes();
            let flags = r[0].to_le_bytes()[1];
            a.code[i - 1][phase] = divider::readback(low, flags);
            if r[3] & 0xffff00 != if tuned { 0x040c00 } else { 0xc00 } {
                return None;
            }
            if tuned {
                a.status[(i - 1) * 2 + phase - 1] = status
            }
            if phase == 3 {
                a.restored += 1;
            }
        }
        if fields.next().is_some() {
            return None;
        }
    }
    Some(a)
}
