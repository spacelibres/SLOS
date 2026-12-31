//! Dedicated S3, two physical 64 KiB banks. CPU0 alone controls the
//! capture engine. CPU1 never receives a live hardware bank.
use super::super::{CTRL, DONE, LANES, LONG, MARK, SELECT, SLOW, timed};
use super::{
    CLOCK, FRONT, PBUS_STATUS, RX, SETTINGS, Saved, command, delay, prepare, read, restore,
    tx_idle, values,
};
use crate::{now, stop};
use core::{
    ptr::{read_volatile, write_volatile},
    sync::atomic::{
        AtomicU32,
        Ordering::{Acquire, Relaxed, Release, SeqCst},
        fence,
    },
};
use esp_hal::system::Cpu;
use slos_rt::{
    protection::{Fatal, Resource},
    ring::{Extent, WORDS, join},
    window::{Window, signed10},
};
type Row = [u32; 11];
mod reuse;
type Rows = [Row; slos_gp::RING_KEYS.len()];
const INDEX: usize = 0x6003_3d60;
const CONTROL: u32 = SLOW | 1 << 17 | WORDS;
const RUN: u32 = 1 << 31;
const MASK: u32 = WORDS - 1;
const SIZE: usize = WORDS as usize;
unsafe extern "C" {
    static mut _ring_start: [u32; SIZE * 2];
    static _ring_end: u8;
}
fn bank(n: usize) -> *mut u32 {
    assert!(n < 2);
    (&raw mut _ring_start).cast::<u32>().wrapping_add(n * SIZE)
}

const FREE: u32 = 0;
const WRITER: u32 = 1;
const READY: u32 = 2;
const READER: u32 = 3;
const DONE_CPU: u32 = 4;
static STATE: [AtomicU32; 2] = [const { AtomicU32::new(FREE) }; 2];
static REPORT: [[AtomicU32; 11]; 2] = [const { [const { AtomicU32::new(0) }; 11] }; 2];
static LIVE: AtomicU32 = AtomicU32::new(0);

fn check(ok: bool) {
    if !ok {
        stop(Fatal::Integrity)
    }
}
fn process(n: usize) -> Row {
    let begin = now();
    let ptr = bank(n);
    // Bank 1 crosses index zero. Start its scan in the unused arc
    // so that the wrap is a real adjacent IQ pair, not a new window.
    let origin = n * (SIZE / 2);
    let mut occupied = Extent::default();
    let mut stats = Window::default();
    // SAFETY: READY acquired after CPU0 removed this bank from hardware.
    // CPU0 cannot reassign it until DONE_CPU is acknowledged.
    unsafe {
        for k in 0..SIZE {
            let i = (origin + k) & (SIZE - 1);
            let w = read_volatile(ptr.add(i));
            occupied.push(w != MARK);
            stats.push(
                (w != MARK).then(|| (signed10(w), signed10(w >> 10))),
                -512,
                511,
            );
            write_volatile(ptr.add(i), 0);
        }
        check((0..SIZE).all(|i| read_volatile(ptr.add(i)) == 0));
    }
    let [start, end, len] = occupied.finish().unwrap_or([0; 3]);
    [
        (start + origin as u32) & MASK,
        (end + origin as u32) & MASK,
        len,
        stats.written,
        stats.changes[0],
        stats.changes[1],
        stats.rails,
        stats.nonzero,
        1,
        begin as u32,
        now().wrapping_sub(begin) as u32,
    ]
}
pub(crate) fn worker() {
    check(Cpu::current() == Cpu::AppCpu);
    #[cfg(feature = "rate-lab")]
    let mut filter = crate::delivery::Stream::default();
    LIVE.store(1, Release);
    while LIVE.load(Acquire) == 1 {
        for (n, token) in STATE.iter().enumerate() {
            if token.load(Acquire) == READY {
                token.store(READER, Release);
                let row = reuse::consume(
                    n,
                    #[cfg(feature = "rate-lab")]
                    &mut filter,
                );
                for (cell, value) in REPORT[n].iter().zip(row) {
                    cell.store(value, Relaxed)
                }
                token.store(DONE_CPU, Release);
            }
        }
    }
    check(STATE.iter().all(|v| v.load(Acquire) == FREE));
    LIVE.store(3, Release);
}
fn wait(a: &AtomicU32, value: u32) {
    let start = now();
    while a.load(Acquire) != value {
        if now().wrapping_sub(start) > 50000 {
            stop(Fatal::Progress)
        }
    }
}
pub(crate) fn resume_jobs() {
    check(Cpu::current() == Cpu::ProCpu);
    wait(&LIVE, 1);
    LIVE.store(2, Release);
    wait(&LIVE, 3);
}
fn reserve(n: usize) -> bool {
    STATE[n]
        .compare_exchange(FREE, WRITER, SeqCst, Acquire)
        .is_ok()
}
fn collect(n: usize, epoch: u32) -> Row {
    wait(&STATE[n], DONE_CPU);
    let mut row = core::array::from_fn(|i| REPORT[n][i].load(Relaxed));
    row[9] = row[9].wrapping_sub(epoch);
    STATE[n].store(FREE, Release);
    row
}

