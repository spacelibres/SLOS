//! Streaming decimator for a detached, audited circular buffer.
//! Average two 512-sample boxcars offset by 256 positions, then four length-8 averages at the intermediate rate.
//! Preserve every fractional bit up to a single final Q5 rounding.
use crate::ring::{WORDS, untouched};

pub const BLOCK: u32 = 512;
pub const MIDDLE: u32 = 11 * BLOCK;
const HALF: u32 = BLOCK / 2;
pub const SUMMARY: usize = 45;
pub const STEP: u32 = 8 * BLOCK;
pub const FIRST: u32 = 4 * STEP;

#[derive(Default)]
pub struct Filter {
    total: u32,
    sum: [u32; 2],
    left: [u32; 2],
    previous: [u32; 2],
    past: [[[i32; 2]; 8]; 4],
    rolling: [[i32; 2]; 4],
    failed: bool,
}

/// Logical prefix, eleven aligned blocks, suffix and unused guard.
/// At most one of the four pieces wraps at the physical bank boundary.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    first: u32,
    count: u32,
    prefix: u32,
}
type Parts<'a> = [&'a mut [u32]; 2];
pub type PartialSums = [u32; SUMMARY];

impl Layout {
    pub fn new(first: u32, end: u32) -> Option<Self> {
        let count = end.wrapping_sub(first) & (WORDS - 1);
        (first < WORDS && end < WORDS && (9600..=11000).contains(&count)).then_some(Self {
            first,
            count,
            prefix: 7 * BLOCK - first % BLOCK,
        })
    }
    pub fn ranges(self) -> [core::ops::Range<usize>; 8] {
        let mut at = self.first;
        let lengths = [
            self.prefix,
            MIDDLE,
            self.count - self.prefix - MIDDLE,
            WORDS - self.count,
        ];
        let mut remaining = 0;
        core::array::from_fn(|k| {
            if k % 2 == 0 {
                remaining = lengths[k / 2];
            }
            let start = at;
            let take = remaining.min(WORDS - start);
            remaining -= take;
            at = (at + take) % WORDS;
            start as usize..(start + take) as usize
        })
    }
}

/// CPU0 reduces exactly twenty-two half blocks, without the filter state.
pub fn middle(parts: Parts<'_>, mark: u32, reference: u32) -> Option<PartialSums> {
    let mut out = [0; SUMMARY];
    let mut i = 0;
    for part in parts {
        let (groups, tail) = part.as_chunks_mut::<256>();
        if !tail.is_empty() {
            return None;
        }
        for block in groups {
            if i >= 44 {
                return None;
            }
            let mut sum = [0; 2];
            out[44] |= accumulate(block, mark, &mut sum, reference)?;
            out[i] = sum[0];
            out[i + 1] = sum[1];
            i += 2;
        }
    }
    (i == 44).then_some(out)
}

impl Filter {
    pub fn consumed(&self) -> u32 {
        self.total
    }
    /// Sequential execution of the same split as on the board.
    pub fn consume(
        &mut self,
        bank: &mut [u32],
        start: u32,
        end: u32,
        mark: u32,
        emit: impl FnMut(u32, u32),
    ) -> Option<u32> {
        let layout = Layout::new(start, end).filter(|_| bank.len() == WORDS as usize);
        let Some(layout) = layout else {
            self.failed = true;
            return None;
        };
        let [a, b, c, d, e, f, g, h] = bank.get_disjoint_mut(layout.ranges()).ok()?;
        let reference = a[0];
        self.join(
            layout,
            [[a, b], [e, f], [g, h]],
            mark,
            || middle([c, d], mark, reference),
            emit,
        )
    }

