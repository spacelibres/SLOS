//! Digital occupancy of a bounded circular IQ bank. Payload values never
//! leave the caller. An index match alone cannot establish RF continuity.
pub const WORDS: u32 = 16384;

#[derive(Default)]
pub struct Extent {
    seen: u32,
    written: u32,
    first: bool,
    prev: bool,
    changes: u32,
    start: u32,
    end: u32,
}
impl Extent {
    /// Feed indices 0..WORDS once in physical order after ownership returns.
    pub fn push(&mut self, present: bool) {
        if self.seen == 0 {
            self.first = present
        } else if present != self.prev {
            self.changes += 1;
            if present {
                self.start = self.seen
            } else {
                self.end = self.seen
            }
        }
        self.prev = present;
        self.written = self.written.saturating_add(u32::from(present));
        self.seen = self.seen.saturating_add(1);
    }
    /// Return first, exclusive end and length only for a single, non-full run.
    pub fn finish(self) -> Option<[u32; 3]> {
        (self.seen == WORDS && self.changes + u32::from(self.prev != self.first) == 2).then_some([
            self.start,
            self.end,
            self.written,
        ])
    }
}

/// Reject ambiguous laps, missing/duplicate indices and late transfers.
pub fn join(a: [u32; 3], b: [u32; 3]) -> Option<u32> {
    for [start, end, count] in [a, b] {
        if start >= WORDS
            || end >= WORDS
            || !(9600..=11000).contains(&count)
            || (start + count) % WORDS != end
        {
            return None;
        }
    }
    (a[1] == b[0]).then_some(a[2] + b[2])
}
