//! XIAO ESP32-C6. HP timer interrupt owns D0, LP audits every conversion.
//! GP drains complete blocks and services USB in bounded pieces.
#![no_std]
#![no_main]
#![deny(unsafe_code)]
#[allow(unsafe_code)]
mod port;
#[cfg(all(feature = "dump-lab", feature = "stall-lab"))]
compile_error!("select one lab mode");

use core::{fmt::Write, num::NonZeroU32};
use esp_hal::{
    Blocking,
    analog::adc::{Adc, AdcConfig, AdcPin, Attenuation},
    clock::CpuClock,
    handler,
    interrupt::Priority,
    peripherals::{ADC1, GPIO0},
    time::{Duration, Instant},
    timer::{
        PeriodicTimer,
        systimer::SystemTimer,
        timg::{MwdtStage, TimerGroup},
    },
    usb::usb_serial_jtag::{Config, TxConfig, UsbSerialJtag},
};
use esp_sync::NonReentrantMutex;
use slos_ipc::{Channel, stream::Pipe};
use slos_rt::{Event, Executive, packet::Packetizer};
use static_cell::StaticCell;

esp_bootloader_esp_idf::esp_app_desc!();
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
fn now() -> u64 {
    Instant::now().duration_since_epoch().as_micros()
}
static PIPE: StaticCell<Pipe> = StaticCell::new();
static CH: StaticCell<Channel> = StaticCell::new();
static RT: NonReentrantMutex<Option<Capture>> = NonReentrantMutex::new(None);
struct Capture {
    timer: PeriodicTimer<'static, Blocking>,
    adc: Adc<'static, ADC1<'static>, Blocking>,
    pin: AdcPin<GPIO0<'static>, ADC1<'static>>,
    peer: port::Peer,
    packets: Packetizer<'static>,
    exec: Executive<'static>,
    peak: u32,
    jitter: u32,
    last: u64,
    failed: bool,
}
#[handler(priority=Priority::Priority2)]
fn tick() {
    let begin = now();
    RT.with(|slot| {
        let c = slot.as_mut().unwrap();
        c.timer.clear_interrupt();
        if c.last != 0 {
            c.jitter = c.jitter.max(begin.abs_diff(c.last + 1000) as u32);
        }
        c.last = begin;
        let event = c.exec.on_interrupt(begin, || {
            while now() - begin < 400 {
                if let Ok(v) = c.adc.read_oneshot(&mut c.pin) {
                    return (v < 4096 && now() - begin < 400)
                        .then(|| c.peer.audit(v, begin))
                        .flatten();
                }
            }
            None
        });
        // Keep blocking USB traffic out of the single-slot handoff.
        let ok = event == Event::Published && c.packets.step() == Ok(true);
        let cost = now() - begin;
        c.peak = c.peak.max(cost as u32);
        if !ok || cost >= 1000 {
            c.failed = true;
            c.timer.unlisten();
        }
    });
}
fn stats() -> (u32, u32, u32, u32, bool) {
    RT.with(|s| {
        let c = s.as_ref().unwrap();
        (c.peer.count(), c.peer.digest(), c.peak, c.jitter, c.failed)
    })
}
const MODE: &str = if cfg!(feature = "stall-lab") {
    "stall"
} else if cfg!(feature = "path-lab") {
    "path"
} else if cfg!(feature = "dump-lab") {
    "dump"
} else {
    "normal"
};
type Usb = UsbSerialJtag<'static, Blocking>;
fn send(usb: &mut Usb, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let Ok(n) = usb.write(data) else { return false };
        if n == 0 {
            return false;
        }
        data = &data[n..];
    }
    usb.flush().is_ok()
}
#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let config =
        Config::default().with_tx(TxConfig::default().with_timeout(Duration::from_millis(5)));
    let mut usb = UsbSerialJtag::new(p.USB_DEVICE, p.GPIO13, p.GPIO12, config).unwrap();
    let mut wdt = TimerGroup::new(p.TIMG0).wdt;
    wdt.enable();
    wdt.set_timeout(MwdtStage::Stage0, Duration::from_millis(1000));
    wdt.feed();
    #[cfg(all(feature = "dump-lab", not(feature = "path-lab")))]
    let report = port::dump::run();
    #[cfg(feature = "path-lab")]
    let report = {
        use esp_hal::gpio::{Level, Output, OutputConfig};
        let before = port::dump::controls();
        let enable = Output::new(p.GPIO3, Level::Low, OutputConfig::default());
        let start = now();
        while now() - start < 100_000 {
            core::hint::spin_loop()
        }
        let onboard = Output::new(p.GPIO14, Level::Low, OutputConfig::default());
        assert!(enable.is_set_low() && onboard.is_set_low());
        let settle = now();
        while now() - settle < 1000 {
            core::hint::spin_loop()
        }
        let after = port::dump::paths();
        (before, after)
    };
    let peer = port::Peer::start(p.LP_CORE);
    port::prepare_adc();
    let mut cfg = AdcConfig::new();
    let pin = cfg.enable_pin(p.GPIO0, Attenuation::_11dB);
    let adc = Adc::new(p.ADC1, cfg).unwrap();
    let mut timer = PeriodicTimer::new(SystemTimer::new(p.SYSTIMER).alarm0);
    timer.set_interrupt_handler(tick);
    let (tx, rx) = CH.init_with(Channel::default).split();
    let pipe = PIPE.init_with(Pipe::default);
    let (sink, mut source) = pipe.split();
    let packets = Packetizer::new(rx, sink, NonZeroU32::new(1_000_000).unwrap());
    let exec = Executive::new(tx, 0, now(), NonZeroU32::new(1000).unwrap());
    RT.with(|slot| {
        let c = slot.insert(Capture {
            timer,
            adc,
            pin,
            exec,
            peer,
            packets,
            peak: 0,
            jitter: 0,
            last: 0,
            failed: false,
        });
        c.timer.start(Duration::from_micros(1000)).unwrap();
        c.timer.listen();
    });
    let mut cmd = [0; 5];
    let mut pos = 0;
    let mut last_byte = 0;
    let mut pending = false;
    let mut fed = 0u32;
    let mut blocks = 0u32;
    loop {
        let (_seq, _, _peak, _, failed) = stats();
        if failed {
            #[cfg(feature = "stall-lab")]
            if _seq == 3999 && _peak >= 700 {
                let _ = send(&mut usb, b"OFFLINE stalled rf=0\n");
            }
            loop {
                core::hint::spin_loop()
            }
        }

        if let Some(block) = source.pop().unwrap() {
            blocks = blocks.wrapping_add(1);
            let last = (block.first + 31) as u32;
            if last.wrapping_sub(fed) != 32 || block.gaps != 0 || block.dropped_blocks != 0 {
                loop {
                    core::hint::spin_loop()
                }
            }
            wdt.feed();
            fed = last;
            if pending {
                pending = false;
                // Record the LP witness at the exact same sequence as this block.
                let (done, check, _, _, error) = stats();
                if error || done != (block.first + 31) as u32 {
                    continue;
                }
                let mut record = [0u8; slos_ipc::stream::BYTES + 4];
                record[..slos_ipc::stream::BYTES].copy_from_slice(&block.encode());
                record[slos_ipc::stream::BYTES..].copy_from_slice(&check.to_le_bytes());
                if !send(&mut usb, &record) {
                    continue;
                }
            }
        }
        if pending || !usb.read_ready() {
            continue;
        }
        if pos > 0 && now() - last_byte > 50_000 {
            pos = 0;
        }
        last_byte = now();
        let n = usb.read_buffered(&mut cmd[pos..]).unwrap_or(0);
        pos += n;
        if pos < cmd.len() {
            continue;
        }
        pos = 0;
        match &cmd {
            #[cfg(feature = "path-lab")]
            b"SLOSP" => {
                for row in report.0.iter().chain(&report.1) {
                    let _ = write!(usb, "C6P");
                    for value in row {
                        let _ = write!(usb, " {value}");
                    }
                    let _ = writeln!(usb, " rf=0");
                }
            }
            #[cfg(all(feature = "dump-lab", not(feature = "path-lab")))]
            b"SLOSD" => {
                for row in report {
                    let _ = write!(usb, "C6D");
                    for value in &row[..11] {
                        let _ = write!(usb, " {value}");
                    }
                    let _ = writeln!(usb, " rf=0");
                }
            }
            b"SLOS?" => {
                let _ = writeln!(
                    usb,
                    "SLOS C6 {} {MODE} 1000 rf=0",
                    env!("CARGO_PKG_VERSION")
                );
            }
            b"SLOS!" => {
                let (seq, digest, peak, jitter, failed) = stats();
                if failed {
                    continue;
                }
                let _ = writeln!(
                    usb,
                    "STAT {seq} {digest} {peak} {jitter} {blocks} {fed} rf=0"
                );
            }
            b"SLOS+" => {
                pending = true;
                continue;
            }
            _ => {
                let _ = send(&mut usb, b"DENY\n");
                continue;
            }
        }
        let _ = usb.flush();
    }
}
