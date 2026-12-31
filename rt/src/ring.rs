//! Digital occupancy of a bounded circular IQ bank. Payload values never
//! leave the caller. An index match alone cannot establish RF continuity.
pub mod audit;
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
            self.changes = self.changes.saturating_add(1);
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

/// Consume a detached bank with a known half-open payload arc. All other
/// words must be untouched. On success return a bit per changing ten-bit
/// component and restore the sentinel. On failure the bank may be partly
/// modified and must be quarantined until fully scrubbed.
pub fn consume_arc(bank: &mut [u32], first: u32, end: u32, mark: u32) -> Option<u32> {
    if bank.len() != WORDS as usize || first >= WORDS || end >= WORDS {
        return None;
    }
    let count = end.wrapping_sub(first) & (WORDS - 1);
    if !(9600..=11000).contains(&count) {
        return None;
    }
    // Keep the nontrivial 32-bit sentinel in a register on Xtensa.
    let mark = core::hint::black_box(mark);
    let reference = bank[first as usize];
    let (left, right) = bank.split_at_mut(first as usize);
    let head = right.len().min(count as usize);
    let (front, unused_right) = right.split_at_mut(head);
    let (back, unused_left) = left.split_at_mut(count as usize - head);
    if !untouched(unused_left, mark) || !untouched(unused_right, mark) {
        return None;
    }
    let changed = reduce(front, reference, mark)? | reduce(back, reference, mark)?;
    Some(u32::from(changed & 1023 != 0) | (u32::from((changed >> 10) & 1023 != 0) << 1))
}

pub(crate) fn untouched(words: &[u32], mark: u32) -> bool {
    let (groups, tail) = words.as_chunks::<8>();
    for &[a, b, c, d, e, f, g, h] in groups {
        if a != mark
            || b != mark
            || c != mark
            || d != mark
            || e != mark
            || f != mark
            || g != mark
            || h != mark
        {
            return false;
        }
    }
    tail.iter().all(|&word| word == mark)
}

#[inline(never)]
fn reduce(words: &mut [u32], reference: u32, mark: u32) -> Option<u32> {
    let mut delta = 0;
    let (groups, tail) = words.as_chunks_mut::<4>();
    for group in groups {
        let [a, b, c, d] = *group;
        if a == mark || b == mark || c == mark || d == mark {
            return None;
        }
        delta |= (a ^ reference) | (b ^ reference) | (c ^ reference) | (d ^ reference);
        // Explicit stores avoid an inner fill loop on size-optimized Xtensa.
        group[0] = mark;
        group[1] = mark;
        group[2] = mark;
        group[3] = mark;
    }
    for word in tail {
        if *word == mark {
            return None;
        }
        delta |= *word ^ reference;
        *word = mark;
    }
    Some(delta)
}
