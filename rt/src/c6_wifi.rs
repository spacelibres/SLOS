//! C6 digital Wi-Fi initialization report and descriptor checks.
use super::wifi::{FCS, HEADER, MAX_RAW};
use slos_ipc::stream::crc32;
/// Validate the candidate C6 receive envelope on a retired, CPU-owned buffer.
/// This is distinct from the public ESP-IDF promiscuous callback layout.
/// Never expose station identifiers, body bytes or radio metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Data,
    Beacon,
}
/// Fixed C6 lab slot. This is a candidate DMA format, not the SDK callback.
pub const RX_CAPACITY: usize = 1700;

/// Receipt from one retired slot. No frame bytes or identifiers are retained.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Receipt {
    pub written: u32,
    pub frame_len: u32,
    pub valid_fcs: bool,
    pub kind: Option<Kind>,
    pub channel: Option<u8>,
    pub target: bool,
}

/// The board caller must establish quiescence, pointer integrity and slot
/// ownership of the backing memory before obtaining a shared reference.
/// A returned descriptor can still have a malformed envelope or bad FCS.
pub fn retired(ctrl: u32, slot: &[u8; RX_CAPACITY], target: &[u8]) -> Option<Receipt> {
    let written = (ctrl >> 14) & 0x3fff;
    if ctrl >> 30 != 1
        || (ctrl & 0x3fff) != RX_CAPACITY as u32
        || !(1..=RX_CAPACITY as u32).contains(&written)
    {
        return None;
    }
    let mut out = Receipt {
        written,
        ..Receipt::default()
    };
    if let Some(mpdu) = envelope(&slot[..written as usize]) {
        out.frame_len = mpdu.len() as u32;
        if let Some(body) = checked_mpdu(mpdu) {
            out.valid_fcs = true;
            out.kind = classify_body(body);
            if out.kind == Some(Kind::Beacon) {
                out.channel = body_channel(body);
                out.target = out.channel == Some(6) && crate::beacon::matches(body, target);
            }
        }
    }
    Some(out)
}

pub fn rx_fcs(bytes: &[u8]) -> bool {
    classify(bytes) == Some(Kind::Data)
}
fn checked_data(bytes: &[u8]) -> Option<&[u8]> {
    checked_mpdu(envelope(bytes)?)
}
/// Status and bounds only. The FCS is a separate check.
fn envelope(bytes: &[u8]) -> Option<&[u8]> {
    let header = bytes.get(..84)?;
    let extra = u16::from_le_bytes([header[33], header[34]]) as usize;
    let rest = bytes.get(84 + extra..)?;
    if rest.len() < 8 || header[8] != 0 || rest[4] != 0 {
        return None;
    }
    let len = usize::from(u16::from_le_bytes([rest[0], rest[1]]) & 0x3fff);
    if !(HEADER + FCS..=MAX_RAW + FCS).contains(&len) {
        return None;
    }
    rest.get(8..8 + len)
}
pub fn length_and_fcs(bytes: &[u8]) -> Option<(u32, bool)> {
    let frame = envelope(bytes)?;
    Some((frame.len() as u32, checked_mpdu(frame).is_some()))
}

/// Relate independent aggregate fields to the existing PHY and ENDS rows.
/// A transition in polled metadata is not a latched receive-end interrupt.
pub fn layer45(line: &str, i: usize, phy: &str, ends: [u32; 5]) -> Option<[u32; 9]> {
    let r: [u32; 9] = crate::c6_reference::fields(line, "LAYER", i)?;
    let [changes, events, returned, n0, n1, l0, l1, fcs, classified] = r;
    let field = |j| phy.split_ascii_whitespace().nth(j)?.parse::<u32>().ok();
    if i >= 4
        || changes > ends[0]
        || (changes == 0) != (ends[4] == 0)
        || events != field(19)?
        || returned != field(24)? & 3
        || classified != field(25)? | field(5)?
        || classified & !fcs != 0
        || fcs & !returned != 0
    {
        return None;
    }
    for (j, (n, len)) in [(n0, l0), (n1, l1)].into_iter().enumerate() {
        if (returned >> j & 1 != 0) != (n != 0)
            || n > 1700
            || (len != 0
                && (!(HEADER + FCS..=MAX_RAW + FCS).contains(&(len as usize)) || len + 92 > n))
            || (fcs >> j & 1 != 0 && len == 0)
        {
            return None;
        }
    }
    Some(r)
}

pub(crate) fn checked_mpdu(frame: &[u8]) -> Option<&[u8]> {
    let len = frame.len();
    if !(HEADER + FCS..=MAX_RAW + FCS).contains(&len) {
        return None;
    }
    let (data, tail) = frame.split_at(len - FCS);
    if crc32(data).to_le_bytes() != tail {
        return None;
    }
    Some(data)
}
pub fn classify(bytes: &[u8]) -> Option<Kind> {
    classify_body(checked_data(bytes)?)
}

