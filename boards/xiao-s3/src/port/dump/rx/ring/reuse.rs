//! Bounded ping-pong trials following the two full statistical controls.
use super::*;

const LIMIT: usize = 16;
const LAG: u32 = 1000;
static SEQUENCE: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static HINT: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static COST: [AtomicU32; 11] = [const { AtomicU32::new(0) }; 11];

// CPU1 only, during the first slow control, after all short snapshots.
// Measure a fixed 4096-word subrange separately from the normal full scan.
fn profile() {
    let src = bank(1).wrapping_add(11264);
    let dst = (&raw mut super::super::super::_dump_start).cast::<u32>();
    let mut stats = Window::default();
    let mut extent = Extent::default();
    // SAFETY: detached bank 1 is READER, dump window is idle. Neither
    // CPU0 nor hardware can access the scratch window in this phase.
    unsafe {
        let a = now();
        for i in 0..LONG {
            write_volatile(dst.add(i), read_volatile(src.add(i)))
        }
        let b = now();
        for i in 0..LONG {
            let w = read_volatile(dst.add(i));
            extent.push(w != MARK);
            stats.push(
                (w != MARK).then(|| (signed10(w), signed10(w >> 10))),
                -512,
                511,
            );
        }
        core::hint::black_box(extent);
        let c = now();
        for i in 0..LONG {
            write_volatile(dst.add(i), 0)
        }
        let d = now();
        let clear = (0..LONG).all(|i| read_volatile(dst.add(i)) == 0);
        let e = now();
        check(clear);
        let row = [
            LONG as u32,
            (b - a) as u32,
            (c - b) as u32,
            (d - c) as u32,
            (e - d) as u32,
            (e - a) as u32,
            stats.written,
            stats.changes[0],
            stats.changes[1],
            stats.rails,
            1,
        ];
        for (slot, v) in COST.iter().zip(row) {
            slot.store(v, Relaxed)
        }
    }
}

// Search for the physical edge close to the controller's polled index.
// Bound both searches even when the bank was left untouched.
fn edge(ptr: *mut u32, hint: u32, start: bool) -> Option<u32> {
    let mut pos = hint.wrapping_sub(96) & MASK;
    let marked = |i: u32| {
        // SAFETY: masked physical index of this CPU's detached bank.
        unsafe { read_volatile(ptr.add((i & MASK) as usize)) == MARK }
    };
    if marked(pos) != start {
        return None;
    }
    for _ in 0..256 {
        pos = (pos + 1) & MASK;
        if marked(pos) != start {
            return Some(pos);
        }
    }
    None
}

#[cfg(feature = "rate-lab")]
mod split {
    use super::*;
    use slos_rt::decimate::{Layout, SUMMARY, middle};
    static JOIN: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
    static SUMS: [[AtomicU32; SUMMARY]; 2] = [const { [const { AtomicU32::new(0) }; SUMMARY] }; 2];

    // SAFETY: caller owns the indicated subrange of this detached bank.
    // Each range comes from a single immutable partition. Empty slices
    // contain no words and cannot be used to access another CPU's range.
    unsafe fn view<'a>(n: usize, r: core::ops::Range<usize>) -> &'a mut [u32] {
        assert!(r.start <= r.end && r.end <= SIZE);
        unsafe { core::slice::from_raw_parts_mut(bank(n).add(r.start), r.len()) }
    }

