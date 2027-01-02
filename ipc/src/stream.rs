//! Fixed 32-word blocks. ADC and complex I/Q have distinct tags on the wire.
//! Each slot has a single writer and single reader. No shared read-modify-write.
use core::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};

pub const COUNT: usize = 32;
const HEADER: usize = 9;
pub const BYTES: usize = (HEADER + COUNT + 1) * 4;
// A separate, bounded backlog for the wireless target during re-association.
#[cfg(all(target_os = "none", feature = "station-buffer"))]
const DEPTH: usize = 32;
#[cfg(not(all(target_os = "none", feature = "station-buffer")))]
const DEPTH: usize = 8;
const MAGIC: u32 = u32::from_le_bytes(*b"SLB2");

#[derive(Debug, Eq, PartialEq, Clone, Copy)]
#[repr(u32)]
pub enum Format {
    Adc12 = 1,
    Iq16 = 2,
}

#[derive(Debug, Eq, PartialEq, Clone, Copy)]
pub struct Block {
    pub format: Format,
    pub first: u64,
    pub start_us: u64,
    pub period_ns: u32,
    pub dropped_blocks: u32,
    pub gaps: u32,
    pub words: [u32; COUNT],
}

/// Reflected IEEE CRC-32 with initial and final all-ones XOR.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut v = u32::MAX;
    for b in bytes {
        v ^= u32::from(*b);
        for _ in 0..8 {
            v = (v >> 1) ^ (0xedb88320 & (v & 1).wrapping_neg());
        }
    }
    !v
}
impl Block {
    fn pack(&self) -> [u32; HEADER + COUNT] {
        let mut raw = [0; HEADER + COUNT];
        raw[..HEADER].copy_from_slice(&[
            MAGIC,
            self.format as u32,
            self.first as u32,
            (self.first >> 32) as u32,
            self.start_us as u32,
            (self.start_us >> 32) as u32,
            self.period_ns,
            self.dropped_blocks,
            self.gaps,
        ]);
        raw[HEADER..].copy_from_slice(&self.words);
        raw
    }
    fn unpack(raw: &[u32; HEADER + COUNT]) -> Option<Self> {
        let wide = |i: usize| u64::from(raw[i]) | (u64::from(raw[i + 1]) << 32);
        let format = match raw[1] {
            1 => Format::Adc12,
            2 => Format::Iq16,
            _ => return None,
        };
        if raw[0] != MAGIC {
            return None;
        }
        let block = Self {
            format,
            first: wide(2),
            start_us: wide(4),
            period_ns: raw[6],
            dropped_blocks: raw[7],
            gaps: raw[8],
            words: raw[HEADER..].try_into().ok()?,
        };
        block.valid().then_some(block)
    }
    fn valid(&self) -> bool {
        self.first > 0
            && self.first.checked_add(COUNT as u64 - 1).is_some()
            && self.period_ns != 0
            && (self.format != Format::Adc12 || self.words.iter().all(|&x| x <= 4095))
    }
    pub fn encode(&self) -> [u8; BYTES] {
        let mut bytes = [0; BYTES];
        for (dst, w) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(self.pack()) {
            dst.copy_from_slice(&w.to_le_bytes())
        }
        let crc = crc32(&bytes[..BYTES - 4]);
        bytes[BYTES - 4..].copy_from_slice(&crc.to_le_bytes());
        bytes
    }
    pub fn decode(bytes: &[u8; BYTES]) -> Option<Self> {
        if crc32(&bytes[..BYTES - 4]).to_le_bytes() != bytes[BYTES - 4..] {
            return None;
        }
        let mut raw = [0; HEADER + COUNT];
        for (dst, b) in raw.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *dst = u32::from_le_bytes(*b)
        }
        Self::unpack(&raw)
    }
}

struct Slot {
    full: AtomicBool,
    words: [AtomicU32; HEADER + COUNT],
}
pub struct Pipe([Slot; DEPTH]);
pub struct Sink<'a> {
    pipe: &'a Pipe,
    next: usize,
}
pub struct Source<'a> {
    pipe: &'a Pipe,
    next: usize,
}
impl Default for Pipe {
    fn default() -> Self {
        Self(
            [const {
                Slot {
                    full: AtomicBool::new(false),
                    words: [const { AtomicU32::new(0) }; HEADER + COUNT],
                }
            }; DEPTH],
        )
    }
}
impl Pipe {
    pub fn split(&mut self) -> (Sink<'_>, Source<'_>) {
        for s in &mut self.0 {
            *s.full.get_mut() = false;
        }
        (
            Sink {
                pipe: self,
                next: 0,
            },
            Source {
                pipe: self,
                next: 0,
            },
        )
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Full,
    Invalid,
}
impl Sink<'_> {
    pub fn push(&mut self, block: &Block) -> Result<(), Error> {
        if !block.valid() {
            return Err(Error::Invalid);
        }
        let s = &self.pipe.0[self.next];
        if s.full.load(Acquire) {
            return Err(Error::Full);
        }
        for (dst, w) in s.words.iter().zip(block.pack()) {
            dst.store(w, Relaxed)
        }
        s.full.store(true, Release);
        self.next = (self.next + 1) % DEPTH;
        Ok(())
    }
}
impl Source<'_> {
    pub fn pop(&mut self) -> Result<Option<Block>, Error> {
        let s = &self.pipe.0[self.next];
        if !s.full.load(Acquire) {
            return Ok(None);
        }
        let raw = s.words.each_ref().map(|v| v.load(Relaxed));
        s.full.store(false, Release);
        self.next = (self.next + 1) % DEPTH;
        Block::unpack(&raw).map(Some).ok_or(Error::Invalid)
    }
}
