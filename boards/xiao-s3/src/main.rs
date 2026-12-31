//! Trusted board composition root. No external command can feed or configure the watchdog.
#![no_std]
#![no_main]
#![deny(unsafe_code)]
#[cfg(feature = "timer-lab")]
mod alarms;
#[cfg(feature = "delivery-lab")]
mod delivery;
#[cfg(feature = "iq-lab")]
mod iq_lab;
mod jobs;
mod metrics;
#[allow(unsafe_code)]
mod port;
use slos_rt::protection::{Fatal, FaultLatch, Resource};
static FAULT: FaultLatch = FaultLatch::new();
const _: () = assert!(
    cfg!(feature = "phy-lab") as u8
        + cfg!(feature = "iq-lab") as u8
        + cfg!(feature = "capture-lab") as u8
        + cfg!(feature = "timer-lab") as u8
        + cfg!(feature = "dma-lab") as u8
        + cfg!(feature = "sync-lab") as u8
        + cfg!(feature = "isolation-lab") as u8
        + cfg!(feature = "transient-lab") as u8
        + cfg!(feature = "stall-lab") as u8
        + cfg!(feature = "panic-lab") as u8
        + cfg!(feature = "breach-lab") as u8
        <= 1,
    "select one lab mode"
);
#[cfg(all(feature = "ring-lab", feature = "rx-lab"))]
compile_error!("select one lab mode");
const MODE: &str = if cfg!(feature = "rate-lab") {
    "rate"
} else if cfg!(feature = "delivery-lab") {
    "delivery"
} else if cfg!(feature = "ring-lab") {
    "ring"
} else if cfg!(feature = "rx-lab") {
    "rx"
} else if cfg!(feature = "dump-lab") {
    "dump"
} else if cfg!(feature = "phy-lab") {
    "phy"
} else if cfg!(feature = "iq-lab") {
    "iq"
} else if cfg!(feature = "isolation-lab") {
    "isolation"
} else if cfg!(feature = "transient-lab") {
    "transient"
} else if cfg!(feature = "stall-lab") {
    "stall"
} else if cfg!(feature = "breach-lab") {
    "breach"
} else if cfg!(feature = "panic-lab") {
    "panic"
} else if cfg!(feature = "sync-lab") {
    "sync"
} else if cfg!(feature = "dma-lab") {
    "dma"
} else if cfg!(feature = "capture-lab") {
    "capture"
} else if cfg!(feature = "timer-lab") {
    "timer"
} else {
    "normal"
};

use core::{fmt::Write, num::NonZeroU32};
use esp_hal::{
    clock::CpuClock,
    system::{Cpu, CpuControl},
    time::Duration,
    timer::timg::{MwdtStage, TimerGroup},
    usb::usb_serial_jtag::{Config, TxConfig, UsbSerialJtag},
};
use slos_gp::{Reply, Service, watchdog::FeedGate};
use slos_ipc::{
    Channel,
    stream::{Format, Pipe, Source},
};
use static_cell::StaticCell;

esp_bootloader_esp_idf::esp_app_desc!();
static IPC: StaticCell<Channel> = StaticCell::new();
static STREAM: StaticCell<Pipe> = StaticCell::new();
const PERIOD: NonZeroU32 = NonZeroU32::new(1000).unwrap();

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    stop(Fatal::Panic)
}
fn halt() -> ! {
    stop(Fatal::Execution)
}
fn stop(cause: Fatal) -> ! {
    FAULT.raise(cause);
    loop {
        core::hint::spin_loop()
    }
}
fn now() -> u64 {
    slos_rt::hal::Clock::micros(&port::BoardClock)
}

fn send_block(
    usb: &mut slos_gp::console::Response,
    source: &mut Source<'_>,
    stage: &mut port::dma::Stage<impl slos_rt::hal::Dma<{ slos_ipc::stream::BYTES }>>,
    held: &mut Option<slos_rt::pool::Lease<'static, { slos_ipc::stream::BYTES }>>,
) -> core::fmt::Result {
    let b = match source.pop() {
        Err(_) => return writeln!(usb, "ERR INVALID"),
        Ok(None) => return writeln!(usb, "ERR EMPTY"),
        Ok(Some(b)) => b,
    };
    if b.format != Format::Adc12 || b.period_ns != PERIOD.get() * 1000 {
        return writeln!(usb, "ERR INVALID");
    }
    if now().wrapping_sub(b.start_us) > 300_000 {
        return writeln!(usb, "ERR STALE");
    }
    let lease = match stage.prepare(&b.encode()) {
        Ok(lease) => lease,
        Err(e) => {
            FAULT.raise(if e == slos_rt::hal::TransferError::Corrupt {
                Fatal::Integrity
            } else {
                Fatal::Dma
            });
            return writeln!(usb, "ERR OFFLINE");
        }
    };
    let bytes = lease.bytes();
    writeln!(usb, "BLOCK {}", bytes.len())?;
    usb.append(bytes)?;
    *held = Some(lease);
    Ok(())
}

