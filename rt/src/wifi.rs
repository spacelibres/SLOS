//! Infrastructure station and single-peer AP data path. Bounded, unprotected non-QoS data MPDUs only.
//! This module owns no radio. A successful TX builds a frame for a lower layer.
//! It does not report a hardware completion, association or an ACK.
use slos_ipc::stream::crc32;

pub type Address = [u8; 6];
pub const HEADER: usize = 24;
pub const MAX_RAW: usize = 1500;
pub const FCS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Error {
    Length = 1,
    Fcs = 2,
    Unsupported = 3,
    Address = 4,
    Fragment = 5,
    Duplicate = 6,
    Capacity = 7,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Received<'a> {
    pub source: Address,
    pub destination: Address,
    pub sequence: u16,
    pub body: &'a [u8],
}

/// Per-BSS sequence space. Create a new instance on link change.
pub struct Station {
    local: Address,
    bssid: Address,
    next: u16,
    last: Option<u16>,
}

fn individual(a: Address) -> bool {
    a[0] & 1 == 0 && a != [0; 6]
}

impl Station {
    pub fn new(local: Address, bssid: Address, first: u16) -> Result<Self, Error> {
        if !individual(local) || !individual(bssid) || local == bssid {
            return Err(Error::Address);
        }
        if first >= 4096 {
            return Err(Error::Length);
        }
        Ok(Self {
            local,
            bssid,
            next: first,
            last: None,
        })
    }

    /// RX input includes FCS. Reject damaged or unsupported frames before
    /// committing duplicate state. Only the immediately previous retry is filtered.
    pub fn receive<'a>(&mut self, frame: &'a [u8]) -> Result<Received<'a>, Error> {
        let (raw, sc) = data_frame(frame, 2)?;
        let destination: Address = raw[4..10].try_into().unwrap();
        let source: Address = raw[16..22].try_into().unwrap();
        if (destination != self.local && destination[0] & 1 == 0)
            || raw[10..16] != self.bssid
            || !individual(source)
        {
            return Err(Error::Address);
        }
        commit(&mut self.last, raw, sc, source, destination)
    }

    /// Build the raw station-to-AP buffer (without FCS). All validation
    /// precedes the first write and the sequence number advances only on success.
    pub fn transmit(
        &mut self,
        destination: Address,
        body: &[u8],
        out: &mut [u8],
    ) -> Result<usize, Error> {
        if destination == [0; 6] {
            return Err(Error::Address);
        }
        encode(
            &mut self.next,
            1,
            [self.bssid, self.local, destination],
            body,
            out,
        )
    }
}

/// An already-selected peer on an isolated BSS. No association, keys, bridge,
/// power saving or management frames. Recreate when the peer changes.
pub struct ApPeer {
    bssid: Address,
    peer: Address,
    next: u16,
    last: Option<u16>,
}
impl ApPeer {
    pub fn new(bssid: Address, peer: Address, first: u16) -> Result<Self, Error> {
        if !individual(bssid) || !individual(peer) || bssid == peer {
            return Err(Error::Address);
        }
        if first >= 4096 {
            return Err(Error::Length);
        }
        Ok(Self {
            bssid,
            peer,
            next: first,
            last: None,
        })
    }
    /// Accept only To-DS data for this AP or a group. No forwarding.
    pub fn receive<'a>(&mut self, frame: &'a [u8]) -> Result<Received<'a>, Error> {
        let (raw, sc) = data_frame(frame, 1)?;
        let destination: Address = raw[16..22].try_into().unwrap();
        if raw[4..10] != self.bssid
            || raw[10..16] != self.peer
            || (destination != self.bssid && destination[0] & 1 == 0)
        {
            return Err(Error::Address);
        }
        commit(&mut self.last, raw, sc, self.peer, destination)
    }
    /// Local-origin From-DS data, without FCS. No third-party source.
    pub fn transmit(
        &mut self,
        destination: Address,
        body: &[u8],
        out: &mut [u8],
    ) -> Result<usize, Error> {
        if destination != self.peer && destination[0] & 1 == 0 {
            return Err(Error::Address);
        }
        encode(
            &mut self.next,
            2,
            [destination, self.bssid, self.bssid],
            body,
            out,
        )
    }
}

// One shared validator for both directions. Check FCS before using addresses.
fn data_frame(frame: &[u8], direction: u8) -> Result<(&[u8], u16), Error> {
    if !(HEADER + FCS..=MAX_RAW + FCS).contains(&frame.len()) {
        return Err(Error::Length);
    }
    let (raw, tail) = frame.split_at(frame.len() - FCS);
    if crc32(raw).to_le_bytes() != tail {
        return Err(Error::Fcs);
    }
    if raw[0] != 0x08 || raw[1] & 0xc3 != direction {
        return Err(Error::Unsupported);
    }
    let sc = u16::from_le_bytes([raw[22], raw[23]]);
    if sc & 15 != 0 || raw[1] & 4 != 0 {
        return Err(Error::Fragment);
    }
    Ok((raw, sc))
}

fn commit<'a>(
    last: &mut Option<u16>,
    raw: &'a [u8],
    sc: u16,
    source: Address,
    destination: Address,
) -> Result<Received<'a>, Error> {
    let sequence = sc >> 4;
    if raw[1] & 8 != 0 && *last == Some(sequence) {
        return Err(Error::Duplicate);
    }
    *last = Some(sequence);
    Ok(Received {
        source,
        destination,
        sequence,
        body: &raw[HEADER..],
    })
}

fn encode(
    next: &mut u16,
    direction: u8,
    addresses: [Address; 3],
    body: &[u8],
    out: &mut [u8],
) -> Result<usize, Error> {
    if body.len() > MAX_RAW - HEADER {
        return Err(Error::Length);
    }
    let n = HEADER + body.len();
    let raw = out.get_mut(..n).ok_or(Error::Capacity)?;
    raw[..4].copy_from_slice(&[0x08, direction, 0, 0]);
    raw[4..10].copy_from_slice(&addresses[0]);
    raw[10..16].copy_from_slice(&addresses[1]);
    raw[16..22].copy_from_slice(&addresses[2]);
    raw[22..24].copy_from_slice(&(*next << 4).to_le_bytes());
    raw[HEADER..].copy_from_slice(body);
    *next = (*next + 1) & 4095;
    Ok(n)
}

/// For links that transport the FCS explicitly. Do not append it twice.
pub fn append_fcs(buf: &mut [u8], raw_len: usize) -> Result<usize, Error> {
    if !(HEADER..=MAX_RAW).contains(&raw_len) {
        return Err(Error::Length);
    }
    let n = raw_len + FCS;
    let (raw, fcs) = buf
        .get_mut(..n)
        .ok_or(Error::Capacity)?
        .split_at_mut(raw_len);
    fcs.copy_from_slice(&crc32(raw).to_le_bytes());
    Ok(n)
}
