//! XIAO ESP32-C6. HP timer interrupt owns D0, LP audits every conversion.
//! GP drains complete blocks and services USB in bounded pieces.
#![no_std]
#![no_main]
#![deny(unsafe_code)]
#[cfg(feature = "mac-lab")]
mod mac;
#[cfg(feature = "usb-lab")]
mod pause;
#[cfg(feature = "mac-lab")]
const TX_BYTES: usize = mac::CAP;
#[cfg(not(feature = "mac-lab"))]
const TX_BYTES: usize = 208;
#[allow(unsafe_code)]
mod port;
#[cfg(any(
    all(feature = "usb-lab", any(feature = "dump-lab", feature = "stall-lab")),
    all(
        feature = "mac-lab",
        any(feature = "dump-lab", feature = "usb-lab", feature = "stall-lab")
    ),
    all(
        feature = "track6-lab",
        any(feature = "aux6-lab", feature = "cfg6-lab")
    ),
    all(feature = "edge6-lab", feature = "rate6-lab"),
    all(feature = "noise6-lab", feature = "sdm6-lab"),
    all(feature = "aux6-lab", feature = "cfg6-lab"),
    all(feature = "sync6-lab", feature = "buf6-lab"),
    all(feature = "live6-lab", feature = "hold6-lab"),
    all(feature = "gaincode6-lab", feature = "iqctrl6-lab"),
    all(feature = "index6-lab", feature = "bbadc6-lab"),
    all(
        feature = "rfpath6-lab",
        any(feature = "index6-lab", feature = "bbadc6-lab")
    ),
    all(
        feature = "bbseq6-lab",
        any(
            feature = "index6-lab",
            feature = "bbadc6-lab",
            feature = "rfpath6-lab"
        )
    ),
    all(
        feature = "bbread6-lab",
        any(
            feature = "bbseq6-lab",
            feature = "rfpath6-lab",
            feature = "bbadc6-lab",
            feature = "index6-lab"
        )
    ),
    all(feature = "beacon6-lab", feature = "swap6-lab"),
    all(feature = "auto6-lab", feature = "preset6-lab"),
    all(feature = "tap6-lab", feature = "span6-lab"),
    all(
        feature = "quiet6-lab",
        any(feature = "tap6-lab", feature = "span6-lab")
    ),
    all(feature = "drift-lab", any(feature = "wifi-lab", feature = "dsss-lab")),
    all(feature = "dsss-lab", feature = "wifi-lab"),
    all(feature = "dump-lab", feature = "stall-lab"),
    all(feature = "cycle-lab", feature = "handoff-lab"),
    all(
        feature = "domain-lab",
        any(feature = "cycle-lab", feature = "handoff-lab")
    ),
    all(
        feature = "sense-lab",
        any(feature = "clock-lab", feature = "path-lab")
    ),
    all(feature = "clock-lab", feature = "path-lab")
))]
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
fn panic(_info: &core::panic::PanicInfo) -> ! {
    // Only the lab build emits a fixed diagnostic. No panic messages,
    // paths, network identifiers or packet data leave the target.
    #[cfg(feature = "rfsel6-lab")]
    if let Some(site) = _info.location() {
        let file = if site.file().ends_with("held.rs") {
            b'H'
        } else if site.file().ends_with("main.rs") {
            b'M'
        } else {
            b'X'
        };
        let mut message = *b"RFSTOP X0000\n";
        message[7] = file;
        let mut line = site.line();
        for pos in (8..12).rev() {
            message[pos] += (line % 10) as u8;
            line /= 10;
        }
        port::stop_diagnostic(message);
    }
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
#[cfg(all(feature = "ref6-lab", feature = "gain-lab"))]
compile_error!("select one lab mode");
const MODE: &str = if cfg!(feature = "stall-lab") {
    "stall"
} else if cfg!(feature = "flip6-lab") {
    "flip6"
} else if cfg!(feature = "edge6-lab") {
    "edge6"
} else if cfg!(feature = "speed6-lab") {
    "speed6"
} else if cfg!(feature = "pace6-lab") {
    "pace6"
} else if cfg!(feature = "stream6-lab") {
    "stream6"
} else if cfg!(feature = "noise6-lab") {
    "noise6"
} else if cfg!(feature = "sdm6-lab") {
    "sdm6"
} else if cfg!(feature = "track6-lab") {
    "track6"
} else if cfg!(feature = "cfg6-lab") {
    "cfg6"
} else if cfg!(feature = "aux6-lab") {
    "aux6"
} else if cfg!(feature = "rfsel6-lab") {
    "rfsel6"
} else if cfg!(feature = "pbus6-lab") {
    "pbus6"
} else if cfg!(feature = "gaincode6-lab") {
    "gaincode6"
} else if cfg!(feature = "iqstep6-lab") {
    "iqstep6"
} else if cfg!(feature = "iqctrl6-lab") {
    "iqctrl6"
} else if cfg!(feature = "bbread6-lab") {
    "bbread6"
} else if cfg!(feature = "bbrev6-lab") {
    "bbrev6"
} else if cfg!(feature = "bbseq6-lab") {
    "bbseq6"
} else if cfg!(feature = "rfpath6-lab") {
    "rfpath6"
} else if cfg!(feature = "rate6-lab") {
    "rate6"
} else if cfg!(feature = "bbadc6-lab") {
    "bbadc6"
} else if cfg!(feature = "reverse6-lab") {
    "reverse6"
} else if cfg!(feature = "index6-lab") {
    "index6"
} else if cfg!(feature = "analog6-lab") {
    "analog6"
} else if cfg!(feature = "fe6-lab") {
    "fe6"
} else if cfg!(feature = "free6-lab") {
    "free6"
} else if cfg!(feature = "live6-lab") {
    "live6"
} else if cfg!(feature = "hold6-lab") {
    "hold6"
} else if cfg!(feature = "ckgen6-lab") {
    "ckgen6"
} else if cfg!(feature = "sync6-lab") {
    "sync6"
} else if cfg!(feature = "buf6-lab") {
    "buf6"
} else if cfg!(feature = "ready6-lab") {
    "ready6"
} else if cfg!(feature = "queue6-lab") {
    "queue6"
} else if cfg!(feature = "beacon6-lab") {
    "beacon6"
} else if cfg!(feature = "swap6-lab") {
    "swap6"
} else if cfg!(feature = "auto6-lab") {
    "auto6"
} else if cfg!(feature = "preset6-lab") {
    "preset6"
} else if cfg!(feature = "direct6-lab") {
    "direct6"
} else if cfg!(feature = "quiet6-lab") {
    "quiet6"
} else if cfg!(feature = "split6-lab") {
    "split6"
} else if cfg!(feature = "tap6-lab") {
    "tap6"
} else if cfg!(feature = "span6-lab") {
    "span6"
} else if cfg!(feature = "meter6-lab") {
    "meter6"
} else if cfg!(feature = "agc6-lab") {
    "agc6"
} else if cfg!(feature = "clock6-lab") {
    "clock6"
} else if cfg!(feature = "cold6-lab") {
    "cold6"
} else if cfg!(feature = "ref6-lab") {
    "ref6"
} else if cfg!(feature = "table6-lab") {
    "table6"
} else if cfg!(all(feature = "gain-lab", feature = "synth-lab")) {
    "gain6"
} else if cfg!(feature = "gain-lab") {
    "gain"
} else if cfg!(feature = "synth-lab") {
    "synth"
} else if cfg!(feature = "phy-lab") {
    "phy"
} else if cfg!(feature = "wifi-lab") {
    "wifi"
} else if cfg!(feature = "drift-lab") {
    "drift"
} else if cfg!(feature = "dsss-lab") {
    "dsss"
} else if cfg!(feature = "mac-lab") {
    "mac"
} else if cfg!(feature = "usb-lab") {
    "usb"
} else if cfg!(feature = "handoff-lab") {
    "handoff"
} else if cfg!(feature = "cycle-lab") {
    "cycle"
} else if cfg!(feature = "domain-lab") {
    "domain"
} else if cfg!(feature = "bus-lab") {
    "bus"
} else if cfg!(feature = "gate-lab") {
    "gate"
} else if cfg!(feature = "sense-lab") {
    "sense"
} else if cfg!(feature = "clock-lab") {
    "clock"
} else if cfg!(feature = "path-lab") {
    "path"
} else if cfg!(feature = "dump-lab") {
    "dump"
} else {
    "normal"
};
type Usb = UsbSerialJtag<'static, Blocking>;
#[cfg(any(feature = "stall-lab", feature = "beacon6-lab"))]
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
// One bounded response at a time. A stalled USB reader must never keep
// the foreground loop from draining and auditing the next ADC block.
struct Tx {
    bytes: [u8; TX_BYTES],
    at: usize,
    len: usize,
}
impl core::fmt::Write for Tx {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.append(s.as_bytes());
        Ok(())
    }
}
impl Tx {
    fn append(&mut self, data: &[u8]) {
        self.bytes[self.len..self.len + data.len()].copy_from_slice(data);
        self.len += data.len();
    }
    fn busy(&mut self, usb: &mut Usb) -> bool {
        if self.at < self.len {
            if usb.write_ready() {
                self.at += usb.write(&self.bytes[self.at..self.len]).unwrap();
            }
            return true;
        }
        if self.len != 0 {
            if !usb.try_flush() {
                return true;
            }
            self.bytes[..self.len].fill(0);
            self.len = 0;
            self.at = 0;
        }
        false
    }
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
    #[cfg(feature = "drift-lab")]
    let burst = {
        use slos_rt::dsss::burst::lab::{Buffer, COUNT, SIZE, VALID, check_work, fill};
        static SCRATCH: StaticCell<Buffer> = StaticCell::new();
        let buf = SCRATCH.init_with(|| [[0; 2]; SIZE]);
        let mut times = [[0u32; 6]; 6];
        let mut ranks = [[0u32; 5]; COUNT];
        let mut batches = [[0u32; 3]; 3];
        let mut damaged = [0u32; 5];
        let mut stages = [[0u32; 5]; COUNT];
        for i in 0..COUNT {
            let input = fill(buf, i).unwrap();
            for offset in 0..6 {
                let j = (i + offset) % 6;
                let mut work = [0; 5];
                let t = now();
                let passed = check_work(input, i, j, &mut work);
                let us = (now() - t) as u32;
                if i == 14 && j == 3 {
                    damaged = work;
                }
                let slot = &mut times[j];
                slot[0] |= u32::from(passed) << i;
                slot[1 + usize::from(i >= VALID)] += us;
                slot[3] = slot[3].max(us);
                if i >= 14 {
                    slot[i - 10] = us;
                }
                wdt.feed();
            }
            if slos_rt::dsss::burst::lab::PROFILE_CASES.contains(&i) {
                ranks[i] = slos_rt::dsss::burst::lab::profile48(input, i, now).unwrap();
                stages[i] = slos_rt::dsss::burst::lab::profile47(input, i, now).unwrap();
                wdt.feed();
            }
            // Rotate the order of the three eight-replay blocks.
            for k in [i % 3, (i + 1) % 3, (i + 2) % 3] {
                let mut ok = true;
                let t = now();
                for _ in 0..8 {
                    ok &= slos_rt::dsss::burst::lab::check_method(input, i, k + 3);
                }
                let us = (now() - t) as u32;
                let batch = &mut batches[k];
                batch[0] |= u32::from(ok) << i;
                batch[1] += us;
                batch[2] = batch[2].max(us);
                wdt.feed();
            }
        }
        (times, damaged, batches, stages, ranks)
    };
    #[cfg(feature = "dsss-lab")]
    let digital = {
        use slos_rt::dsss::fixture::{Buffer, CASE_COUNT, SIZE, check};
        static SCRATCH: StaticCell<Buffer> = StaticCell::new();
        let buf = SCRATCH.init_with(|| [[0; 2]; SIZE]);
        let start = now();
        let mut mask = 0u32;
        for i in 0..CASE_COUNT {
            if check(buf, i) {
                mask |= 1 << i;
            }
            wdt.feed();
        }
        let decoder_us = now() - start;
        use slos_rt::dsss::link::lab::{CASES, Trial};
        static LINK: StaticCell<Trial> = StaticCell::new();
        let trial = LINK.init_with(Trial::begin);
        let start = now();
        for _ in 0..CASES {
            if trial.step().is_none() {
                break;
            }
            wdt.feed();
        }
        (mask, decoder_us, trial.totals(), now() - start)
    };
    #[cfg(feature = "phy-lab")]
    let _switch = {
        use esp_hal::gpio::{Level, Output, OutputConfig};
        let enable = Output::new(p.GPIO3, Level::Low, OutputConfig::default());
        let t = now();
        while now() - t < 100_000 {
            core::hint::spin_loop()
        }
        let onboard = Output::new(p.GPIO14, Level::Low, OutputConfig::default());
        let t = now();
        while now() - t < 1000 {
            core::hint::spin_loop()
        }
        assert!(enable.is_set_low() && onboard.is_set_low());
        (enable, onboard)
    };
    #[cfg(feature = "rfpath6-lab")]
    let rf_initial = port::wifi::initial().expect("PLL bus reset profile");
    #[cfg(feature = "wifi-lab")]
    let mut wifi = port::wifi::EMPTY;
    #[cfg(feature = "wifi-lab")]
    {
        #[cfg(feature = "beacon6-lab")]
        let mut packet = [0u8; 33];
        #[cfg(feature = "beacon6-lab")]
        let target = {
            let mut hello = [0; 5];
            let mut read = |usb: &mut Usb, dst: &mut [u8], limit: u64| {
                let start = now();
                let mut n = 0;
                while n < dst.len() && now() - start < limit {
                    if usb.read_ready() {
                        n += usb.read_buffered(&mut dst[n..]).unwrap_or(0)
                    }
                    wdt.feed();
                }
                n == dst.len()
            };
            assert!(read(&mut usb, &mut hello, 60_000_000));
            #[cfg(feature = "rfpath6-lab")]
            if &hello == b"S64R?" {
                let mut reply = Tx {
                    bytes: [0; TX_BYTES],
                    at: 0,
                    len: 0,
                };
                writeln!(reply, "SLOS C6 {} retained rf=0", env!("CARGO_PKG_VERSION")).unwrap();
                write!(reply, "RFPATH 0").unwrap();
                for v in rf_initial {
                    write!(reply, " {v}").unwrap();
                }
                writeln!(reply).unwrap();
                assert!(send(&mut usb, &reply.bytes[..reply.len]));
                // No fallthrough into tuning after a read-only query.
                loop {
                    wdt.feed();
                }
            }
            assert_eq!(&hello, b"S49B?");
            assert!(send(
                &mut usb,
                if cfg!(feature = "flip6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " flip6\n").as_bytes()
                } else if cfg!(feature = "edge6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " edge6\n").as_bytes()
                } else if cfg!(feature = "speed6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " speed6\n").as_bytes()
                } else if cfg!(feature = "pace6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " pace6\n").as_bytes()
                } else if cfg!(feature = "stream6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " stream6\n").as_bytes()
                } else if cfg!(feature = "noise6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " noise6\n").as_bytes()
                } else if cfg!(feature = "sdm6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " sdm6\n").as_bytes()
                } else if cfg!(feature = "track6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " track6\n").as_bytes()
                } else if cfg!(feature = "cfg6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " cfg6\n").as_bytes()
                } else if cfg!(feature = "aux6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " aux6\n").as_bytes()
                } else if cfg!(feature = "rfsel6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " rfsel6\n").as_bytes()
                } else if cfg!(feature = "pbus6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " pbus6\n").as_bytes()
                } else if cfg!(feature = "gaincode6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " gaincode6\n").as_bytes()
                } else if cfg!(feature = "iqstep6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " iqstep6\n").as_bytes()
                } else if cfg!(feature = "iqctrl6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " iqctrl6\n").as_bytes()
                } else if cfg!(feature = "bbread6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " bbread6\n").as_bytes()
                } else if cfg!(feature = "bbrev6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " bbrev6\n").as_bytes()
                } else if cfg!(feature = "bbseq6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " bbseq6\n").as_bytes()
                } else if cfg!(feature = "rfpath6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " rfpath6\n").as_bytes()
                } else if cfg!(feature = "rate6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " rate6\n").as_bytes()
                } else if cfg!(feature = "bbadc6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " bbadc6\n").as_bytes()
                } else if cfg!(feature = "reverse6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " reverse6\n").as_bytes()
                } else if cfg!(feature = "index6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " index6\n").as_bytes()
                } else if cfg!(feature = "analog6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " analog6\n").as_bytes()
                } else if cfg!(feature = "fe6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " fe6\n").as_bytes()
                } else if cfg!(feature = "free6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " free6\n").as_bytes()
                } else if cfg!(feature = "live6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " live6\n").as_bytes()
                } else if cfg!(feature = "hold6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " hold6\n").as_bytes()
                } else if cfg!(feature = "ckgen6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " ckgen6\n").as_bytes()
                } else if cfg!(feature = "sync6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " sync6\n").as_bytes()
                } else if cfg!(feature = "buf6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " buf6\n").as_bytes()
                } else if cfg!(feature = "ready6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " ready6\n").as_bytes()
                } else if cfg!(feature = "queue6-lab") {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " queue6\n").as_bytes()
                } else {
                    concat!("READY SLOS ", env!("CARGO_PKG_VERSION"), " beacon6\n").as_bytes()
                }
            ));
            assert!(read(&mut usb, &mut packet, 5_000_000));
            let n = packet[0] as usize;
            assert!(
                (1..=32).contains(&n)
                    && packet[1..=n].iter().any(|x| *x != 0)
                    && packet[n + 1..].iter().all(|x| *x == 0)
            );
            &packet[1..=n]
        };
        #[cfg(not(feature = "beacon6-lab"))]
        let target = &[];
        port::wifi::start(|| wdt.feed(), target, &mut wifi);
        #[cfg(feature = "beacon6-lab")]
        packet.fill(0);
    };
    #[cfg(feature = "wifi-lab")]
    assert!(wifi.iter().all(|r| r[15] == 1
        && r[18] == 0
        && r[19] == 1
        && (!cfg!(feature = "phy-lab") || r[23] == 1)));
    #[cfg(all(
        feature = "dump-lab",
        not(any(feature = "clock-lab", feature = "path-lab", feature = "sense-lab"))
    ))]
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
    #[cfg(feature = "clock-lab")]
    let clock_report = port::dump::clocks();
    #[cfg(any(feature = "cycle-lab", feature = "domain-lab"))]
    let sense_report = {
        use esp_hal::gpio::{Level, Output, OutputConfig};
        #[cfg(feature = "domain-lab")]
        const EACH: usize = 3 * slos_rt::c6_domain::RECORDS;
        #[cfg(not(feature = "domain-lab"))]
        const EACH: usize = 21;
        // Static report avoids four captures' worth of stack storage.
        static REPORT: StaticCell<[[u32; 17]; 4 * EACH]> = StaticCell::new();
        let rows = REPORT.init_with(|| [[0; 17]; 4 * EACH]);
        let enable = Output::new(p.GPIO3, Level::Low, OutputConfig::default());
        let delay = |us: u64| {
            let t = now();
            while now() - t < us {
                core::hint::spin_loop()
            }
        };
        delay(100000);
        let mut select = Output::new(p.GPIO14, Level::Low, OutputConfig::default());
        for (phase, dst) in rows.as_chunks_mut::<EACH>().0.iter_mut().enumerate() {
            let external = matches!(phase, 1 | 2);
            select.set_level(if external { Level::High } else { Level::Low });
            delay(5000);
            assert!(enable.is_set_low() && select.is_set_high() == external);
            #[cfg(feature = "domain-lab")]
            port::dump::domains(phase, dst, || wdt.feed());
            #[cfg(feature = "cycle-lab")]
            port::dump::cycles(dst, || wdt.feed());
            assert!(enable.is_set_low() && select.is_set_high() == external);
            // Hundreds digit marks the ABBA phase, not another selector.
            #[cfg(feature = "cycle-lab")]
            for row in dst {
                row[0] += 100 * phase as u32;
            }
        }
        rows
    };
    #[cfg(feature = "handoff-lab")]
    let peer = port::Peer::start(p.LP_CORE);
    #[cfg(feature = "handoff-lab")]
    let sense_report = {
        static REPORT: StaticCell<[[u32; 17]; 176]> = StaticCell::new();
        let rows = REPORT.init_with(|| [[0; 17]; 176]);
        port::dump::handoffs(rows, || wdt.feed());
        rows
    };
    #[cfg(feature = "handoff-lab")]
    let mut suffix = Suffix::new(now(), sense_report);
    #[cfg(all(
        feature = "bus-lab",
        not(any(feature = "cycle-lab", feature = "handoff-lab", feature = "domain-lab"))
    ))]
    let sense_report = port::dump::buses();
    #[cfg(all(feature = "gate-lab", not(feature = "bus-lab")))]
    let sense_report = port::dump::gates();
    #[cfg(all(feature = "sense-lab", not(feature = "gate-lab")))]
    let sense_report = port::dump::senses();
    #[cfg(not(feature = "handoff-lab"))]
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
    #[cfg(feature = "mac-lab")]
    let mut bridge = mac::Bridge::new();
    let mut cmd = [0; 5];
    let mut pos = 0;
    let mut last_byte = 0;
    let mut tx = Tx {
        bytes: [0; TX_BYTES],
        at: 0,
        len: 0,
    };
    #[cfg(feature = "dump-lab")]
    let mut sending = None::<usize>;
    #[cfg(feature = "usb-lab")]
    let mut pause = pause::Trial::default();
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
                tx.append(&record);
            }
        }
        #[cfg(feature = "usb-lab")]
        pause.observe(tx.len > 0 && !usb.write_ready(), blocks);
        #[cfg(feature = "handoff-lab")]
        if suffix.expire(now(), sense_report) {
            sending = None;
        }
        if tx.busy(&mut usb) {
            continue;
        }
        #[cfg(feature = "mac-lab")]
        if bridge.poll(now(), &mut usb, &mut tx) {
            continue;
        }
        #[cfg(feature = "dump-lab")]
        if let Some(index) = sending {
            #[cfg(feature = "clock-lab")]
            let (tag, row, last) = ("C6C", &clock_report[index][..], clock_report.len());
            #[cfg(feature = "sense-lab")]
            let (tag, row, last) = (
                if cfg!(feature = "handoff-lab") {
                    match index {
                        0..=7 => "C6H",
                        8..=15 => "C6L",
                        16..=23 => "C6E",
                        24..=29 => "C6V",
                        30..=37 => "C6K",
                        38..=45 => "C6T",
                        46..=47 => "C6P",
                        _ => "C6F",
                    }
                } else if cfg!(feature = "cycle-lab") {
                    "C6Y"
                } else if cfg!(feature = "domain-lab") {
                    ["C6B", "C6J", "C6A"][index % 3]
                } else if cfg!(feature = "bus-lab") {
                    "C6B"
                } else if cfg!(feature = "gate-lab") {
                    "C6G"
                } else {
                    "C6R"
                },
                &sense_report[index][..],
                if cfg!(feature = "handoff-lab") && index < 48 {
                    48
                } else {
                    sense_report.len()
                },
            );
            #[cfg(feature = "path-lab")]
            let (tag, row, last) = (
                "C6P",
                if index < 2 {
                    &report.0[index][..]
                } else {
                    &report.1[index - 2][..]
                },
                22usize,
            );
            #[cfg(not(any(feature = "clock-lab", feature = "path-lab", feature = "sense-lab")))]
            let (tag, row, last) = ("C6D", &report[index][..11], report.len());
            tx.write_str(tag).unwrap();
            for value in row {
                write!(tx, " {value}").unwrap();
            }
            tx.write_str(" rf=0\n").unwrap();
            #[cfg(feature = "handoff-lab")]
            suffix.sent(index, sense_report);
            sending = (index + 1 < last).then_some(index + 1);
            continue;
        }
        #[cfg(feature = "usb-lab")]
        if pause.produce(&mut tx) {
            continue;
        }
        // Timeout is measured on the board from the last actual byte.
        if pos > 0 && now() - last_byte >= 50_000 {
            pos = 0;
            cmd.fill(0);
            tx.append(b"EXPIRED\n");
            continue;
        }
        if pending || !usb.read_ready() {
            continue;
        }
        let n = usb.read_buffered(&mut cmd[pos..]).unwrap_or(0);
        if n == 0 {
            continue;
        }
        last_byte = now();
        pos += n;
        if pos < cmd.len() {
            continue;
        }
        pos = 0;
        match &cmd {
            #[cfg(feature = "drift-lab")]
            [b'S', b'4', b'7', b'D', b'A'..=b'L' | b'O' | b'P'] => {
                let i = usize::from(cmd[4] - b'A');
                write!(tx, "STAGE {i}").unwrap();
                for v in burst.3[i] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "drift-lab")]
            [b'S', b'4', b'8', b'D', b'A'..=b'L' | b'O' | b'P'] => {
                let i = usize::from(cmd[4] - b'A');
                write!(tx, "RANK {i}").unwrap();
                for v in burst.4[i] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "drift-lab")]
            b"SL48D" => {
                tx.write_str("SHARED 0").unwrap();
                for v in burst.0[5].iter().chain(&burst.2[2]) {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "drift-lab")]
            b"SL46D" => {
                tx.write_str("FIXED 0").unwrap();
                for v in burst.0[4].iter().chain(burst.2[..2].iter().flatten()) {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "drift-lab")]
            b"SL45D" => {
                tx.write_str("CACHE 0").unwrap();
                for v in burst.0[3].iter().chain(&burst.1) {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "drift-lab")]
            b"SL44D" => {
                tx.write_str("COST 0").unwrap();
                for v in burst.0[..3].iter().flatten() {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "dsss-lab")]
            b"SL54D" => {
                let (frames, chips) = digital.2;
                writeln!(tx, "LINK synthetic {frames} {chips} {}", digital.3).unwrap();
            }
            #[cfg(feature = "dsss-lab")]
            b"SL41B" => {
                writeln!(tx, "DSSS synthetic {} {}", digital.0, digital.1).unwrap();
            }
            #[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
            [b'S', b'4', b'5', b'L', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "LAYER {i}").unwrap();
                for v in &wifi[i][port::wifi::DETAIL + 14..] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
            [b'S', b'4', b'6', b'R', b'0'..=b'1'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(
                    tx,
                    "{} {i}",
                    if cfg!(feature = "quiet6-lab") {
                        "AUTO"
                    } else {
                        "RELEASE"
                    }
                )
                .unwrap();
                for v in &wifi[1 + i][port::wifi::DETAIL..port::wifi::DETAIL + 14] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "split6-lab")]
            [b'S', b'4', b'6', b'0'..=b'3', b'A'..=b'N'] => {
                let i = usize::from(cmd[3] - b'0') * 14 + usize::from(cmd[4] - b'A');
                let p = 668 + i % 28 * 32;
                write!(tx, "FOCUS {i}").unwrap();
                for v in &wifi[1 + i / 28][p..p + 32] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "split6-lab")]
            [b'S', b'4', b'3', b'0'..=b'3', b'A'..=b'R'] => {
                let i = usize::from(cmd[3] - b'0') * 18 + usize::from(cmd[4] - b'A');
                let p = 236 + i % 18 * 24;
                write!(tx, "SPLIT {i}").unwrap();
                for v in &wifi[i / 18][p..p + 24] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(all(feature = "tap6-lab", not(feature = "split6-lab")))]
            [b'S', b'4', b'2', b'0'..=b'3', b'A'..=b'R'] => {
                let i = usize::from(cmd[3] - b'0') * 18 + usize::from(cmd[4] - b'A');
                let p = 236 + i % 18 * 22;
                write!(tx, "TAP {i}").unwrap();
                for v in &wifi[i / 18][p..p + 22] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "meter6-lab")]
            b"SL41E" => {
                tx.write_str("ENDS 0").unwrap();
                for window in &wifi {
                    for value in &window[231..236] {
                        write!(tx, " {value}").unwrap();
                    }
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "bbseq6-lab")]
            [b'S', b'6', b'5', b'G' | b'I', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                let row = &wifi[i][383..port::wifi::DETAIL];
                let (gate, input) = row.split_at(slos_rt::c6_bbseq::GATE_WORDS);
                let (tag, values) = if cmd[3] == b'G' {
                    ("BBSEQ", gate)
                } else {
                    ("BBIN", input)
                };
                write!(tx, "{tag} {i}").unwrap();
                for v in values {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "rfpath6-lab")]
            [b'S', b'6', b'4', b'P', b'0'..=b'4'] => {
                let i = usize::from(cmd[4] - b'0');
                let data = if i == 0 {
                    &rf_initial[..]
                } else {
                    let n = slos_rt::c6_rfpath::WORDS;
                    let start = 383 + (i - 1) % 2 * n;
                    &wifi[1 + (i - 1) / 2][start..start + n]
                };
                write!(tx, "RFPATH {i}").unwrap();
                for v in data {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(any(feature = "bbadc6-lab", feature = "pace6-lab"))]
            [b'S', b'6', b'3', b'A', b'1'..=b'2'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "BBADC {i}").unwrap();
                for v in &wifi[i][port::wifi::ADC_BASE..port::wifi::DETAIL] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "edge6-lab")]
            [b'S', b'7', b'7', b'E', b'1'..=b'2'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "EDGE {i}").unwrap();
                for v in &wifi[i][port::wifi::EDGE_BASE..port::wifi::ADC_BASE] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "index6-lab")]
            [b'S', b'6', b'2', b'I', b'1'..=b'2'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "INDEX {i}").unwrap();
                for v in &wifi[i][383..port::wifi::DETAIL] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "iqctrl6-lab")]
            [b'S', b'6', b'7', b'I', b'1'..=b'2'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "RXIQ {i}").unwrap();
                for v in &wifi[i][slos_rt::c6_iq_trial::BASE..port::wifi::DETAIL] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(any(feature = "stream6-lab", feature = "speed6-lab", feature = "edge6-lab"))]
            [b'S', b'7', b'5', b'F', b'0'..=b'3'] => {
                use port::wifi::FLOW_BASE as BASE;
                use slos_rt::c6_stream::WORDS;
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "FLOW {i}").unwrap();
                for v in &wifi[i][BASE..BASE + WORDS] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "noise6-lab")]
            [b'S', b'7', b'4', b'N', b'0'..=b'3'] => {
                use slos_rt::c6_noise::{BASE, WORDS};
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "NOISE {i}").unwrap();
                for v in &wifi[i][BASE..BASE + WORDS] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "sdm6-lab")]
            [b'S', b'7', b'3', b'D', b'1'..=b'2'] => {
                use slos_rt::c6_synth::sdm::{BASE, WORDS};
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "SDM {i}").unwrap();
                for v in &wifi[i][BASE..BASE + WORDS] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "track6-lab")]
            [b'S', b'7', b'2', b'A', b'0'..=b'3'] => {
                use slos_rt::c6_agc_watch::{BASE, WORDS};
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "AGCW {i}").unwrap();
                for v in &wifi[i][BASE..BASE + WORDS] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "pbus6-lab")]
            [b'S', b'6', b'9', b'0'..=b'3', b'0'..=b'4'] => {
                use slos_rt::c6_pbus::{BASE, WORDS};
                let i = usize::from(cmd[3] - b'0');
                let j = usize::from(cmd[4] - b'0');
                let k = BASE + j * WORDS;
                write!(tx, "PBUS {}", 5 * i + j).unwrap();
                for v in &wifi[i][k..k + WORDS] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "gaincode6-lab")]
            [b'S', b'6', b'8', b'0'..=b'3', b'0'..=b'4'] => {
                use slos_rt::c6_gain_plan::{BASE, WORDS};
                let i = usize::from(cmd[3] - b'0');
                let j = usize::from(cmd[4] - b'0');
                let k = BASE + j * WORDS;
                write!(tx, "ROUTE {}", 5 * i + j).unwrap();
                for v in &wifi[i][k..k + WORDS] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "bbread6-lab")]
            [b'S', b'6', b'6', b'0'..=b'3', b'0'..=b'4'] => {
                use slos_rt::c6_digital::{BASE, WORDS};
                let i = usize::from(cmd[3] - b'0');
                let j = usize::from(cmd[4] - b'0');
                let start = BASE + j * WORDS;
                write!(tx, "INPUT {}", 5 * i + j).unwrap();
                for v in &wifi[i][start..start + WORDS] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "analog6-lab")]
            [b'S', b'6', b'1', b'0'..=b'3', b'0'..=b'4'] => {
                let i = usize::from(cmd[3] - b'0');
                let j = usize::from(cmd[4] - b'0');
                let start = 343 + j * slos_rt::c6_analog::WORDS;
                write!(tx, "ANALOG {}", 5 * i + j).unwrap();
                for v in &wifi[i][start..start + slos_rt::c6_analog::WORDS] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "free6-lab")]
            [b'S', b'6', b'0', b'C', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "RXCLK {i}").unwrap();
                for v in &wifi[i][330..343] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "live6-lab")]
            [b'S', b'5', b'9', b'0'..=b'3', b'0'..=b'4'] => {
                let i = usize::from(cmd[3] - b'0');
                let j = usize::from(cmd[4] - b'0');
                write!(tx, "LIVE {}", 5 * i + j).unwrap();
                for v in port::wifi::live::row(&wifi[i], j) {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "ckgen6-lab")]
            [b'S', b'5', b'7', b'C', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                let [pre, on, tail, restored, polls] =
                    wifi[i][240..245].first_chunk::<5>().unwrap();
                writeln!(tx, "CKGEN {i} {pre} {on} {tail} {restored} {polls}").unwrap();
            }
            #[cfg(feature = "sync6-lab")]
            [b'S', b'5', b'5', b'P', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                let [a, b, c, d] = wifi[i][236..240].first_chunk::<4>().unwrap();
                writeln!(tx, "COARSE {i} {a} {b} {c} {d}").unwrap();
            }
            #[cfg(feature = "sync6-lab")]
            [b'S', b'5', b'2', b'G' | b'P' | b'T', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                let (tag, range) = match cmd[3] {
                    b'G' => ("BBGATE", 202..211),
                    b'P' => ("BBPRE", 211..221),
                    _ => ("BBPOST", 221..231),
                };
                write!(tx, "{tag} {i}").unwrap();
                for v in &wifi[i][range] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "ready6-lab")]
            [b'S', b'5', b'1', b'R', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "READYRX {i}").unwrap();
                for v in &wifi[i][182..202] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "queue6-lab")]
            [b'S', b'5', b'0', b'Q', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "QUEUE {i}").unwrap();
                for v in &wifi[i][172..182] {
                    write!(tx, " {v}").unwrap();
                }
                writeln!(tx).unwrap();
            }
            #[cfg(feature = "beacon6-lab")]
            [b'S', b'4', b'9', b'M', b'0'..=b'1'] => {
                let i = usize::from(cmd[4] - b'0');
                writeln!(tx, "MATCH {i} {}", wifi[i + 1][171]).unwrap();
            }
            #[cfg(feature = "auto6-lab")]
            [b'S', b'4', b'8', b'G', b'0'..=b'1'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "GATES {i}").unwrap();
                for v in &wifi[i + 1][157..171] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "direct6-lab")]
            [b'S', b'4', b'7', b'T', b'0'..=b'3'] => {
                let i = usize::from(cmd[4] - b'0');
                write!(tx, "TRACE {i}").unwrap();
                for v in &wifi[i][152..157] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "direct6-lab")]
            [b'S', b'L', b'4', b'0', b'Q'..=b'Z'] => tx.write_str("DENY\n").unwrap(),
            #[cfg(feature = "meter6-lab")]
            [b'S', b'L', b'4', b'0', b'A'..=b'Z'] => {
                let id = usize::from(cmd[4] - b'A');
                let (tag, i, from, to) = match id {
                    0..=3 => ("METER", id, 100, 116),
                    4..=15 => {
                        let offset = 116 + (id - 4) % 3 * 12;
                        ("CCA", (id - 4) / 3, offset, offset + 12)
                    }
                    _ => {
                        let offset = 152 + (id - 16) % 5 * 16;
                        ("INDEX", 1 + (id - 16) / 5, offset, (offset + 16).min(231))
                    }
                };
                write!(tx, "{tag} {id} {i}").unwrap();
                for v in &wifi[i][from..to] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "cold6-lab")]
            [b'S', b'L', b'O', b'S', b'w'..=b'z'] => {
                let i = usize::from(cmd[4] - b'w');
                write!(tx, "PATH {i}").unwrap();
                for v in &wifi[i][88..100] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "ref6-lab")]
            [b'S', b'L', b'O', b'S', b'o'..=b'v'] => {
                let id = usize::from(cmd[4] - b'o');
                let i = id / 4 + 1;
                let j = id % 4;
                if j < 3 {
                    write!(tx, "OBS {i} {j}").unwrap();
                    let base = 54 + j * 11;
                    for v in &wifi[i][base..base + 11] {
                        write!(tx, " {v}").unwrap();
                    }
                } else {
                    write!(
                        tx,
                        "{} {i}",
                        if cfg!(feature = "direct6-lab") {
                            "SETUP"
                        } else {
                            "STEP"
                        }
                    )
                    .unwrap();
                    for v in &wifi[i][50..54] {
                        write!(tx, " {v}").unwrap();
                    }
                    write!(tx, " {}", wifi[i][87]).unwrap();
                }
                tx.write_str("\n").unwrap();
            }
            #[cfg(feature = "table6-lab")]
            b"SLOSm" | b"SLOSn" => {
                let i = usize::from(cmd[4] - b'm') + 1;
                write!(tx, "BANK {i}").unwrap();
                for v in &wifi[i][162..] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str(" rf=0\n").unwrap();
            }
            #[cfg(feature = "gain-lab")]
            b"SLOSk" | b"SLOSl" => {
                let i = usize::from(cmd[4] - b'k') + 1;
                write!(tx, "TRACK {i}").unwrap();
                for v in &wifi[i][152..162] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str(" rf=0\n").unwrap();
            }
            #[cfg(feature = "gain-lab")]
            [b'S', b'L', b'O', b'S', b'c'..=b'j'] => {
                let k = usize::from(cmd[4] - b'c');
                let i = k / 4 + 1;
                let start = k % 4 * 20;
                let end = (start + 20).min(79);
                write!(tx, "TABLE {i} {start}").unwrap();
                for v in &wifi[i][73 + start..73 + end] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str(" rf=0\n").unwrap();
            }
            #[cfg(feature = "gain-lab")]
            b"SLOSa" | b"SLOSb" => {
                let i = usize::from(cmd[4] - b'a') + 1;
                write!(tx, "GAIN {i}").unwrap();
                for v in &wifi[i][50..73] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str(" rf=0\n").unwrap();
            }
            #[cfg(feature = "synth-lab")]
            b"SLOS9" => {
                tx.write_str("NRX").unwrap();
                for row in &wifi {
                    for v in &row[46..50] {
                        write!(tx, " {v}").unwrap();
                    }
                }
                tx.write_str(" rf=0\n").unwrap();
            }
            #[cfg(feature = "synth-lab")]
            b"SLOS5" | b"SLOS6" | b"SLOS7" | b"SLOS8" => {
                let i = usize::from(cmd[4] - b'5');
                write!(tx, "SYN {i}").unwrap();
                for v in &wifi[i][26..46] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str(" rf=0\n").unwrap();
            }
            #[cfg(feature = "phy-lab")]
            b"SLOS1" | b"SLOS2" | b"SLOS3" | b"SLOS4" => {
                let row = &wifi[usize::from(cmd[4] - b'1')];
                tx.write_str("PHY").unwrap();
                for v in &row[20..26] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str(" WIFI").unwrap();
                for v in &row[..20] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str(" rf=0\n").unwrap();
            }
            #[cfg(all(feature = "wifi-lab", not(feature = "phy-lab")))]
            b"SLOSI" | b"SLOSJ" => {
                tx.write_str("WIFI").unwrap();
                for v in &wifi[usize::from(cmd[4] == b'J')][..20] {
                    write!(tx, " {v}").unwrap();
                }
                tx.write_str(" rf=0\n").unwrap();
            }
            #[cfg(feature = "mac-lab")]
            b"SLOSM" => bridge.start(now()),
            #[cfg(feature = "usb-lab")]
            b"SLOSQ" if pause.start() => continue,
            #[cfg(feature = "clock-lab")]
            b"SLOSC" => sending = Some(0),
            #[cfg(feature = "sense-lab")]
            b"SLOSR" => sending = Some(0),
            #[cfg(feature = "handoff-lab")]
            b"SLOSF" if suffix.take() => sending = Some(48),
            #[cfg(feature = "path-lab")]
            b"SLOSP" => sending = Some(0),
            #[cfg(all(
                feature = "dump-lab",
                not(any(feature = "clock-lab", feature = "path-lab", feature = "sense-lab"))
            ))]
            b"SLOSD" => sending = Some(0),
            b"SLOS?" => {
                let _ = writeln!(tx, "SLOS C6 {} {MODE} 1000 rf=0", env!("CARGO_PKG_VERSION"));
            }
            b"SLOS!" => {
                let (seq, digest, peak, jitter, failed) = stats();
                if failed {
                    continue;
                }
                let _ = writeln!(
                    tx,
                    "STAT {seq} {digest} {peak} {jitter} {blocks} {fed} rf=0"
                );
            }
            b"SLOS+" => {
                pending = true;
                continue;
            }
            _ => {
                tx.append(b"DENY\n");
                continue;
            }
        }
    }
}

