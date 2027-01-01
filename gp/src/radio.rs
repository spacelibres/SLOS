//! GP-only Ethernet service. A successful enqueue does not mean an air ACK.
//! Driver-owned buffers must never be retained by RT or across polls.
use slos_ipc::stream::{BYTES, Block, crc32};

pub const HEADER: usize = 14;
pub const MAX_FRAME: usize = 1514;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Down,
    Busy,
    Length,
    Truncated,
    Source,
}

pub trait Ethernet {
    fn address(&self) -> [u8; 6];
    fn mtu(&self) -> usize;
    /// One attempt. Busy retains ownership of the original frame at the caller.
    fn send(&mut self, frame: &[u8]) -> Result<(), Error>;
    /// Consume at most one frame. None means that no RX token was available.
    fn receive(&mut self, out: &mut [u8]) -> Result<Option<usize>, Error>;
}

pub fn validate_tx(frame: &[u8], source: [u8; 6], mtu: usize) -> Result<(), Error> {
    if !(HEADER..=mtu.min(MAX_FRAME)).contains(&frame.len()) {
        return Err(Error::Length);
    }
    if source == [0; 6] || source[0] & 1 != 0 || frame[6..12] != source {
        return Err(Error::Source);
    }
    Ok(())
}
pub fn copy_rx(frame: &[u8], out: &mut [u8], mtu: usize) -> Result<usize, Error> {
    if !(HEADER..=mtu.min(MAX_FRAME)).contains(&frame.len()) {
        return Err(Error::Length);
    }
    let dst = out.get_mut(..frame.len()).ok_or(Error::Truncated)?;
    dst.copy_from_slice(frame);
    Ok(frame.len())
}

/// Wire envelope for an IPC block over a private UDP link. Session IDs
/// separate runs. CRC is for accidental corruption. WPA2 secures the link.
pub const PAYLOAD: usize = 16 + BYTES + 4;
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Packet {
    pub session: u32,
    pub sequence: u32,
    pub reply: bool,
    pub block: Block,
}
impl Packet {
    pub fn encode(&self) -> [u8; PAYLOAD] {
        let mut out = [0; PAYLOAD];
        out[..4].copy_from_slice(b"SLW1");
        out[4..8].copy_from_slice(&self.session.to_le_bytes());
        out[8..12].copy_from_slice(&self.sequence.to_le_bytes());
        out[12] = u8::from(self.reply);
        out[16..16 + BYTES].copy_from_slice(&self.block.encode());
        let crc = crc32(&out[..PAYLOAD - 4]);
        out[PAYLOAD - 4..].copy_from_slice(&crc.to_le_bytes());
        out
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() != PAYLOAD
            || &b[..4] != b"SLW1"
            || b[12] > 1
            || b[13..16] != [0; 3]
            || crc32(&b[..PAYLOAD - 4]).to_le_bytes() != b[PAYLOAD - 4..]
        {
            return None;
        }
        Some(Self {
            session: u32::from_le_bytes(b[4..8].try_into().ok()?),
            sequence: u32::from_le_bytes(b[8..12].try_into().ok()?),
            reply: b[12] != 0,
            block: Block::decode(b[16..16 + BYTES].try_into().ok()?)?,
        })
    }
    pub fn acknowledged(&self, body: &[u8]) -> bool {
        !self.reply
            && Self::decode(body)
                == Some(Self {
                    reply: true,
                    ..*self
                })
    }
}
/// Exactly-once delivery during a stop-and-wait session. Retrying the latest
/// request repeats its ACK without re-delivering a block. Recreate on reconnect.
#[derive(Default)]
pub struct Receiver {
    last: Option<Packet>,
}
impl Receiver {
    pub fn count(&self) -> u32 {
        self.last.map_or(0, |p| p.sequence + 1)
    }
    pub fn accept(&mut self, b: &[u8]) -> Option<(Packet, bool)> {
        let p = Packet::decode(b)?;
        if p.reply || p.sequence == u32::MAX {
            return None;
        }
        let fresh = self.last != Some(p);
        if fresh {
            if p.sequence != self.count() || self.last.is_some_and(|l| l.session != p.session) {
                return None;
            }
            self.last = Some(p);
        }
        Some((Packet { reply: true, ..p }, fresh))
    }
}
