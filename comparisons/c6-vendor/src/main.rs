//! Isolated vendor reference. No SLOS dependencies. Hardware use requires
//! separate consent because PHY initialization may radiate calibration tones.
#![no_std]
#![no_main]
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

fn measure(mut wifi: WifiController<'_>) -> Option<u8> {
    let scan = ScanConfig::default()
        .with_channel(6)
        .with_scan_type(ScanTypeConfig::Passive(Duration::from_millis(250)));
    let mut task = core::pin::pin!(wifi.scan_async(&scan));
    let mut cx = Context::from_waker(Waker::noop());
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Poll::Ready(result) = task.as_mut().poll(&mut cx) {
            let aps = result.ok()?;
            return u8::try_from(aps.iter().filter(|a| a.channel == 6).count()).ok();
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
    while pos < token.len() {
        if usb.read_ready() {
            pos += usb.read_buffered(&mut token[pos..]).unwrap_or(0);
        }
    }
    // One local request per boot. Nothing supplied over USB configures the radio.
    if &token == b"REF6?" {
        let _enable = Output::new(p.GPIO3, Level::Low, OutputConfig::default());
        esp_hal::delay::Delay::new().delay_millis(100);
        let _onboard = Output::new(p.GPIO14, Level::Low, OutputConfig::default());
        esp_hal::delay::Delay::new().delay_millis(1);
        esp_alloc::heap_allocator!(size:96*1024);
        esp_rtos::start(TimerGroup::new(p.TIMG0).timer0);
        let count = WifiController::new(p.WIFI, Default::default())
            .ok()
            .and_then(measure);
        // Three decimal digits or ERR. Never emit station or network identifiers.
        let mut report = *b"REF ch=6 ms=250 aps=ERR\n";
        if let Some(n) = count {
            report[20..23].copy_from_slice(&[b'0' + n / 100, b'0' + n / 10 % 10, b'0' + n % 10]);
        }
        let mut sent = 0;
        while sent < report.len() {
            match usb.write(&report[sent..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => sent += n,
            }
        }
        let _ = usb.flush();
    }
    loop {
        core::hint::spin_loop()
    }
}