    pub(super) fn publish(n: usize, id: u32, start: u32, end: u32) {
        let a = edge(bank(n), start, true).unwrap_or(WORDS);
        let b = edge(bank(n), end, false).unwrap_or(WORDS);
        let layout = Layout::new(a, b);
        // SAFETY: before READY only CPU0 can read the detached block.
        let reference = layout.map(|_| unsafe { read_volatile(bank(n).add(a as usize)) });
        HINT[n].store(a | (b << 16), Relaxed);
        SEQUENCE[n].store(id, Relaxed);
        JOIN[n].store(0, Relaxed);
        STATE[n].store(READY, Release);
        if let (Some(layout), Some(reference)) = (layout, reference) {
            let [_, _, c, d, _, _, _, _] = layout.ranges();
            // SAFETY: CPU0 owns ranges 2 and 3 only, up to JOIN.
            let parts = unsafe { [view(n, c), view(n, d)] };
            let sums = middle(parts, MARK, reference).unwrap_or([u32::MAX; SUMMARY]);
            for (slot, value) in SUMS[n].iter().zip(sums) {
                slot.store(value, Relaxed);
            }
        }
        JOIN[n].store(id, Release);
    }

    pub(super) fn inspect(
        n: usize,
        hints: u32,
        id: u32,
        stream: &mut crate::delivery::Stream,
    ) -> Option<[u32; 4]> {
        let first = hints & 65535;
        let end = hints >> 16;
        let layout = Layout::new(first, end)?;
        let [a, b, _, _, e, f, g, h] = layout.ranges();
        // SAFETY: CPU1 has acquired READY. Its six ranges exclude the
        // middle and expire before DONE_CPU. CPU0 waits for both owners.
        let parts = unsafe {
            [
                [view(n, a), view(n, b)],
                [view(n, e), view(n, f)],
                [view(n, g), view(n, h)],
            ]
        };
        let flags = stream.consume(
            n,
            layout,
            parts,
            || {
                wait(&JOIN[n], id);
                Some(SUMS[n].each_ref().map(|s| s.swap(0, Relaxed)))
            },
            MARK,
        )?;
        Some([first, end, end.wrapping_sub(first) & MASK, flags])
    }
}
#[cfg(feature = "rate-lab")]
use split::{inspect, publish};

#[cfg(not(feature = "rate-lab"))]
fn inspect(n: usize, hints: u32, _id: u32) -> Option<[u32; 4]> {
    let ptr = bank(n);
    let first = edge(ptr, hints & MASK, true)?;
    let end = edge(ptr, (hints >> 16) & MASK, false)?;
    let count = end.wrapping_sub(first) & MASK;
    if !(9600..=11000).contains(&count) {
        return None;
    }
    // SAFETY: ordinary aligned SRAM initialized before RUN and detached
    // before READY. CPU1 holds exclusive access until DONE_CPU.
    let words = unsafe { core::slice::from_raw_parts_mut(ptr, SIZE) };
    #[cfg(all(feature = "delivery-lab", not(feature = "rate-lab")))]
    crate::delivery::select(n, _id, words, first as usize);
    let activity = slos_rt::ring::consume_arc(words, first, end, MARK)?;
    Some([first, end, count, activity])
}

pub(super) fn consume(
    n: usize,
    #[cfg(feature = "rate-lab")] stream: &mut crate::delivery::Stream,
) -> Row {
    let id = SEQUENCE[n].load(Relaxed);
    if id == 0 && !cfg!(feature = "delivery-lab") {
        if n == 1 && COST[0].load(Relaxed) == 0 {
            profile()
        }
        return process(n);
    }
    let begin = now();
    // The extended sequence passes the IDs used by the separate delay controls.
    #[cfg(not(feature = "delivery-lab"))]
    match id {
        101 => delay(LAG),
        NEAR_BASE..=10064 => delay(NEAR_US),
        20033 => delay(MISS_US),
        _ => {}
    }
    let [a, b, count, flags] = inspect(
        n,
        HINT[n].load(Relaxed),
        id,
        #[cfg(feature = "rate-lab")]
        stream,
    )
    .unwrap_or_default();
    fence(SeqCst);
    [
        id,
        n as u32,
        a,
        b,
        count,
        flags,
        begin as u32,
        (now() - begin) as u32,
        0,
        0,
        0,
    ]
}
#[cfg(not(feature = "rate-lab"))]
fn publish(n: usize, id: u32, start: u32, end: u32) {
    HINT[n].store(start | (end << 16), Relaxed);
    SEQUENCE[n].store(id, Relaxed);
    STATE[n].store(READY, Release);
}
fn finish(out: &mut Row, n: usize, epoch: u32) {
    wait(&STATE[n], DONE_CPU);
    for (v, cell) in out[..8].iter_mut().zip(&REPORT[n]) {
        *v = cell.load(Relaxed)
    }
    out[6] = out[6].wrapping_sub(epoch);
    STATE[n].store(FREE, Release);
    out[8] = (now() as u32).wrapping_sub(epoch);
}

