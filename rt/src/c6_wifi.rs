//! C6 digital Wi-Fi initialization report and descriptor checks.
use super::wifi::{FCS, HEADER, MAX_RAW};
use slos_ipc::stream::crc32;
/// Validate the candidate C6 receive envelope on a retired, CPU-owned buffer.
/// This is distinct from the public ESP-IDF promiscuous callback layout.
/// Never expose station identifiers, body bytes or radio metadata.
pub fn rx_fcs(bytes: &[u8]) -> bool {
    let Some(header) = bytes.get(..84) else {
        return false;
    };
    let extra = u16::from_le_bytes([header[33], header[34]]) as usize;
    let Some(rest) = bytes.get(84 + extra..) else {
        return false;
    };
    if rest.len() < 8 || header[8] != 0 || rest[4] != 0 {
        return false;
    }
    let len = usize::from(u16::from_le_bytes([rest[0], rest[1]]) & 0x3fff);
    if !(HEADER + FCS..=MAX_RAW + FCS).contains(&len) {
        return false;
    }
    let Some(frame) = rest.get(8..8 + len) else {
        return false;
    };
    let (data, tail) = frame.split_at(len - FCS);
    data[0] & 0x0f == 8 && crc32(data).to_le_bytes() == tail
}

/// Public counters from two distinct C6 RX queue initializations.
/// No frame contents, physical-layer validation or claims about an access point.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Audit {
    pub ready_us: [u32; 2],
    pub listen_us: u32,
    pub completions: u32,
    pub data_fcs: u32,
}

pub fn verify(rows: [&str; 2]) -> Option<Audit> {
    let mut audit = Audit::default();
    for (i, line) in rows.iter().enumerate() {
        let mut fields = line
            .strip_prefix("WIFI ")?
            .strip_suffix(" rf=0")?
            .split_ascii_whitespace();
        let mut r = [0u32; 20];
        for word in &mut r {
            *word = fields.next()?.parse().ok()?;
        }
        let base = 0x20100 + 0x20000 * i as u32;
        if fields.next().is_some()
            || r[..5] != [i as u32, 0xf9ffff, 0xf9ffff, 3, 1]
            || !(1..=1000).contains(&r[5])
            || r[6..10] != [0x800000 | base, base, 0x80000000, base]
            || !(250000..=250100).contains(&r[10])
            || r[15] != 1
            || r[18..] != [0, 1]
        {
            return None;
        }
        // A receive event alone is insufficient. Last, next, ownership and
        // buffer changes must all agree with a finite linked list.
        let (count, next, last) = match r[16] {
            0 => (0, base, 0),
            0x11 => (1, base + 32, base),
            0x33 => (2, 0, base + 32),
            _ => return None,
        };
        if r[11] != if count == 0 { 0 } else { 1 << 14 }
            || r[12..15] != [next, last, 0x40800000 | last]
            || r[17] & !(r[16] & 3) != 0
        {
            return None;
        }
        audit.ready_us[i] = r[5];
        audit.listen_us += r[10];
        audit.completions += count;
        audit.data_fcs += r[17].count_ones();
    }
    Some(audit)
}
impl core::fmt::Display for Audit {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "INIT queues=2 ready_us={},{} listen_us={} returned={} data_fcs={} phy=0 rf=0",
            self.ready_us[0], self.ready_us[1], self.listen_us, self.completions, self.data_fcs
        )
    }
}