fn index() -> u32 {
    read(INDEX) & MASK
}
fn poll(origin: u32, begin: u64) -> Option<u32> {
    for _ in 0..100_000 {
        let delta = index().wrapping_sub(origin) & MASK;
        let age = now().wrapping_sub(begin);
        if age > 800 || delta > 10800 {
            return None;
        }
        if delta >= 10240 {
            return (age >= 580).then_some(delta);
        }
    }
    None
}
fn active(s: &Saved) -> bool {
    tx_idle() && values() == SETTINGS && read(CLOCK) & !PBUS_STATUS == s.clk | RX | FRONT
}

fn cycle(s: &Saved, out: &mut [Row]) -> bool {
    super::super::super::require(Resource::PhyBootstrap);
    // SAFETY: dedicated bootstrap, fixed split of bank 0 and 1 in dump-stack.x.
    let owner = unsafe { &*esp32s3::SENSITIVE::ptr() }.internal_sram_usage_3();
    let saved = owner.read().bits();
    // SAFETY: constant, word-aligned S3 registers. Only CPU0 touches them.
    let (ctrl, lanes) = unsafe { (read_volatile(CTRL), read_volatile(LANES)) };
    if saved & 15 != 0
        || ctrl & !DONE != 0
        || !active(s)
        || bank(0).addr() != 0x3fcb0000
        || (&raw const _ring_end).addr() != 0x3fcd0000
    {
        return false;
    }
    for n in 0..2 {
        check(reserve(n));
        let ptr = bank(n);
        // SAFETY: no owner bits are set and the consumer cannot acquire WRITER.
        unsafe {
            for i in 0..SIZE {
                write_volatile(ptr.add(i), MARK)
            }
            check((0..SIZE).all(|i| read_volatile(ptr.add(i)) == MARK));
        }
    }
    let select = |mask: u32| {
        // SAFETY: only saved idle, bank 0 or bank 1. No ROM bank.
        owner.modify(|_, w| unsafe { w.internal_sram_mac_dump_usage().bits(mask as u8) });
        owner.read().bits() == saved | mask
    };
    let mut released = false;
    let mut measured = false;
    let mut refused = false;
    let mut a = 0;
    let mut b = 0;
    let mut middle = 0;
    // SAFETY: CPU0 has both reservations. No reads of device-owned memory.
    // All paths stop the engine, revoke ownership, and drain both banks.
    let (epoch, elapsed, w0) = unsafe {
        write_volatile(CTRL, 0);
        write_volatile(LANES, SELECT);
        write_volatile(CTRL, CONTROL);
        fence(SeqCst);
        let armed = read_volatile(LANES) == SELECT && read_volatile(CTRL) == CONTROL && select(1);
        let start = now();
        if armed {
            write_volatile(CTRL, CONTROL | RUN)
        }
        let w0 = index();
        if armed && let Some(delta) = poll(w0, start) {
            a = delta;
            if select(2) {
                let t = now();
                middle = t.wrapping_sub(start) as u32;
                delay(3);
                fence(SeqCst);
                STATE[0].store(READY, Release);
                released = true;
                if let Some(delta) = poll((w0 + a) & MASK, t) {
                    b = delta;
                    // At the next switch deadline the first bank must not be
                    // assigned over the consumer. Stop instead of overwriting.
                    measured = read_volatile(CTRL) & RUN != 0 && owner.read().bits() == saved | 2;
                    let busy = STATE[0].load(Acquire) == READER;
                    let denied = !reserve(0);
                    check(denied);
                    refused = busy && denied;
                }
            }
        }
        write_volatile(CTRL, 0);
        let elapsed = now().wrapping_sub(start) as u32;
        check(read_volatile(CTRL) & RUN == 0);
        check(select(0));
        delay(3);
        write_volatile(LANES, lanes);
        fence(SeqCst);
        check(
            read_volatile(LANES) == lanes
                && (read_volatile(CTRL) ^ ctrl) & !DONE == 0
                && owner.read().bits() == saved,
        );
        (start as u32, elapsed, w0)
    };
    if !released {
        STATE[0].store(READY, Release)
    }
    STATE[1].store(READY, Release);
    out[0] = collect(0, epoch);
    out[1] = collect(1, epoch);
    let extent = |r: Row| [r[0], r[1], r[2]];
    let total = join(extent(out[0]), extent(out[1])).unwrap_or(0);
    out[2] = [
        w0,
        a,
        b,
        middle,
        elapsed,
        total,
        u32::from(refused),
        u32::from(measured),
        1,
        1,
        1,
    ];
    measured
        && refused
        && total != 0
        && out[0][0] == 0
        && out[0][9] >= middle
        && out[0][9] < elapsed
        && out[..2]
            .iter()
            .all(|r| r[2] == r[3] && r[4] > 0 && r[5] > 0 && r[6] == 0)
        && active(s)
}

