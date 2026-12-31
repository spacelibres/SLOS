//! Streaming decimator for a detached, audited circular buffer.
//! Average sixteen 512-sample boxcars offset by 32 positions, then four length-8 averages at the intermediate rate.
//! Preserve every fractional bit up to a single final Q5 rounding.
use crate::ring::{WORDS, untouched};

pub const BLOCK: u32 = 512;
pub const MIDDLE: u32 = 11 * BLOCK;
const SLICE: u32 = BLOCK / 16;
pub const SUMMARY: usize = 45;
pub const STEP: u32 = 8 * BLOCK;
pub const FIRST: u32 = 4 * STEP;

#[derive(Default)]
pub struct Filter {
    total: u32,
    sum: [u32; 2],
    slices: [[u32; 2]; 16],
    previous: [u32; 2],
    past: [[[i32; 2]; 8]; 4],
    rolling: [[i32; 2]; 3],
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

/// Each 32-word slice contributes to two consecutive endpoints.
/// For slice j the weights are (16-j, j). The largest unsigned total
/// before subtraction is 16*512*1023. The modular ops are exact here.
#[derive(Default)]
struct Weights {
    whole: [u32; 2],
    next: [u32; 2],
}
impl Weights {
    #[inline(always)]
    fn push(&mut self, j: u32, pair: [u32; 2]) {
        for (k, x) in pair.into_iter().enumerate() {
            self.whole[k] = self.whole[k].wrapping_add(x);
            self.next[k] = self.next[k].wrapping_add(x.wrapping_mul(j));
        }
    }
    fn finish(self) -> [[u32; 2]; 2] {
        [
            core::array::from_fn(|i| 16 * self.whole[i] - self.next[i]),
            self.next,
        ]
    }
}

fn contributions(q: [[u32; 2]; 16]) -> [[u32; 2]; 2] {
    let mut sums = Weights::default();
    for (j, &s) in q.iter().enumerate() {
        sums.push(j as u32, s);
    }
    sums.finish()
}

#[inline(never)]
fn full(
    block: &mut [u32; 512],
    mark: u32,
    reference: u32,
    delta: &mut u32,
) -> Option<[[u32; 2]; 2]> {
    let mut sums = Weights::default();
    for (j, w) in block.as_chunks_mut::<32>().0.iter_mut().enumerate() {
        let mut s = [0; 2];
        *delta |= paired(w.as_chunks_mut::<2>().0, mark, &mut s, reference)?;
        sums.push(j as u32, s);
    }
    Some(sums.finish())
}
/// CPU0 reduces eleven blocks to eleven pairs of current and deferred sums.
pub fn middle(parts: Parts<'_>, mark: u32, reference: u32) -> Option<PartialSums> {
    let mut out = [0; SUMMARY];
    let mut i = 0;
    for part in parts {
        let (groups, tail) = part.as_chunks_mut::<512>();
        if !tail.is_empty() {
            return None;
        }
        for block in groups {
            if i >= 44 {
                return None;
            }
            let [now, next] = full(block, mark, reference, &mut out[44])?;
            out[i..i + 4].copy_from_slice(&[now[0], now[1], next[0], next[1]]);
            i += 4;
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

    /// CPU1 consumes its disjoint ranges, joining the eleven pairs of partial sums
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
        for &[i, q, ni, nq] in sums[..44].as_chunks::<4>().0 {
            if i.max(q) > 1023 * 32 * 136 || ni.max(nq) > 1023 * 32 * 120 {
                return None;
            }
            self.total += BLOCK;
            self.output([[i, q], [ni, nq]], &mut emit);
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
                if self.total.is_multiple_of(BLOCK) && part.len() >= 512 {
                    let (block, rest) = part.split_first_chunk_mut::<512>()?;
                    let pair = full(block, mark, reference, delta)?;
                    self.total += BLOCK;
                    self.output(pair, emit);
                    part = rest;
                    continue;
                }
                let n = part.len().min((SLICE - self.total % SLICE) as usize);
                let (chunk, rest) = part.split_at_mut(n);
                *delta |= accumulate(chunk, mark, &mut self.sum, reference)?;
                self.total += n as u32;
                if self.total.is_multiple_of(SLICE) {
                    let pos = ((self.total / SLICE - 1) % 16) as usize;
                    self.slices[pos] = core::mem::take(&mut self.sum);
                    if pos == 15 {
                        self.output(contributions(self.slices), emit);
                    }
                }
                part = rest;
            }
        }
        Some(())
    }
    fn output(&mut self, [now, next]: [[u32; 2]; 2], emit: &mut impl FnMut(u32, u32)) {
        let mut pair: [i32; 2] =
            core::array::from_fn(|k| (self.previous[k] + now[k]) as i32 - 4194304);
        self.previous = next;
        let slot = ((self.total / BLOCK) % 8) as usize;
        // Three rolling stages fit i32. Only final endpoints need i64.
        for (stage, sum) in self.past.iter_mut().zip(&mut self.rolling) {
            for k in 0..2 {
                sum[k] -= stage[slot][k];
                sum[k] += pair[k];
            }
            stage[slot] = pair;
            pair = *sum;
        }
        self.past[3][slot] = pair;
        if self.total >= FIRST && self.total.is_multiple_of(STEP) {
            let [i, q] = [0, 1].map(|k| {
                let v: i64 = self.past[3].iter().map(|s| i64::from(s[k])).sum();
                ((v + 524288) >> 20) as u16
            });
            emit(self.total, u32::from(i) | (u32::from(q) << 16));
        }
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
    let mut delta = 0;
    let [mut i, mut q] = *sum;
    q <<= 10;
    // Bias signed ten-bit lanes before summing. At most 32 * 1023
    // per lane, so wrapping_add is exact even with overflow checks enabled.
    let mask = core::hint::black_box(0xffc00);
    let bias = core::hint::black_box(0x80200);
    let mut add = |w: u32| {
        let biased = w ^ bias;
        i = i.wrapping_add(biased & 1023);
        q = q.wrapping_add(biased & mask);
    };
    for group in groups {
        let [a, b] = *group;
        group[0] = mark;
        group[1] = mark;
        if a == mark || b == mark {
            return None;
        }
        delta |= (a ^ b) | (a ^ reference);
        add(a);
        add(b);
    }
    *sum = [i, q >> 10];
    Some(delta)
}