pub(crate) fn classify_body(data: &[u8]) -> Option<Kind> {
    if data[0] & 0x0f == 8 {
        return Some(Kind::Data);
    }
    crate::beacon::valid(data).then_some(Kind::Beacon)
}

/// A channel advertised by a checked infrastructure beacon. This is neither
/// source authentication nor a measurement of the receiver frequency.
pub fn beacon_channel(bytes: &[u8]) -> Option<u8> {
    body_channel(checked_data(bytes)?)
}

pub(crate) fn body_channel(data: &[u8]) -> Option<u8> {
    crate::beacon::channel(data)
}

/// Only for a quiescent, retired DMA buffer. Missing FCS is a rejection.
pub fn target_beacon(bytes: &[u8], name: &[u8]) -> bool {
    checked_data(bytes).is_some_and(|body| crate::beacon::matches(body, name))
}

/// Bind the reported target slots to the channel-6 and FCS-checked beacon slots.
pub fn matched49(row: &str, i: usize, setup: &str, layer: [u32; 9], phy: &str) -> Option<u32> {
    if i >= 2 {
        return None;
    }
    let [mask] = crate::c6_reference::fields(row, "MATCH", i)?;
    let step: [u32; 5] = crate::c6_reference::fields(setup, "SETUP", i + 1)?;
    let beacons = phy.split_ascii_whitespace().nth(5)?.parse::<u32>().ok()?;
    (mask <= 3 && mask & !(step[4] & beacons & layer[2] & layer[7] & layer[8]) == 0).then_some(mask)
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
    verify_pair(rows, [0, 0])
}
fn verify_pair(rows: [&str; 2], beacons: [u32; 2]) -> Option<Audit> {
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
            || (r[17] | beacons[i]) & !(r[16] & 3) != 0
            || r[17] & beacons[i] != 0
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

/// Two off/on and on/off pairs, both banks in both states.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FrontAudit {
    pub listen_us: [u32; 2],
    pub returned: [u32; 2],
    pub data: [u32; 2],
    pub beacons: [u32; 2],
}
pub const RX_ACTIVE: u32 = 0xbd | (0x100 << 9) | (0x189 << 18);
pub fn verify_front(rows: [&str; 4]) -> Option<FrontAudit> {
    verify_controls(rows, [RX_ACTIVE; 2], 0)
}
/// AGC owns the FE fields during these windows. Verify the controls separately.
pub fn verify_auto(rows: [&str; 4]) -> Option<FrontAudit> {
    verify_controls(rows, [0x8d; 2], 0)
}
/// Only for the observed post-reference state. AGC inhibit is set in both
/// off windows and must be released in the active windows.
pub fn verify_retained(rows: [&str; 4]) -> Option<FrontAudit> {
    verify_controls(rows, [0x8d; 2], 64)
}
pub(crate) fn verify_controls(
    rows: [&str; 4],
    enabled: [u32; 2],
    disabled: u32,
) -> Option<FrontAudit> {
    let mut audit = FrontAudit::default();
    let mut mac = [""; 4];
    let mut beacon = [0u32; 4];
    for (i, row) in rows.iter().enumerate() {
        let row = row.strip_prefix("PHY ")?;
        let (prefix, body) = row.split_at(row.find("WIFI ")?);
        let prefix = prefix.strip_suffix(' ')?;
        let mut fields = prefix.split_ascii_whitespace();
        let mut values = [0u32; 6];
        for v in &mut values {
            *v = fields.next()?.parse().ok()?;
        }
        let active = matches!(i, 1 | 2);
        let state = if active { enabled[i - 1] } else { disabled };
        if fields.next().is_some()
            || values[..4] != [u32::from(active), state, state, 1]
            || values[5] != 250
        {
            return None;
        }
        beacon[i] = values[4];
        mac[i] = body;
    }
    for (mode, pair) in [[0, 3], [2, 1]].into_iter().enumerate() {
        let result = verify_pair(pair.map(|i| mac[i]), pair.map(|i| beacon[i]))?;
        audit.listen_us[mode] = result.listen_us;
        audit.returned[mode] = result.completions;
        audit.data[mode] = result.data_fcs;
        audit.beacons[mode] = pair.map(|i| beacon[i].count_ones()).iter().sum();
    }
    Some(audit)
}
impl core::fmt::Display for FrontAudit {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "FRONT off_us={} on_us={} returned={},{} data={},{} beacons={},{} checks=1000 rf=0",
            self.listen_us[0],
            self.listen_us[1],
            self.returned[0],
            self.returned[1],
            self.data[0],
            self.data[1],
            self.beacons[0],
            self.beacons[1]
        )
    }
}
