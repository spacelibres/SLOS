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

fn inspect(n: usize, hints: u32) -> Option<[u32; 4]> {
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
    let activity = slos_rt::ring::consume_arc(words, first, end, MARK)?;
    Some([first, end, count, activity])
}

pub(super) fn consume(n: usize) -> Row {
    let id = SEQUENCE[n].load(Relaxed);
    if id == 0 {
        if n == 1 && COST[0].load(Relaxed) == 0 {
            profile()
        }
        return process(n);
    }
    let begin = now();
    if id == 101 {
        delay(LAG)
    }
    let [a, b, count, flags] = inspect(n, HINT[n].load(Relaxed)).unwrap_or_default();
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

pub(super) fn test(s: &Saved, rows: &mut [Row]) -> bool {
    rows[0] = core::array::from_fn(|i| COST[i].load(Relaxed));
    let fast = run(s, &mut rows[1..18], false);
    let late = run(s, &mut rows[18..], true);
    fast && late
}
fn run(s: &Saved, rows: &mut [Row], late: bool) -> bool {
    super::super::super::super::require(Resource::PhyBootstrap);
    let (summary, out) = rows.split_first_mut().unwrap();
    let limit = if late { 2 } else { LIMIT };
    check(out.len() == limit);
    let base = if late { 101 } else { 1 };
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
    let mut steps = 0usize;
    let mut reused = 0;
    let mut denied = false;
    let mut hint = 0;
    let mut end_hint = 0;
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
                let n = steps % 2;
                let next = n ^ 1;
                let mut ready = steps == 0;
                let mut delta = 0;
                for _ in 0..100_000 {
                    let progress = index().wrapping_sub(origin) & MASK;
                    let age = now() - since;
                    if age > 800 || progress > 10800 {
                        break;
                    }
                    if progress >= 10240 {
                        if age >= 580 {
                            delta = progress
                        }
                        break;
                    }
                    if !ready && STATE[next].load(Acquire) == DONE_CPU {
                        finish(&mut out[steps - 1], next, start as u32);
                        ready = true;
                    }
                }
                end_hint = (origin + delta) & MASK;
                out[steps][10] = (now() - start) as u32;
                if delta == 0
                    || read_volatile(CTRL) & RUN == 0
                    || owner.read().bits() != saved | (1 << n)
                {
                    break;
                }
                if !ready {
                    denied = STATE[next].load(Acquire) == READER && !reserve(next);
                    break;
                }
                if steps + 1 == limit {
                    break;
                }
                if steps > 0 {
                    let row = &out[steps - 1];
                    let expected = if steps == 1 { 0 } else { out[steps - 2][3] };
                    if row[0] != base + steps as u32 - 1
                        || row[1] != next as u32
                        || row[2] != expected
                        || row[5] != 3
                        || !reserve(next)
                    {
                        break;
                    }
                    reused += 1;
                }
                if !select(1 << next) {
                    break;
                }
                let switched = now();
                out[steps][9] = (switched - start) as u32;
                delay(3);
                fence(SeqCst);
                publish(n, base + steps as u32, hint, end_hint);
                hint = end_hint;
                origin = end_hint;
                since = switched;
                steps += 1;
            }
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
    out[steps][9] = elapsed;
    publish(steps % 2, base + steps as u32, hint, end_hint);
    if steps > 0 && out[steps - 1][8] == 0 {
        finish(&mut out[steps - 1], (steps - 1) % 2, epoch)
    }
    finish(&mut out[steps], steps % 2, epoch);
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
    let mut total = 0;
    let mut gaps = 0;
    let mut expected = 0;
    for r in &out[..=steps] {
        total += r[4];
        gaps += u32::from(r[2] != expected || r[5] != 3);
        expected = r[3];
    }
    *summary = [
        (steps + 1) as u32,
        reused,
        total,
        elapsed,
        gaps,
        u32::from(denied),
        if late { LAG } else { 0 },
        u32::from(rearmed),
        1,
        1,
        1,
    ];
    steps + 1 == limit && gaps == 0 && denied == late && rearmed && active(s)
}