use slos_rt::ring::audit::{Epoch, Failure};
type Audit = Epoch<{ cfg!(feature = "rate-lab") }>;
const INTERVAL: u32 = Audit::LIMIT / 8;
const LONG_BASE: u32 = 1001;
const NEAR_BASE: u32 = 10001;
const MISS_BASE: u32 = 20001;
const BACK_BASE: u32 = 30001;
const NEAR_US: u32 = 175;
const MISS_US: u32 = 245;

struct Plan {
    base: u32,
    limit: u32,
    expected_busy: u32,
    delay: u32,
}
impl Plan {
    fn new(base: u32, limit: u32, expected_busy: u32, delay: u32) -> Self {
        Self {
            base,
            limit,
            expected_busy,
            delay,
        }
    }
}

pub(super) fn test(
    s: &Saved,
    rows: &mut [Row],
    progress: &mut dyn FnMut(crate::port::Progress),
) -> bool {
    if cfg!(feature = "delivery-lab") {
        let (reports, points) = rows.split_at_mut(3);
        return run(
            s,
            reports,
            Plan::new(LONG_BASE, Audit::LIMIT, 0, 0),
            points,
            progress,
        );
    }
    rows[0] = core::array::from_fn(|i| COST[i].load(Relaxed));
    let (short, extra) = rows.split_at_mut(21);
    let (reports, points) = extra.split_at_mut(12);
    if !run(
        s,
        &mut short[1..18],
        Plan::new(1, LIMIT as u32, 0, 0),
        points,
        progress,
    ) || !run(
        s,
        &mut short[18..],
        Plan::new(101, 2, 1, LAG),
        points,
        progress,
    ) {
        return false;
    }
    for (out, plan) in reports.as_chunks_mut::<3>().0.iter_mut().zip([
        Plan::new(LONG_BASE, 4096, 0, 0),
        Plan::new(NEAR_BASE, 64, 0, NEAR_US),
        Plan::new(MISS_BASE, 64, 33, MISS_US),
        Plan::new(BACK_BASE, 128, 0, 0),
    ]) {
        if !run(s, out, plan, points, progress) {
            return false;
        }
    }
    true
}

// The penultimate segment is collected at stop, outside the switch loop.
fn completed(
    audit: &mut Audit,
    pending: Row,
    base: u32,
    threshold: u32,
    _progress: &mut dyn FnMut(crate::port::Progress),
) {
    audit.record(pending, base, Some(threshold));
    #[cfg(feature = "delivery-lab")]
    if base == LONG_BASE && audit.summary().first.is_none() {
        _progress(crate::port::Progress::Segment {
            seq: audit.summary().segments,
            total: audit.summary().total,
            count: pending[4],
            cut: pending[9],
        });
    }
}