    /// CPU1 consumes its disjoint ranges, joining the twenty-two partial sums
    /// in time order. A gap poisons the epoch, including earlier callbacks.
    pub fn join(
        &mut self,
        layout: Layout,
        parts: [Parts<'_>; 3],
        mark: u32,
        fetch: impl FnOnce() -> Option<PartialSums>,
        mut emit: impl FnMut(u32, u32),
    ) -> Option<u32> {
        if self.failed {
            return None;
        }
        self.failed = true;
        let [prefix, suffix, unused] = parts;
        let len = |p: &Parts<'_>| p[0].len() + p[1].len();
        if layout.first != self.total % WORDS
            || self.total.checked_add(layout.count).is_none()
            || len(&prefix) != layout.prefix as usize
            || len(&suffix) != (layout.count - layout.prefix - MIDDLE) as usize
            || len(&unused) != (WORDS - layout.count) as usize
            || !unused.iter().all(|s| untouched(s, mark))
        {
            return None;
        }
        let mark = core::hint::black_box(mark);
        let reference = *prefix[0].first()?;
        let mut delta = 0;
        self.part(prefix, mark, reference, &mut delta, &mut emit)?;
        let sums = fetch()?;
        delta |= sums[44];
        for pair in sums[..44].as_chunks::<2>().0 {
            if pair[0] > 1023 * HALF || pair[1] > 1023 * HALF {
                return None;
            }
            self.sum = [pair[0], pair[1]];
            self.total += HALF;
            self.output(&mut emit);
        }
        self.part(suffix, mark, reference, &mut delta, &mut emit)?;
        self.failed = false;
        Some(u32::from(delta & 1023 != 0) | (u32::from((delta >> 10) & 1023 != 0) << 1))
    }

    fn part(
        &mut self,
        parts: Parts<'_>,
        mark: u32,
        reference: u32,
        delta: &mut u32,
        emit: &mut impl FnMut(u32, u32),
    ) -> Option<()> {
        for mut part in parts {
            while !part.is_empty() {
                let n = part.len().min((HALF - self.total % HALF) as usize);
                let (chunk, rest) = part.split_at_mut(n);
                *delta |= accumulate(chunk, mark, &mut self.sum, reference)?;
                self.total += n as u32;
                if self.total.is_multiple_of(HALF) {
                    self.output(emit);
                }
                part = rest;
            }
        }
        Some(())
    }
    fn output(&mut self, emit: &mut impl FnMut(u32, u32)) {
        if !self.total.is_multiple_of(BLOCK) {
            self.left = core::mem::take(&mut self.sum);
            return;
        }
        let pair = self.next();
        if self.total >= FIRST && self.total.is_multiple_of(STEP) {
            emit(self.total, pair);
        }
    }
    fn next(&mut self) -> u32 {
        // [1,2,1] across three adjacent 256-sample sums. The previous
        // right half crosses the 512-word boundary, also across DMA cuts.
        let mut pair: [i32; 2] = core::array::from_fn(|k| {
            (self.previous[k] + 2 * self.left[k] + self.sum[k]) as i32 - 524288
        });
        self.previous = self.sum;
        self.sum = [0; 2];
        let slot = ((self.total / BLOCK) % 8) as usize;
        // Subtract the outgoing value first. The transient holds seven
        // inputs, even at the fourth stage where eight span 31 magnitude bits.
        for (stage, sum) in self.past.iter_mut().zip(&mut self.rolling) {
            for k in 0..2 {
                sum[k] -= stage[slot][k];
                sum[k] += pair[k];
            }
            stage[slot] = pair;
            pair = *sum;
        }
        let [i, q] = pair.map(|v| ((v + 65536) >> 17) as u16);
        u32::from(i) | (u32::from(q) << 16)
    }
}

#[inline(never)]
fn accumulate(words: &mut [u32], mark: u32, sum: &mut [u32; 2], reference: u32) -> Option<u32> {
    let (groups, tail) = words.as_chunks_mut::<2>();
    let mut delta = paired(groups, mark, sum, reference)?;
    if let Some(w) = tail.first_mut() {
        if *w == mark {
            return None;
        }
        delta |= *w ^ reference;
        let biased = *w ^ 0x80200;
        sum[0] += biased & 1023;
        sum[1] += (biased >> 10) & 1023;
        *w = mark;
    }
    Some(delta)
}

#[inline(never)]
fn paired(groups: &mut [[u32; 2]], mark: u32, sum: &mut [u32; 2], reference: u32) -> Option<u32> {
    let mut union = 0;
    let mut common = !0u32;
    let [mut i, mut q] = *sum;
    // Bias signed ten-bit lanes before summing. At most 256 * 1023
    // per lane, so wrapping_add is exact even with overflow checks enabled.
    let mut add = |w: u32| {
        let biased = w ^ 0x80200;
        i = i.wrapping_add(biased & 1023);
        q = q.wrapping_add((biased >> 10) & 1023);
    };
    for group in groups {
        let [a, b] = *group;
        group[0] = mark;
        group[1] = mark;
        if a == mark || b == mark {
            return None;
        }
        union |= a | b;
        common &= a & b;
        add(a);
        add(b);
    }
    // A bit differs iff it is present in the union but absent from the intersection.
    let delta = (union | reference) ^ (common & reference);
    *sum = [i, q];
    Some(delta)
}
