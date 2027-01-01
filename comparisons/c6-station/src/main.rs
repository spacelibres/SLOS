//! One-shot, isolated WPA2 station reference. The USB peer supplies all
//! credentials at runtime. Never print credentials, addresses or frames.
#![no_std]
#![no_main]
mod lease;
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

fn wait<F: Future>(task: F, seconds: u64) -> Option<F::Output> {
    let mut task = core::pin::pin!(task);
    let mut cx = Context::from_waker(Waker::noop());
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        if let Poll::Ready(value) = task.as_mut().poll(&mut cx) {
            return Some(value);
        }
        esp_hal::delay::Delay::new().delay_millis(1);
    }
    None
}

fn measure(
    wifi: &mut WifiController<'_>,
    usb: &mut Console,
    name: &str,
    password: &str,
) -> Result<(), u8> {
    use esp_radio::wifi::{
        AuthenticationMethod as Auth, AuthenticationMethodConfig, Ssid, sta::StationConfig,
    };
    let ssid = Ssid::try_from(name).map_err(|_| 1)?;
    let scan = ScanConfig::default()
        .with_channel(6)
        .with_scan_type(ScanTypeConfig::Passive(Duration::from_millis(650)));
    let aps = wait(wifi.scan_async(&scan), 5).ok_or(2)?.map_err(|_| 3)?;
    let matches = aps.iter().filter(|ap| {
        ap.channel == 6
            && ap.ssid == ssid
            && matches!(
                ap.auth_method,
                Some(Auth::Wpa2Personal | Auth::WpaWpa2Personal)
            )
    });
    let count = matches.clone().count();
    let ap = matches.max_by_key(|ap| ap.signal_strength).ok_or(4)?;
    writeln!(usb, "SCAN 6 {count} {}", ap.signal_strength).unwrap();
    usb.end();
    let sta = StationConfig::default()
        .with_ssid(ssid)
        .with_bssid(ap.bssid)
        .with_channel(6)
        .with_authentication(AuthenticationMethodConfig::Wpa2Personal(
            password.try_into().map_err(|_| 5)?,
        ));
    wifi.set_config(&esp_radio::wifi::Config::Station(sta))
        .map_err(|_| 6)?;
    let info = wait(wifi.connect_async(), 20).ok_or(7)?.map_err(|_| 8)?;
    if !wifi.is_connected()
        || info.channel != 6
        || info.ssid != ssid
        || info.bssid != ap.bssid
        || info.authmode != Auth::Wpa2Personal
    {
        return Err(9);
    }
    writeln!(usb, "WPA2 6 1").unwrap();
    usb.end();
    let prefix = lease::acquire(wifi).ok_or(10)?;
    if !wifi.is_connected() {
        return Err(11);
    }
    writeln!(usb, "DHCP 4 {prefix} 1").unwrap();
    usb.end();
    Ok(())
}

fn read(usb: &mut Console, buf: &mut [u8]) -> bool {
    let start = Instant::now();
    let mut n = 0;
    while n < buf.len() && start.elapsed() < Duration::from_secs(5) {
        if usb.0.read_ready() {
            n += usb.0.read_buffered(&mut buf[n..]).unwrap_or(0)
        }
    }
    n == buf.len()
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
            let _ = usb.write(b"WAIT LINK48\n");
            let _ = usb.flush();
            beat = Instant::now();
        }
        if usb.read_ready() {
            pos += usb.read_buffered(&mut token[pos..]).unwrap_or(0);
        }
    }

    if &token == b"LINK?" {
        let mut usb = Console(usb);
        writeln!(usb, "READY LINK48").unwrap();
        usb.end();
        let mut len = [0u8; 2];
        let mut buf = [0u8; 95];
        if read(&mut usb, &mut len)
            && (1..=32).contains(&len[0])
            && (8..=63).contains(&len[1])
            && read(&mut usb, &mut buf[..(len[0] + len[1]) as usize])
        {
            let (name, key) = buf[..(len[0] + len[1]) as usize].split_at(len[0] as usize);
            let _enable = Output::new(p.GPIO3, Level::Low, OutputConfig::default());
            esp_hal::delay::Delay::new().delay_millis(100);
            let _onboard = Output::new(p.GPIO14, Level::Low, OutputConfig::default());
            esp_hal::delay::Delay::new().delay_millis(1);
            esp_alloc::heap_allocator!(size:96*1024);
            esp_rtos::start(TimerGroup::new(p.TIMG0).timer0);

            let result = match WifiController::new(p.WIFI, Default::default()) {
                Ok(mut wifi) => {
                    let result = measure(
                        &mut wifi,
                        &mut usb,
                        core::str::from_utf8(name).unwrap(),
                        core::str::from_utf8(key).unwrap(),
                    );
                    if wifi.is_connected() {
                        if let Some(Ok(_)) = wait(wifi.disconnect_async(), 4) {
                            result.and_then(|()| if wifi.is_connected() { Err(12) } else { Ok(()) })
                        } else {
                            Err(13)
                        }
                    } else {
                        result.and(Err(14))
                    }
                }
                Err(_) => Err(15),
            };
            buf.fill(0);
            match result {
                Ok(()) => writeln!(usb, "END LINK48").unwrap(),
                Err(code) => writeln!(usb, "FAIL {code}").unwrap(),
            }
            usb.end();
        }
    }
    loop {
        core::hint::spin_loop()
    }
}