#[cfg(feature = "handoff-lab")]
struct Suffix {
    start: u64,
    passes: u8,
    active: bool,
    valid: bool,
}
#[cfg(feature = "handoff-lab")]
impl Suffix {
    fn new(start: u64, rows: &mut [[u32; 17]; 176]) -> Self {
        let valid = rows[..8].iter().all(|r| r[15] == 0)
            && rows[8..16]
                .iter()
                .chain(&rows[24..30])
                .all(|r| r[16] == 0 && r[10] == r[11]);
        if !valid {
            rows[48..].fill([0; 17]);
        }
        Self {
            start,
            passes: 0,
            active: false,
            valid,
        }
    }
    fn expire(&mut self, t: u64, rows: &mut [[u32; 17]; 176]) -> bool {
        if self.valid && t - self.start >= 20_000_000 {
            rows[48..].fill([0; 17]);
            self.valid = false;
            return core::mem::take(&mut self.active);
        }
        false
    }
    fn sent(&mut self, index: usize, rows: &mut [[u32; 17]; 176]) {
        if index == 47 {
            self.passes = self.passes.saturating_add(1);
        }
        if index >= 48 {
            rows[index].fill(0);
        }
        if index == 175 {
            self.valid = false;
            self.active = false;
        }
    }
    fn take(&mut self) -> bool {
        if self.valid && !self.active && self.passes >= 2 {
            self.active = true;
            true
        } else {
            false
        }
    }
}
