//! RAM-only synthetic dual-core timing harness. No modem or ADC access.
#![no_std]
#![no_main]
#![deny(unsafe_code)]
use core::{
    fmt::Write,
    sync::atomic::{
        AtomicU32,
        Ordering::{Acquire, Relaxed, Release},
    },
};
use esp_hal::{
    clock::CpuClock,
    system::{CpuControl, Stack},
    time::{Duration, Instant},
    timer::timg::{MwdtStage, TimerGroup},
    usb::usb_serial_jtag::{Config, UsbSerialJtag},
};
use slos_rt::decimate::{Filter, Layout, SUMMARY, middle};
use slos_vectors::{CASES, MARK, OUTPUTS, SEGMENTS, segment, word};
use static_cell::{ConstStaticCell, StaticCell};
esp_bootloader_esp_idf::esp_app_desc!();

static READY: AtomicU32 = AtomicU32::new(0);
static GO: AtomicU32 = AtomicU32::new(0);
static JOIN: AtomicU32 = AtomicU32::new(0);
static DONE: AtomicU32 = AtomicU32::new(0);
static SUMS: [AtomicU32; SUMMARY] = [const { AtomicU32::new(0) }; SUMMARY];
static OUTPUT: [AtomicU32; OUTPUTS] = [const { AtomicU32::new(0) }; OUTPUTS];
const MID: usize = 5632;
const PREFIX: usize = 3584;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
fn now() -> u64 {
    Instant::now().duration_since_epoch().as_micros()
}
fn wait(slot: &AtomicU32, seq: u32) {
    while slot.load(Acquire) != seq {
        core::hint::spin_loop();
    }
}
fn fill(buf: &mut [u32], tick: u32, start: usize) {
    for (i, w) in buf.iter_mut().enumerate() {
        *w = word(tick, start + i);
    }
}
fn worker() {
    static HEAD: ConstStaticCell<[u32; PREFIX]> = ConstStaticCell::new([0; PREFIX]);
    static TAIL: ConstStaticCell<[u32; 11000 - 3073 - MID]> =
        ConstStaticCell::new([0; 11000 - 3073 - MID]);
    static GUARD: ConstStaticCell<[u32; 16384 - 9600]> = ConstStaticCell::new([MARK; 16384 - 9600]);
    let head = HEAD.take();
    let tail = TAIL.take();
    let guard = GUARD.take();
    let mut seq = 0;
    for tick in 1..=CASES {
        let mut filter = Filter::default();
        let mut n = 0;
        for k in 0..SEGMENTS {
            seq += 1;
            let (start, len) = segment(tick, k);
            let prefix = PREFIX - start % 512;
            let layout =
                Layout::new((start % 16384) as u32, ((start + len) % 16384) as u32).unwrap();
            let head = &mut head[..prefix];
            let tail = &mut tail[..len - prefix - MID];
            let guard = &mut guard[..16384 - len];
            fill(head, tick, start);
            fill(tail, tick, start + prefix + MID);
            READY.store(seq, Release);
            wait(&GO, seq);
            // Synthetic segments use the chronological pieces directly.
            let parts = [
                [&mut head[..], &mut [][..]],
                [&mut tail[..], &mut [][..]],
                [&mut guard[..], &mut [][..]],
            ];
            filter
                .join(
                    layout,
                    parts,
                    MARK,
                    || {
                        wait(&JOIN, seq);
                        Some(SUMS.each_ref().map(|x| x.swap(0, Relaxed)))
                    },
                    |at, w| {
                        assert_eq!(at, (n as u32 + 4) * 4096);
                        OUTPUT[n].store(w, Relaxed);
                        n += 1;
                    },
                )
                .unwrap();
            if k + 1 == SEGMENTS {
                assert_eq!(n, OUTPUTS);
            }
            DONE.store(seq, Release);
            if tick == CASES && k + 1 == SEGMENTS {
                wait(&GO, seq + 1);
            }
        }
    }
    loop {
        DONE.fetch_add(1, Release);
        let t = now();
        while now() - t < 10000 {
            core::hint::spin_loop();
        }
    }
}
#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let mut usb = UsbSerialJtag::new(p.USB_DEVICE, p.GPIO20, p.GPIO19, Config::default()).unwrap();
    static STACK: StaticCell<Stack<16384>> = StaticCell::new();
    static DATA: ConstStaticCell<[u32; MID]> = ConstStaticCell::new([0; MID]);
    let buf = DATA.take();
    let mut manager = CpuControl::new(p.CPU_CTRL);
    let mut wdt = TimerGroup::new(p.TIMG0).wdt;
    wdt.enable();
    wdt.set_timeout(MwdtStage::Stage0, Duration::from_millis(1000));
    wdt.feed();
    let _guard = manager
        .start_app_core(STACK.init_with(Stack::new), worker)
        .unwrap();
    let startup = now();
    while now() - startup < 600_000 {
        core::hint::spin_loop();
    }
    writeln!(usb, "SLOS {} synthetic rf=0", env!("CARGO_PKG_VERSION")).unwrap();
    usb.flush().unwrap();
    let mut seq = 0;
    for tick in 1..=CASES {
        let mut peak = 0;
        let mut late = 0;
        for k in 0..SEGMENTS {
            seq += 1;
            let (start, _) = segment(tick, k);
            fill(buf, tick, start + PREFIX - start % 512);
            let reference = word(tick, start);
            wait(&READY, seq);
            let start = now();
            GO.store(seq, Release);
            let result = middle([&mut buf[..], &mut []], MARK, reference).unwrap();
            for (cell, v) in SUMS.iter().zip(result) {
                cell.store(v, Relaxed);
            }
            JOIN.store(seq, Release);
            wait(&DONE, seq);
            let elapsed = now() - start;
            peak = peak.max(elapsed);
            late += u32::from(elapsed >= 640);
        }
        wdt.feed();
        write!(usb, "VECTOR {tick}").unwrap();
        for cell in &OUTPUT {
            write!(usb, " {:08x}", cell.load(Relaxed)).unwrap();
        }
        writeln!(usb).unwrap();
        writeln!(usb, "COST tick={tick} peak_us={peak} late={late}").unwrap();
        usb.flush().unwrap();
    }
    writeln!(usb, "END segments={seq}").unwrap();
    usb.flush().unwrap();
    // Keep the watchdog active, with a separate liveness check after the trial.
    GO.store(seq + 1, Release);
    loop {
        let alive = DONE.load(Acquire);
        if alive != seq {
            seq = alive;
            wdt.feed();
        }
        core::hint::spin_loop();
    }
}
