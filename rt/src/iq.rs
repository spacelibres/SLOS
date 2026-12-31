//! Bounded IQ receive path. No clocks are inferred from serial arrival time.
use slos_ipc::iq::{Error, Format, Frame};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stats {
    pub frames: u32,
    pub pairs: u64,
    pub missing: u64,
    pub flags: u8,
    pub rail_components: u64,
    pub peaks: [u16; 2],
    pub changed: [bool; 2],
}

/// One instance per finite stream. Errors latch until a new session is created.
pub struct Receiver {
    format: Format,
    stats: Stats,
    initial: Option<(i16, i16)>,
    failed: Option<Error>,
}
impl Receiver {
    pub const fn new(format: Format) -> Self {
        Self {
            format,
            stats: Stats {
                frames: 0,
                pairs: 0,
                missing: 0,
                flags: 0,
                rail_components: 0,
                peaks: [0, 0],
                changed: [false, false],
            },
            initial: None,
            failed: None,
        }
    }
    pub fn stats(&self) -> Result<Stats, Error> {
        if let Some(e) = self.failed {
            return Err(e);
        }
        if !self.format.valid() {
            return Err(Error::Format);
        }
        Ok(self.stats)
    }
    /// Flagged loss is measurable and never counted as valid contiguous data.
    pub fn push<'a>(&mut self, raw: &'a [u8]) -> Result<Frame<'a>, Error> {
        if let Some(e) = self.failed {
            return Err(e);
        }
        let result = self.accept(raw);
        if let Err(e) = result {
            self.failed = Some(e)
        }
        result
    }
    fn accept<'a>(&mut self, raw: &'a [u8]) -> Result<Frame<'a>, Error> {
        let frame = Frame::decode(raw)?;
        if frame.format != self.format {
            return Err(Error::Format);
        }
        let mut s = self.stats;
        let expected = s.pairs.checked_add(s.missing).ok_or(Error::Overflow)?;
        if frame.sequence != s.frames || frame.first < expected {
            return Err(Error::Order);
        }
        s.frames = s.frames.checked_add(1).ok_or(Error::Overflow)?;
        s.missing = frame.first - s.pairs;
        // decode checked first + count. The u32 frame limit bounds component counters.
        s.pairs += u64::from(frame.count);
        s.flags |= frame.flags;
        let low = if self.format.bits == 8 {
            -128
        } else {
            i16::MIN
        };
        let high = if self.format.bits == 8 { 127 } else { i16::MAX };
        for (i, q) in frame.pairs() {
            let (a, b) = *self.initial.get_or_insert((i, q));
            s.changed[0] |= a != i;
            s.changed[1] |= b != q;
            s.peaks[0] = s.peaks[0].max(i.unsigned_abs());
            s.peaks[1] = s.peaks[1].max(q.unsigned_abs());
            s.rail_components +=
                u64::from(i == low || i == high) + u64::from(q == low || q == high);
        }
        self.stats = s;
        Ok(frame)
    }
}
impl Stats {
    pub fn contiguous(&self) -> bool {
        self.frames > 0 && self.missing == 0 && self.flags == 0
    }
}