#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let gp = Cpu::current();
    if gp != Cpu::ProCpu {
        halt()
    }
    port::require(Resource::Console);
    let config =
        Config::default().with_tx(TxConfig::default().with_timeout(Duration::from_millis(5)));
    let mut usb = UsbSerialJtag::new(p.USB_DEVICE, p.GPIO20, p.GPIO19, config).unwrap();
    let mut manager = CpuControl::new(p.CPU_CTRL);
    let (tx, rx) = IPC.init_with(Channel::default).split();
    let (sink, mut source) = STREAM.init_with(Pipe::default).split();
    port::require(Resource::Watchdog);
    let mut wdt = TimerGroup::new(p.TIMG0).wdt;
    wdt.enable();
    wdt.set_timeout(MwdtStage::Stage0, Duration::from_millis(1000));
    wdt.feed();
    #[cfg(feature = "ring-lab")]
    let _guard = port::context::start(&mut manager, move || {
        port::dump::worker();
        jobs::run(p.ADC1, p.GPIO1, p.SYSTIMER, tx, sink)
    });
    #[cfg(feature = "delivery-lab")]
    let mut delivery = delivery::Session::default();
    #[cfg(feature = "phy-lab")]
    let phy = port::phy::run(
        #[cfg(feature = "ring-lab")]
        &mut |event| match event {
            port::Progress::Feed => {
                port::require(Resource::Watchdog);
                if FAULT.code() == 0 {
                    wdt.feed()
                }
            }
            #[cfg(feature = "delivery-lab")]
            other => {
                port::require(Resource::Console);
                if FAULT.code() == 0 {
                    delivery.event(&mut usb, other)
                }
            }
        },
    );
    let mut devices = slos_rt::device::Registry::<_, 1>::new();
    let id = devices
        .register(port::dma::new(p.DMA_CH0, p.SPI2))
        .map_err(|e| e.0)
        .unwrap();
    devices.start(id).unwrap();
    devices.stop(id).unwrap();
    let engine = devices.remove(id).unwrap();
    let active = devices.register(engine).map_err(|e| e.0).unwrap();
    assert!(devices.active(id).is_err());
    devices.start(active).unwrap();
    let stage = devices.active(active).unwrap();
    #[cfg(feature = "ring-lab")]
    port::dump::resume_jobs();
    #[cfg(not(feature = "ring-lab"))]
    let _guard = port::context::start(&mut manager, move || {
        jobs::run(
            p.ADC1,
            p.GPIO1,
            p.SYSTIMER,
            tx,
            sink,
            #[cfg(feature = "capture-lab")]
            p.DMA_CH1,
        )
    });
    jobs::seal_vectors();
    let mut service = Service::new(rx, Cpu::AppCpu as u8, 50_000, now(), 100_000);
    let mut gate = FeedGate::new(now());
    let mut buf = [0u8; 64];
    let mut feeds = 0u32;
    let (mut pos, mut n) = (0usize, 0usize);
    let mut load = metrics::Load::new();
    let mut previous = now();
    #[cfg(feature = "iq-lab")]
    let mut upload = iq_lab::Upload::new();
    let mut reply = slos_gp::console::Response::default();
    let mut lease = None;
    let mut empty = false;
    loop {
        let t = now();
        load.record(t, if empty { t - previous } else { 0 });
        previous = t;
        empty = false;
        service.supervise(t);
        if !port::pms::healthy() {
            FAULT.raise(Fatal::Protection)
        }
        if gate.allow(t, service.live() && FAULT.code() == 0, jobs::progress()) {
            wdt.feed();
            feeds = feeds.wrapping_add(1);
        }
        if gate.tripped() && FAULT.code() == 0 {
            FAULT.raise(Fatal::Progress)
        }
        // Supervision stays live while the host is not reading. Never
        // accept another command or free the DMA lease before USB drain.
        if let Some(rest) = reply.pending() {
            if rest.is_empty() {
                if usb.try_flush() {
                    reply.finish().unwrap();
                    drop(lease.take());
                }
            } else if usb.write_ready() {
                let n = usb.write(rest).unwrap();
                reply.advance(n).unwrap();
            }
            continue;
        }
        #[cfg(feature = "iq-lab")]
        upload.poll(
            &mut reply,
            service.live() && !gate.tripped() && FAULT.code() == 0,
        );
        #[cfg(feature = "iq-lab")]
        if reply.pending().is_some() {
            continue;
        }
        if pos == n {
            pos = 0;
            n = usb.read_buffered(&mut buf).unwrap_or(0);
            if n == 0 {
                empty = true;
                continue;
            }
        }
        let b = buf[pos];
        pos += 1;
        #[cfg(feature = "iq-lab")]
        if upload.consume(b) {
            continue;
        }
        let Some(mut r) = service.dispatch(b, now) else {
            continue;
        };
        if (gate.tripped() || FAULT.code() != 0)
            && !matches!(r, Reply::Hello | Reply::Denied | Reply::Fault)
        {
            r = Reply::Offline;
        }
        match r {
            #[cfg(feature = "iq-lab")]
            Reply::IqTest => upload.start(&mut reply),
            #[cfg(feature = "phy-lab")]
            Reply::Phy => {
                let [
                    code,
                    rollback,
                    initial,
                    clocks,
                    active,
                    restored,
                    low,
                    mid,
                    high,
                    hz,
                ] = phy.phy;
                writeln!(
                    reply,
                    "PHY {code} {rollback} {initial} {clocks} {active} {restored} {low} {mid} {high} {hz}"
                )
            }
            #[cfg(feature = "dump-lab")]
            Reply::Dump(index) => {
                let keys = ["DUMP", "DUMPBUS", "DUMPMEM", "DUMPMID", "DUMPFAST"];
                #[cfg(feature = "rx-lab")]
                let key = if index < 5 {
                    keys[index]
                } else {
                    slos_gp::RX_KEYS[index - 5]
                };
                #[cfg(all(feature = "ring-lab", not(feature = "rx-lab")))]
                let key = if index < 5 {
                    keys[index]
                } else {
                    slos_gp::RING_KEYS[index - 5]
                };
                #[cfg(not(any(feature = "rx-lab", feature = "ring-lab")))]
                let key = keys[index];
                let [
                    state,
                    flags,
                    ctrl,
                    done,
                    elapsed,
                    written,
                    ci,
                    cq,
                    rails,
                    guard,
                    nonzero,
                ] = phy.dump[index];
                writeln!(
                    reply,
                    "{key} {state} {flags} {ctrl} {done} {elapsed} {written} {ci} {cq} {rails} {guard} {nonzero}"
                )
            }
            Reply::Fault => writeln!(reply, "FAULT {}", FAULT.code()),
            Reply::Bench => {
                let [calls, peak, samples, latency, over] = metrics::stats();
                writeln!(
                    reply,
                    "BENCH {} {calls} {peak} {samples} {latency} {over}",
                    port::pms::probes()
                )
            }
            #[cfg(feature = "capture-lab")]
            Reply::Capture => match port::capture::stats() {
                Some([n, a, b, dt, peak, min, max]) => {
                    writeln!(reply, "CAPTURE {n} {a} {b} {dt} {peak} {min} {max}")
                }
                None => writeln!(reply, "ERR BUSY"),
            },
            #[cfg(not(feature = "capture-lab"))]
            Reply::Capture => writeln!(reply, "ERR DENIED"),
            #[cfg(feature = "timer-lab")]
            Reply::Timing => {
                let [once, periodic, wakes, peak] = alarms::stats();
                writeln!(reply, "TIMING {once} {periodic} {wakes} {peak}")
            }
            #[cfg(not(feature = "timer-lab"))]
            Reply::Timing => writeln!(reply, "ERR DENIED"),
            Reply::Profile => {
                let [rt, p, a, sp, sa, si, latency] = metrics::profile();
                writeln!(
                    reply,
                    "PROFILE {} {rt} {p} {a} {sp} {sa} {si} {latency} {}",
                    load.permille,
                    port::context::cycles()
                )
            }
            Reply::Kernel => {
                let [changes, preempt, checks, faults, restarts] = port::context::stats();
                let [audit, starts, resumed] = jobs::audit_stats();
                writeln!(
                    reply,
                    "KERNEL {} {} {changes} {preempt} {checks} {faults} {restarts} {audit} {starts} {resumed}",
                    u8::from(port::pms::healthy()),
                    port::pms::denied()
                )
            }
            Reply::Hello => writeln!(
                reply,
                "SLOS {} {} gp={} period={} rf=0 mode={MODE}",
                slos_gp::ABI,
                env!("CARGO_PKG_VERSION"),
                gp as u8,
                PERIOD
            ),
            Reply::Frame => send_block(&mut reply, &mut source, stage,&mut lease),
            Reply::Objects => {
                let (n, peak) = stage.stats();
                let [posted, received, rejected] = jobs::queue_stats();
                let [boost, handoff] = port::context::inheritance();
                writeln!(
                    reply,
                    "OBJECTS {n} {peak} {posted} {received} {rejected} {boost} {handoff}"
                )
            }
            Reply::Status => {
                let [irq, packed, retries, peak, jitter] = jobs::stats();
                writeln!(
                    reply,
                    "STATUS {irq} {packed} {retries} {peak} {feeds} {jitter}"
                )
            }
            Reply::Data(s) => writeln!(
                reply,
                "DATA {} {} {} {} {} {} {}",
                s.core, s.number, s.start_us, s.adc, s.max_late_us, s.missed, s.dropped
            ),
            Reply::Ticket(t,n)=>writeln!(reply,"TAG {t} {n}"),
            Reply::Progress(n) => writeln!(reply, "PROGRESS {n}"),
            Reply::Offline => writeln!(reply, "ERR OFFLINE"),
            Reply::Empty => writeln!(reply, "ERR EMPTY"),
            Reply::Denied => writeln!(reply, "ERR DENIED"),
            Reply::Stale => writeln!(reply, "ERR STALE"),
            Reply::Invalid => writeln!(reply, "ERR INVALID"),
        }.unwrap();
    }
}
