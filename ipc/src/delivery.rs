//! Bounded delivery of isolated raw windows or fixed-stride filtered IQ.
//! One 60-byte little-endian record per USB transfer. CRC is not authentication.
use crate::stream::crc32;
pub const PAIRS: usize = 8;
pub const CAPACITY: usize = 8;
pub const BYTES: usize = 60;
pub const FRAMES: u32 = 1536;
pub const RATE_SEGMENTS: u32 = 16384;
pub const RATE_FRAMES: u32 = 4416;
pub const STRIDE: u32 = 4096;
pub const START: u32 = 2684 * STRIDE;
pub const WIDTH: u32 = PAIRS as u32 * STRIDE;
const RATE_DATA: u32 = u32::from_le_bytes(*b"IQR1");
const RATE_END: u32 = u32::from_le_bytes(*b"IQF1");

/// Last input index for the first filtered pair in this frame (one-based).
pub fn endpoint(seq: u32) -> Option<u32> {
    (1..=RATE_FRAMES)
        .contains(&seq)
        .then(|| START + (seq - 1) * WIDTH)
}
pub fn ready(total: u32, count: u32) -> Option<u32> {
    let last = START + WIDTH - STRIDE;
    let seq = total.checked_sub(last)? / WIDTH + 1;
    let end = endpoint(seq)? + WIDTH - STRIDE;
    (end > total.checked_sub(count)?).then_some(seq)
}

const DATA: u32 = u32::from_le_bytes(*b"IQD1");
const END: u32 = u32::from_le_bytes(*b"IQE1");

/// One-based candidate number for every other segment after startup.
pub fn candidate(segment: u32) -> Option<u32> {
    if (1025..4096).contains(&segment) && segment % 2 == 1 {
        Some((segment - 1023) / 2)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub sequence: u32,
    pub segment: u32,
    pub first: u32,
    pub cut_us: u32,
    pub dropped: u32,
    pub words: [u32; PAIRS],
}
impl Frame {
    pub fn rate_valid(&self) -> bool {
        endpoint(self.sequence) == Some(self.first)
            && self.dropped < self.sequence
            && (1025..RATE_SEGMENTS).contains(&self.segment)
            && (self.segment * 580..=self.segment * 812).contains(&self.cut_us)
            && ((self.segment - 1) * 9600 + 1..=self.segment * 11000)
                .contains(&(self.first + WIDTH - STRIDE))
            && self.words.iter().all(|&w| {
                [w as i16, (w >> 16) as i16]
                    .into_iter()
                    .all(|v| (-16384..=16352).contains(&v))
            })
    }
    pub fn valid(&self) -> bool {
        candidate(self.segment) == Some(self.sequence)
            && self.dropped < self.sequence
            && ((self.segment - 1) * 9600 + 1..=(self.segment - 1) * 11000 + 1)
                .contains(&self.first)
            && (self.segment * 580..=self.segment * 812).contains(&self.cut_us)
            && self.words.iter().all(|&v| v < 1 << 20)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packet {
    Data(Frame),
    End([u32; 13]),
}
impl Packet {
    pub fn encode(&self) -> [u8; BYTES] {
        self.encode_mode(false)
    }
    pub fn encode_mode(&self, rate: bool) -> [u8; BYTES] {
        let mut raw = [0u32; 14];
        match self {
            Self::Data(f) => {
                raw[..6].copy_from_slice(&[
                    if rate { RATE_DATA } else { DATA },
                    f.sequence,
                    f.segment,
                    f.first,
                    f.cut_us,
                    f.dropped,
                ]);
                raw[6..].copy_from_slice(&f.words);
            }
            Self::End(summary) => {
                raw[0] = if rate { RATE_END } else { END };
                raw[1..].copy_from_slice(summary)
            }
        }
        let mut wire = [0; BYTES];
        for (chunk, word) in wire.as_chunks_mut::<4>().0.iter_mut().zip(raw) {
            *chunk = word.to_le_bytes()
        }
        let crc = crc32(&wire[..56]);
        wire[56..].copy_from_slice(&crc.to_le_bytes());
        wire
    }
    pub fn decode(wire: &[u8; BYTES]) -> Option<Self> {
        Self::decode_mode(wire, false)
    }
    pub fn decode_mode(wire: &[u8; BYTES], rate: bool) -> Option<Self> {
        let raw = wire.as_chunks::<4>().0;
        let field = |i: usize| u32::from_le_bytes(raw[i]);
        if field(14) != crc32(&wire[..56]) {
            return None;
        }
        match field(0) {
            m if m == if rate { RATE_DATA } else { DATA } => {
                let f = Frame {
                    sequence: field(1),
                    segment: field(2),
                    first: field(3),
                    cut_us: field(4),
                    dropped: field(5),
                    words: core::array::from_fn(|i| field(i + 6)),
                };
                (if rate { f.rate_valid() } else { f.valid() }).then_some(Self::Data(f))
            }
            m if m == if rate { RATE_END } else { END } => {
                Some(Self::End(core::array::from_fn(|i| field(i + 1))))
            }
            _ => None,
        }
    }
}

/// CPU0 owns the FIFO. Drop newest on full, never evict an older window.
#[derive(Default)]
pub struct Fifo<const RATE: bool> {
    slots: [Frame; CAPACITY],
    head: usize,
    len: usize,
    high: usize,
    selected: u32,
    dropped: u32,
    first_drop: u32,
    last_drop: u32,
    recovered: u32,
}
pub type Queue = Fifo<false>;
impl<const RATE: bool> Fifo<RATE> {
    pub fn offer(&mut self, mut f: Frame) -> Option<bool> {
        if f.sequence != self.selected + 1 || !(if RATE { f.rate_valid() } else { f.valid() }) {
            return None;
        }
        self.selected += 1;
        if self.len == CAPACITY {
            self.dropped += 1;
            if self.first_drop == 0 {
                self.first_drop = f.sequence
            }
            self.last_drop = f.sequence;
            self.recovered = 0;
            return Some(false);
        }
        if self.last_drop > 0 && self.recovered == 0 {
            self.recovered = f.sequence
        }
        f.dropped = self.dropped;
        self.slots[(self.head + self.len) % CAPACITY] = f;
        self.len += 1;
        self.high = self.high.max(self.len);
        Some(true)
    }
    pub fn pop(&mut self) -> Option<Frame> {
        if self.len == 0 {
            return None;
        }
        let f = core::mem::take(&mut self.slots[self.head]);
        self.head = (self.head + 1) % CAPACITY;
        self.len -= 1;
        Some(f)
    }
    pub fn counters(&self) -> [u32; 7] {
        [
            self.selected,
            self.dropped,
            self.len as u32,
            self.high as u32,
            self.first_drop,
            self.last_drop,
            self.recovered,
        ]
    }
}