fn experiment(
    s: &Saved,
    rows: &mut [Row],
    writes: &mut usize,
    progress: &mut dyn FnMut(crate::port::Progress),
) -> bool {
    if !prepare(s, &mut [0; 11]) || !s.clock(RX | FRONT) {
        return false;
    }
    for (n, value) in SETTINGS.into_iter().enumerate() {
        *writes = n + 1;
        if !command(n, value) {
            return false;
        }
    }
    if !(0..4).all(|n| command(n, 256)) {
        return false;
    }
    delay(3000);
    if cfg!(feature = "delivery-lab") {
        return reuse::test(s, &mut rows[1..], progress);
    }
    let mut last = 0;
    let mut first = 0;
    for n in 0..4 {
        let mut times = [0; 2];
        let d = timed(SLOW, LONG, None, &mut times);
        if !matches!(
            d,
            [
                2,
                463,
                SLOW,
                1,
                254..=266,
                4096,
                1..=4095,
                1..=4095,
                0,
                1,
                _
            ]
        ) || !active(s)
        {
            return false;
        }
        rows[1][n] = d[4];
        if n == 0 {
            first = times[0]
        } else {
            rows[1][3 + n] = times[0].wrapping_sub(last) as u32
        }
        last = times[1];
    }
    rows[1][7..].copy_from_slice(&[last.wrapping_sub(first) as u32, 4, 4096, 1]);
    cycle(s, &mut rows[2..5])
        && cycle(s, &mut rows[5..8])
        && reuse::test(s, &mut rows[8..], progress)
}
pub(in crate::port::dump) fn run(progress: &mut dyn FnMut(crate::port::Progress)) -> Rows {
    let mut rows = [[0; 11]; slos_gp::RING_KEYS.len()];
    wait(&LIVE, 1);
    let Some(s) = Saved::capture() else {
        return rows;
    };
    let mut writes = 0;
    let ok = experiment(&s, &mut rows, &mut writes, progress);
    restore(&s, writes);
    rows[0] = [
        if cfg!(feature = "delivery-lab") { 2 } else { 1 },
        0,
        1,
        if cfg!(feature = "delivery-lab") { 1 } else { 2 },
        WORDS,
        10240,
        16,
        writes as u32,
        u32::from(ok),
        1,
        1,
    ];
    rows
}
