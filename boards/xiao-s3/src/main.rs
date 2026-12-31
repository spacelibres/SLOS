//! Trusted board composition root. The USB parser never receives an ADC or a transmitter.
#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::{fmt::Write, num::NonZeroU32};
use esp_hal::{
    analog::adc::{Adc, AdcConfig, Attenuation},
    clock::CpuClock,
    system::{Cpu, CpuControl, Stack},
    time::Instant,
    usb::usb_serial_jtag::{Config, UsbSerialJtag},
};
use slos_gp::{Reply, Service};
use slos_ipc::Channel;
use slos_rt::{Event, Executive};
use static_cell::StaticCell;

esp_bootloader_esp_idf::esp_app_desc!();
static STACK: StaticCell<Stack<16384>> = StaticCell::new();
static IPC: StaticCell<Channel> = StaticCell::new();
const PERIOD: NonZeroU32 = NonZeroU32::new(1000).unwrap();

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    halt()
}
fn halt() -> ! {
    loop {
        core::hint::spin_loop()
    }
}
fn now() -> u64 {
    Instant::now().duration_since_epoch().as_micros()
}

#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let gp = Cpu::current();
    if gp != Cpu::ProCpu {
        halt()
    }
    let mut usb = UsbSerialJtag::new(p.USB_DEVICE, p.GPIO20, p.GPIO19, Config::default()).unwrap();
    let mut manager = CpuControl::new(p.CPU_CTRL);
    let (tx, rx) = IPC.init_with(Channel::default).split();
    let _guard = manager
        .start_app_core(STACK.init_with(Stack::new), move || {
            let rt = Cpu::current();
            if rt != Cpu::AppCpu {
                halt()
            }
            let mut cfg = AdcConfig::new();
            let mut d0 = cfg.enable_pin(p.GPIO1, Attenuation::_11dB);
            let mut adc = Adc::new(p.ADC1, cfg).unwrap();
            let mut exec = Executive::new(tx, rt as u8, now(), PERIOD);
            loop {
                if let Event::Halted(_) = exec.poll(now(), || {
                    let start = now();
                    while now().wrapping_sub(start) < 500 {
                        if let Ok(value) = adc.read_oneshot(&mut d0) {
                            return (value <= 4095).then_some(value);
                        }
                    }
                    None
                }) {
                    halt()
                }
            }
        })
        .unwrap();
    let mut gp_service = Service::new(rx, Cpu::AppCpu as u8, 50_000, now(), 100_000);
    let mut buf = [0u8; 64];
    loop {
        gp_service.supervise(now());
        let Ok(n) = usb.read_buffered(&mut buf) else {
            continue;
        };
        for &b in &buf[..n] {
            gp_service.supervise(now());
            let Some(r) = gp_service.dispatch(b, now) else {
                continue;
            };
            let _ = match r {
                Reply::Hello => writeln!(
                    usb,
                    "SLOS {} {} gp={} period={} rf=0",
                    slos_gp::ABI,
                    env!("CARGO_PKG_VERSION"),
                    gp as u8,
                    PERIOD
                ),
                Reply::Data(s) => writeln!(
                    usb,
                    "DATA {} {} {} {} {} {} {}",
                    s.core, s.number, s.start_us, s.adc, s.max_late_us, s.missed, s.dropped
                ),
                Reply::Progress(n) => writeln!(usb, "PROGRESS {n}"),
                Reply::Offline => writeln!(usb, "ERR OFFLINE"),
                Reply::Empty => writeln!(usb, "ERR EMPTY"),
                Reply::Denied => writeln!(usb, "ERR DENIED"),
                Reply::Stale => writeln!(usb, "ERR STALE"),
                Reply::Invalid => writeln!(usb, "ERR INVALID"),
            };
        }
    }
}
