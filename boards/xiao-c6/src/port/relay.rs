//! Fixed four-slot SPSC transport in LP RAM during the exclusive capture.
//! HP publishes one validated arc at a time and never waits for space.
use super::{Acquire, AtomicU32, READY, Relaxed, Release};
use crate::now;
const BASE: usize = 0x5000_3100;
#[repr(C)]
struct Slot {
    first: AtomicU32,
    length: AtomicU32,
    before: AtomicU32,
    after: AtomicU32,
    archive: AtomicU32,
    words: [AtomicU32; 28],
}
#[repr(C)]
struct Shared {
    head: AtomicU32,
    tail: AtomicU32,
    hold: AtomicU32,
    held: AtomicU32,
    stop: AtomicU32,
    done: AtomicU32,
    last: AtomicU32,
    digest: AtomicU32,
    gaps: AtomicU32,
    missing: AtomicU32,
    gap_first: AtomicU32,
    resume: AtomicU32,
    fault: AtomicU32,
    slots: [Slot; 4],
    recovery: [Slot; 4],
}
const _: () = assert!(size_of::<Shared>() == 1108);
const _: () = assert!(
    BASE >= super::BASE + size_of::<super::Mail>() && BASE + size_of::<Shared>() <= 0x5000_4000
);
#[inline(always)]
fn shared() -> &'static Shared {
    // SAFETY: reserved after the D0 mailbox, zeroed by LpCore before LP startup.
    unsafe { &*core::ptr::without_provenance::<Shared>(BASE) }
}
/// Inlined into .lp.worker. No HP stack, HP memory or runtime calls.
#[inline(always)]
pub(super) fn consume() {
    let q = shared();
    let mut tail = 0u32;
    let mut last = 0u32;
    let mut digest = READY;
    let mut gaps = 0u32;
    let mut missing = 0u32;
    while q.stop.load(Acquire) == 0 {
        let head = q.head.load(Acquire);
        if q.hold.load(Acquire) != 0 {
            q.held.store(1, Release);
            continue;
        }
        if tail == head {
            continue;
        }
        let slot = &q.slots[(tail & 3) as usize];
        let n = slot.length.load(Relaxed);
        let first = slot.first.load(Relaxed);
        if !(13..=14).contains(&n) || first <= last || first > 100000 || head.wrapping_sub(tail) > 4
        {
            q.fault.store(1, Release);
            break;
        }
        if first != last.wrapping_add(1) {
            gaps = gaps.wrapping_add(1);
            missing = missing.wrapping_add(first.wrapping_sub(last).wrapping_sub(1));
            q.gap_first.store(last.wrapping_add(1), Relaxed);
            q.resume.store(first, Relaxed);
        }
        last = first.wrapping_sub(1);
        let before = digest;
        let mut i = 0u32;
        while i < n {
            // SAFETY: length checked above, offsets 0..=27.
            let (x, y) = unsafe {
                (
                    slot.words
                        .get_unchecked((i.wrapping_mul(2)) as usize)
                        .load(Relaxed),
                    slot.words
                        .get_unchecked((i.wrapping_mul(2).wrapping_add(1)) as usize)
                        .load(Relaxed),
                )
            };
            const LIMIT: u32 = slos_rt::prefilter::LIMIT as u32;
            if x.wrapping_add(LIMIT) > 2 * LIMIT || y.wrapping_add(LIMIT) > 2 * LIMIT {
                q.fault.store(2, Release)
            }

            last = last.wrapping_add(1);
            digest = digest.rotate_left(7).wrapping_add(last) ^ x;
            digest = digest.rotate_left(11).wrapping_add(y);
            i = i.wrapping_add(1);
        }
        if before != slot.before.load(Relaxed) || digest != slot.after.load(Relaxed) {
            q.fault.store(3, Release);
        }
        let save = slot.archive.load(Relaxed);
        if save < 4 {
            // SAFETY: checked archive index, LP is the sole archive writer.
            let dst = unsafe { q.recovery.get_unchecked(save as usize) };
            dst.first.store(first, Relaxed);
            dst.length.store(n, Relaxed);
            dst.before.store(before, Relaxed);
            dst.after.store(digest, Relaxed);
            let mut j = 0usize;
            while j < n.wrapping_mul(2) as usize {
                // SAFETY: checked 13 or 14 pairs above, both arrays have 28 words.
                unsafe {
                    dst.words
                        .get_unchecked(j)
                        .store(slot.words.get_unchecked(j).load(Relaxed), Relaxed);
                }
                j = j.wrapping_add(1);
            }
        }
        q.last.store(last, Relaxed);
        q.digest.store(digest, Relaxed);
        q.gaps.store(gaps, Relaxed);
        q.missing.store(missing, Relaxed);
        tail = tail.wrapping_add(1);
        q.tail.store(tail, Release);
    }
    q.done.store(1, Release);
}
fn drained() {
    let q = shared();
    let t = now();
    while q.tail.load(Acquire) != q.head.load(Relaxed) {
        assert!(now() - t < 3000 && q.fault.load(Acquire) == 0, "LP drain");
    }
}
pub(super) fn close() {
    drained();
    let q = shared();
    q.stop.store(1, Release);
    let t = now();
    while q.done.load(Acquire) != 1 {
        assert!(now() - t < 3000, "LP stop");
    }
    assert_eq!(q.fault.load(Acquire), 0);
    for s in q.slots.iter().chain(&q.recovery) {
        for w in &s.words {
            w.store(0, Relaxed);
            assert_eq!(w.load(Relaxed), 0);
        }
    }
}
pub(crate) struct Sender {
    base: u32,
    initial: u32,
    head: u32,
    start_gaps: u32,
    start_missing: u32,
    digest: u32,
    pressure: bool,
    peak: u32,
    time: u32,
    first: u32,
    lost: u32,
    resume: u32,
}
impl Sender {
    pub(crate) fn open(pressure: bool) -> Self {
        drained();
        let q = shared();
        assert_eq!(q.fault.load(Acquire), 0);
        q.held.store(0, Relaxed);
        let head = q.head.load(Relaxed);
        Self {
            base: q.last.load(Relaxed),
            initial: head,
            head,
            start_gaps: q.gaps.load(Relaxed),
            start_missing: q.missing.load(Relaxed),
            digest: if head == 0 {
                READY
            } else {
                q.digest.load(Relaxed)
            },
            pressure,
            peak: 0,
            time: 0,
            first: 0,
            lost: 0,
            resume: 0,
        }
    }
    pub(crate) fn offer(&mut self, visit: u32, offset: u32, values: &[[i32; 2]]) {
        let start = now();
        let q = shared();
        if self.pressure && visit == 257 {
            q.hold.store(1, Release)
        }
        let used = self.head - q.tail.load(Acquire);
        if used == 4 {
            if self.first == 0 {
                self.first = offset + 1
            }
            self.lost += values.len() as u32;
        } else {
            if self.first != 0 && self.resume == 0 {
                self.resume = offset + 1
            }
            let s = &q.slots[(self.head & 3) as usize];
            let next = self.base + offset + 1;
            s.before.store(self.digest, Relaxed);
            let save = if self.pressure {
                match visit {
                    259 => 0,
                    260 => 1,
                    269 => 2,
                    270 => 3,
                    _ => 4,
                }
            } else {
                4
            };
            s.archive.store(save, Relaxed);
            s.first.store(next, Relaxed);
            s.length.store(values.len() as u32, Relaxed);
            for (i, &[x, y]) in values.iter().enumerate() {
                s.words[2 * i].store(x as u32, Relaxed);
                s.words[2 * i + 1].store(y as u32, Relaxed);
                self.digest = slos_rt::relay::step(self.digest, next + i as u32, [x, y]);
            }
            s.after.store(self.digest, Relaxed);
            self.head += 1;
            q.head.store(self.head, Release);
            self.peak = self.peak.max(used + 1);
        }
        if self.pressure && visit == 268 {
            q.hold.store(0, Release)
        }
        self.time = self.time.max((now() - start) as u32)
    }
    pub(crate) fn finish(self, mode: u32, total: u32, out: &mut [u32; 17]) {
        let q = shared();
        q.hold.store(0, Release);
        drained();
        let gaps = q.gaps.load(Relaxed) - self.start_gaps;
        let bad = q.fault.load(Acquire) != 0
            || q.last.load(Relaxed) != self.base + total
            || q.held.load(Acquire) != u32::from(self.pressure)
            || (gaps != 0
                && (q.gap_first.load(Relaxed) != self.base + self.first
                    || q.resume.load(Relaxed) != self.base + self.resume));
        *out = [
            mode,
            u32::from(self.pressure),
            total,
            total.saturating_sub(self.lost),
            self.lost,
            self.head - self.initial,
            q.tail.load(Acquire) - self.initial,
            self.peak,
            self.first,
            self.resume,
            self.digest,
            q.digest.load(Relaxed),
            gaps,
            q.missing.load(Relaxed) - self.start_missing,
            self.time,
            self.base,
            u32::from(bad),
        ];
    }
}

