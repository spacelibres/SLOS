//! Isolated vendor reference. No SLOS dependencies. Hardware use requires
//! separate consent because PHY initialization may radiate calibration tones.
#![no_std]
#![no_main]
#[path = "../../../boards/xiao-c6/src/port/wifi/snapshot.rs"]
mod snapshot;
use core::fmt::Write;
use core::{
    future::Future,
    task::{Context, Poll, Waker},
};
use esp_hal::{
    clock::CpuClock,
    gpio::{Level, Output, OutputConfig},
    time::{Duration, Instant},
    timer::timg::TimerGroup,
    usb::usb_serial_jtag::{Config, UsbSerialJtag},
};
use esp_radio::wifi::{
    WifiController,
    scan::{ScanConfig, ScanTypeConfig},
};

esp_bootloader_esp_idf::esp_app_desc!();

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}

struct Console(UsbSerialJtag<'static, esp_hal::Blocking>);
impl Write for Console {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let mut bytes = s.as_bytes();
        while !bytes.is_empty() {
            match self.0.write(bytes) {
                Ok(0) | Err(_) => return Err(core::fmt::Error),
                Ok(n) => bytes = &bytes[n..],
            }
        }
        Ok(())
    }
}
impl Console {
    fn end(&mut self) {
        self.0.flush().unwrap();
    }
}
fn measure(wifi: &mut WifiController<'_>, usb: &mut Console, round: usize) -> Option<()> {
    let mut rows = [[0u32; snapshot::WIDTH]; 3];
    let mut next = 0;
    let scan = ScanConfig::default()
        .with_channel(6)
        .with_scan_type(ScanTypeConfig::Passive(Duration::from_millis(250)));
    let mut task = core::pin::pin!(wifi.scan_async(&scan));
    let mut cx = Context::from_waker(Waker::noop());
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Poll::Ready(result) = task.as_mut().poll(&mut cx) {
            let aps = result.ok()?;
            let elapsed = start.elapsed().as_micros();
            let count = aps.iter().filter(|a| a.channel == 6).count();
            for (j, row) in rows.into_iter().enumerate() {
                write!(usb, "OBS {round} {j}").ok()?;
                for v in row {
                    write!(usb, " {v}").ok()?
                }
                writeln!(usb).ok()?;
            }
            writeln!(usb, "SCAN {round} 6 250 {elapsed} {count}").ok()?;
            usb.end();
            return Some(());
        }
        let us = start.elapsed().as_micros() as u32;
        if next < 3 && us >= [50000, 125000, 200000][next] {
            rows[next] = snapshot::sample(us);
            next += 1;
        }
        esp_hal::delay::Delay::new().delay_millis(1);
    }
    None
}

#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let mut usb = UsbSerialJtag::new(p.USB_DEVICE, p.GPIO13, p.GPIO12, Config::default()).unwrap();
    let mut token = [0; 5];
    let mut pos = 0;
    let mut beat = Instant::now();
    while pos < token.len() {
        if beat.elapsed() > Duration::from_millis(250) {
            let _ = usb.write(b"WAIT REF38\n");
            let _ = usb.flush();
            beat = Instant::now();
        }
        if usb.read_ready() {
            pos += usb.read_buffered(&mut token[pos..]).unwrap_or(0);
        }
    }
    // One local request per boot. Nothing supplied over USB configures the radio.
    if &token == b"REF6?" {
        let mut usb = Console(usb);
        writeln!(usb, "REF {} passive", env!("CARGO_PKG_VERSION")).unwrap();
        usb.end();
        let _enable = Output::new(p.GPIO3, Level::Low, OutputConfig::default());
        esp_hal::delay::Delay::new().delay_millis(100);
        let _onboard = Output::new(p.GPIO14, Level::Low, OutputConfig::default());
        esp_hal::delay::Delay::new().delay_millis(1);
        esp_alloc::heap_allocator!(size:96*1024);
        esp_rtos::start(TimerGroup::new(p.TIMG0).timer0);
        writeln!(usb, "START RTOS").unwrap();
        usb.end();
        match WifiController::new(p.WIFI, Default::default()) {
            Ok(mut wifi) => {
                writeln!(usb, "START SCAN").unwrap();
                usb.end();
                if measure(&mut wifi, &mut usb, 1).is_some()
                    && measure(&mut wifi, &mut usb, 2).is_some()
                {
                    writeln!(usb, "END REF").unwrap();
                } else {
                    writeln!(usb, "ERR scan").unwrap();
                }
            }
            Err(_) => writeln!(usb, "ERR init").unwrap(),
        }
        usb.end();
    }
    loop {
        core::hint::spin_loop()
    }
}