fn run(
    s: &Saved,
    rows: &mut [Row],
    plan: Plan,
    points: &mut [Row],
    progress: &mut dyn FnMut(crate::port::Progress),
) -> bool {
    super::super::super::super::require(Resource::PhyBootstrap);
    let Plan {
        base,
        limit,
        expected_busy,
        delay: lag,
    } = plan;
    let short = base < LONG_BASE;
    let mut audit = Audit::default();
    let mut feeds = 0;
    let mut pending = [0; 11];
    // SAFETY: same register contract as cycle, exclusive startup on CPU0.
    let owner = unsafe { &*esp32s3::SENSITIVE::ptr() }.internal_sram_usage_3();
    let saved = owner.read().bits();
    let (ctrl, lanes) = unsafe { (read_volatile(CTRL), read_volatile(LANES)) };
    if saved & 15 != 0 || ctrl & !DONE != 0 || !active(s) {
        return false;
    }
    for n in 0..2 {
        check(reserve(n));
        let p = bank(n);
        // SAFETY: engine off, exclusive WRITER reservation.
        unsafe {
            for i in 0..SIZE {
                write_volatile(p.add(i), MARK)
            }
            check((0..SIZE).all(|i| read_volatile(p.add(i)) == MARK));
        }
    }
    let select = |mask: u32| {
        // SAFETY: only the two reserved banks or idle.
        owner.modify(|_, w| unsafe { w.internal_sram_mac_dump_usage().bits(mask as u8) });
        owner.read().bits() == saved | mask
    };
    let mut steps = 0u32;
    let mut reused = 0;
    let mut denied = false;
    let mut hint = 0;
    let mut end_hint = 0;
    let mut threshold = 0;
    // SAFETY: CPU0 alone controls the engine, releases a buffer only
    // after selecting the other bank or verifying that RUN was cleared.
    let (epoch, elapsed) = unsafe {
        write_volatile(CTRL, 0);
        write_volatile(LANES, SELECT);
        write_volatile(CTRL, CONTROL);
        fence(SeqCst);
        let armed = read_volatile(LANES) == SELECT && read_volatile(CTRL) == CONTROL && select(1);
        let start = now();
        if armed {
            write_volatile(CTRL, CONTROL | RUN)
        }
        let mut origin = index();
        let mut since = start;
        if armed {
            loop {
                let n = (steps % 2) as usize;
                let next = n ^ 1;
                let mut ready = steps == 0;
                let mut delta = 0;
                for _ in 0..100_000 {
                    let position = index().wrapping_sub(origin) & MASK;
                    let age = now() - since;
                    if age > 800 || position > 10800 {
                        break;
                    }
                    if position >= 10240 {
                        if age >= 580 {
                            delta = position
                        }
                        break;
                    }
                    if !ready && STATE[next].load(Acquire) == DONE_CPU {
                        finish(&mut pending, next, start as u32);
                        if let Err(reason) = audit.validate(&pending, base) {
                            audit.fail(reason, steps);
                            break;
                        }
                        ready = true;
                    }
                }
                end_hint = (origin + delta) & MASK;
                threshold = (now() - start) as u32;
                if delta == 0
                    || read_volatile(CTRL) & RUN == 0
                    || owner.read().bits() != saved | (1 << n)
                {
                    audit.fail(Failure::Poll, steps + 1);
                    break;
                }
                if !ready {
                    denied = STATE[next].load(Acquire) == READER && !reserve(next);
                    audit.fail(
                        if denied {
                            Failure::Busy
                        } else {
                            Failure::Deadline
                        },
                        steps,
                    );
                    break;
                }
                if steps + 1 == limit {
                    break;
                }
                if (steps > 0 && !reserve(next)) || !select(1 << next) {
                    audit.fail(Failure::Ownership, steps + 1);
                    break;
                }
                let switched = now();
                delay(3);
                fence(SeqCst);
                publish(n, base + steps, hint, end_hint);
                if steps > 0 {
                    reused += 1;
                    if short {
                        rows[steps as usize] = pending
                    }
                    completed(&mut audit, pending, base, threshold, progress);
                    if base == LONG_BASE && audit.checkpoint() {
                        if steps.is_multiple_of(INTERVAL) {
                            let slot = (steps / INTERVAL - 1) as usize;
                            points[0][slot] = audit.summary().total;
                            points[1][slot] = pending[9];
                        }
                        progress(crate::port::Progress::Feed);
                        feeds += 1;
                    }
                }
                pending = [0; 11];
                pending[9] = (switched - start) as u32;
                pending[10] = threshold;
                hint = end_hint;
                origin = end_hint;
                since = switched;
                steps += 1;
            }
        } else {
            audit.fail(Failure::Ownership, 1)
        }
        write_volatile(CTRL, 0);
        let elapsed = (now() - start) as u32;
        check(read_volatile(CTRL) & RUN == 0 && select(0));
        delay(3);
        write_volatile(LANES, lanes);
        fence(SeqCst);
        check(
            read_volatile(LANES) == lanes
                && (read_volatile(CTRL) ^ ctrl) & !DONE == 0
                && owner.read().bits() == saved,
        );
        (start as u32, elapsed)
    };
    let last = (steps % 2) as usize;
    publish(last, base + steps, hint, end_hint);
    if steps > 0 {
        if pending[8] == 0 {
            finish(&mut pending, last ^ 1, epoch)
        }
        if short {
            rows[steps as usize] = pending
        }
        completed(&mut audit, pending, base, threshold, progress);
    }
    let mut final_row = [0; 11];
    final_row[9] = elapsed;
    final_row[10] = threshold;
    finish(&mut final_row, last, epoch);
    audit.record(final_row, base, None);
    if short {
        rows[steps as usize + 1] = final_row
    }
    let mut rearmed = true;
    for (n, token) in STATE.iter().enumerate() {
        check(matches!(token.load(Acquire), FREE | WRITER));
        let p = bank(n);
        // SAFETY: no live readers or device owners. Verify rearm and
        // erase the entire bank even on a failed/aborted measurement.
        unsafe {
            for i in 0..SIZE {
                rearmed &= read_volatile(p.add(i)) == MARK;
                write_volatile(p.add(i), 0);
            }
            check((0..SIZE).all(|i| read_volatile(p.add(i)) == 0));
        }
        token.store(FREE, Release);
    }
    let clean = rearmed && active(s);
    if !clean {
        audit.fail(Failure::Cleanup, steps + 1)
    }
    let audit = audit.summary();
    let (cause, at) = audit.first.map_or((0, 0), |(c, i)| (c as u32, i));
    if short {
        rows[0] = [
            steps + 1,
            reused,
            audit.total,
            elapsed,
            audit.gaps,
            u32::from(denied),
            lag,
            u32::from(rearmed),
            1,
            1,
            1,
        ];
    } else {
        rows[0] = [
            steps + 1,
            reused,
            audit.total,
            elapsed,
            audit.wraps,
            audit.end,
            audit.gaps,
            u32::from(denied),
            u32::from(clean),
            audit.segments,
            feeds,
        ];
        rows[1] = [
            audit.min_slack,
            audit.min_at,
            audit.peak,
            audit.peak_at,
            audit.checks,
            cause,
            at,
            at.saturating_sub(1) % 2,
            lag,
            audit.min_interval,
            audit.max_interval,
        ];
        rows[2] = audit.witness;
        if base == LONG_BASE {
            points[0][7] = audit.total;
            points[1][7] = elapsed;
            points[0][8..].copy_from_slice(&[INTERVAL, limit, WORDS]);
            points[1][8..].copy_from_slice(&[INTERVAL, limit, feeds]);
        }
    }
    #[cfg(feature = "delivery-lab")]
    if base == LONG_BASE {
        progress(crate::port::Progress::End {
            total: audit.total,
            elapsed,
            valid: clean && audit.segments == limit && audit.first.is_none(),
        });
    }
    let expected = if expected_busy == 0 {
        steps + 1 == limit && !denied && audit.first.is_none()
    } else {
        steps == expected_busy
            && denied
            && audit.first == Some((Failure::Busy, expected_busy))
            && audit.min_at == steps
            && pending[6] < threshold
            && pending[6] + pending[7] > elapsed
    };
    expected
        && clean
        && audit.gaps == 0
        && audit.segments == steps + 1
        && audit.checks == steps
        && reused + 1 == steps
        && audit.total % WORDS == audit.end
}