/// Four acknowledged batches in stream order. No producer during this copy.
/// Each private batch spans two lines, padded only outside the declared length.
pub(super) fn window(index: usize, rows: &mut [[u32; 17]], public: Option<&mut [u32; 17]>) {
    drained();
    let q = shared();
    let tail = q.tail.load(Acquire);
    assert!(tail >= 4 && q.fault.load(Acquire) == 0);
    let mut summary = [0u32; 17];
    summary[0] = index as u32;
    for i in 0..4 {
        let s = if public.is_some() {
            &q.recovery[i]
        } else {
            &q.slots[((tail as usize) + i) & 3]
        };
        let first = s.first.load(Relaxed);
        let n = s.length.load(Relaxed);
        assert!((13..=14).contains(&n));
        let meta = [first, n, s.before.load(Relaxed), s.after.load(Relaxed)];
        summary[1 + 4 * i..5 + 4 * i].copy_from_slice(&meta);
        let part = &mut rows[index * 8 + i * 2..][..2];
        part[0][..2].copy_from_slice(&[index as u32, i as u32]);
        part[0][2..6].copy_from_slice(&meta);
        for (j, src) in s.words[..(n * 2) as usize].iter().enumerate() {
            part[(6 + j) / 17][(6 + j) % 17] = src
                .load(Relaxed)
                .wrapping_add(slos_rt::prefilter::LIMIT as u32);
        }
    }
    if let Some(row) = public {
        *row = summary;
    }
}
