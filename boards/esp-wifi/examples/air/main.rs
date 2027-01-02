//! SLOS D0 over the vendor-backed GP Ethernet driver. USB supplies all
//! credentials at runtime. Never print credentials, addresses or frames.
#![no_std]
#![no_main]
#[cfg(feature = "sta")]
mod acquire;
#[cfg(feature = "direct")]
mod direct;
#[cfg(feature = "sta")]
mod lease;
#[cfg(not(feature = "station"))]
mod link;
#[cfg(feature = "direct")]
#[path = "station/net.rs"]
mod net;
#[cfg(all(feature = "station", not(feature = "direct")))]
mod station;
#[cfg(feature = "direct")]
use direct::measure;
#[cfg(all(feature = "station", feature = "sta", not(feature = "direct")))]
use station::measure;
#[cfg(feature = "station")]
extern crate alloc;
#[cfg(feature = "direct")]
use slos_gp::direct::{BLOCKS, PERIOD_US};
#[cfg(all(feature = "station", feature = "sta", not(feature = "direct")))]
use slos_gp::station::{BLOCKS, PERIOD_US};
#[cfg(not(feature = "station"))]
const BLOCKS: u32 = 32;
#[cfg(not(feature = "station"))]
const PERIOD_US: u32 = 5000;
use core::fmt::Write;
#[cfg(feature = "sta")]
use core::{
    future::Future,
    task::{Context, Poll, Waker},
};
#[cfg(feature = "sta")]
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::{
    clock::CpuClock,
    time::{Duration, Instant},
    timer::timg::TimerGroup,
    usb::usb_serial_jtag::{Config, UsbSerialJtag},
};
use esp_radio::wifi::WifiController;
#[cfg(feature = "sta")]
use esp_radio::wifi::scan::{ScanConfig, ScanTypeConfig};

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

#[cfg(feature = "sta")]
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

#[cfg(feature = "ap")]
fn measure(
    wifi: &mut WifiController<'_>,
    usb: &mut Console,
    name: &str,
    password: &str,
    #[cfg(feature = "sta")] hw: acquire::Hardware,
) -> Result<(), u8> {
    use esp_radio::wifi::{AuthenticationMethodConfig, ap::AccessPointConfig};
    let ap = AccessPointConfig::default()
        .with_ssid(name.try_into().map_err(|_| 1)?)
        .with_channel(6)
        .with_max_connections(1)
        .with_authentication(AuthenticationMethodConfig::Wpa2Personal(
            password.try_into().map_err(|_| 5)?,
        ));
    wifi.set_config(&esp_radio::wifi::Config::AccessPoint(ap))
        .map_err(|_| 6)?;
    writeln!(usb, "AP UP 6").unwrap();
    usb.end();
    #[cfg(feature = "station")]
    return station::serve(wifi, usb);
    #[cfg(not(feature = "station"))]
    link::serve(wifi, usb)
}

#[cfg(feature = "sta")]
#[cfg(not(feature = "station"))]
fn measure(
    wifi: &mut WifiController<'_>,
    usb: &mut Console,
    name: &str,
    password: &str,
    #[cfg(feature = "sta")] hw: acquire::Hardware,
) -> Result<(), u8> {
    let (interface, bssid, _) = associate(wifi, usb, name, password)?;
    let mut port = slos_esp_wifi::Port::station(wifi, interface);
    link::exchange(&mut port, bssid, hw, usb)?;
    if !wifi.is_connected() {
        return Err(16);
    }
    Ok(())
}

#[cfg(feature = "sta")]
fn associate(
    wifi: &mut WifiController<'_>,
    usb: &mut Console,
    name: &str,
    password: &str,
) -> Result<(esp_radio::wifi::Interface, [u8; 6], smoltcp::wire::Ipv4Cidr), u8> {
    use esp_radio::wifi::{
        AuthenticationMethod as Auth, AuthenticationMethodConfig, Ssid, sta::StationConfig,
    };
    let ssid = Ssid::try_from(name).map_err(|_| 1)?;
    #[cfg(feature = "direct")]
    let scan =
        ScanConfig::default().with_scan_type(ScanTypeConfig::Passive(Duration::from_millis(160)));
    #[cfg(not(feature = "direct"))]
    let scan = ScanConfig::default()
        .with_channel(6)
        .with_scan_type(ScanTypeConfig::Passive(Duration::from_millis(650)));
    let aps = wait(wifi.scan_async(&scan), 5).ok_or(2)?.map_err(|_| 3)?;
    let matches = aps.iter().filter(|ap| {
        (cfg!(feature = "direct") || ap.channel == 6)
            && ap.ssid == ssid
            && matches!(
                ap.auth_method,
                Some(Auth::Wpa2Personal | Auth::WpaWpa2Personal)
            )
    });
    let count = matches.clone().count();
    let ap = matches.max_by_key(|ap| ap.signal_strength).ok_or(4)?;
    writeln!(usb, "SCAN {} {count} {}", ap.channel, ap.signal_strength).unwrap();
    usb.end();
    let sta = StationConfig::default()
        .with_ssid(ssid)
        .with_bssid(ap.bssid)
        .with_channel(ap.channel)
        .with_authentication(AuthenticationMethodConfig::Wpa2Personal(
            password.try_into().map_err(|_| 5)?,
        ));
    wifi.set_config(&esp_radio::wifi::Config::Station(sta))
        .map_err(|_| 6)?;
    let info = wait(wifi.connect_async(), 20).ok_or(7)?.map_err(|_| 8)?;
    if !wifi.is_connected()
        || info.channel != ap.channel
        || info.ssid != ssid
        || info.bssid != ap.bssid
        || info.authmode != Auth::Wpa2Personal
    {
        return Err(9);
    }
    writeln!(usb, "WPA2 {} 1", ap.channel).unwrap();
    usb.end();
    let (address, interface) = lease::acquire(wifi).ok_or(10)?;
    if !wifi.is_connected() {
        return Err(11);
    }
    writeln!(usb, "DHCP 4 {} 1", address.prefix_len()).unwrap();
    usb.end();
    Ok((interface, ap.bssid, address))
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
    #[cfg(feature = "ap")]
    let mut usb = UsbSerialJtag::new(p.USB_DEVICE, p.GPIO20, p.GPIO19, Config::default()).unwrap();
    #[cfg(feature = "sta")]
    let mut usb = UsbSerialJtag::new(p.USB_DEVICE, p.GPIO13, p.GPIO12, Config::default()).unwrap();
    #[cfg(feature = "ap")]
    let role = if cfg!(feature = "station") {
        "AP79"
    } else {
        "AP78"
    };
    #[cfg(feature = "sta")]
    let role = if cfg!(feature = "direct") {
        "ST80"
    } else if cfg!(feature = "station") {
        "ST79"
    } else {
        "ST78"
    };
    let mut token = [0; 5];
    let mut pos = 0;
    let mut beat = Instant::now();
    while pos < token.len() {
        if beat.elapsed() > Duration::from_millis(250) {
            let _ = usb.write(b"WAIT ");
            let _ = usb.write(role.as_bytes());
            let _ = usb.write(b"\n");
            let _ = usb.flush();
            beat = Instant::now();
        }
        if usb.read_ready() {
            pos += usb.read_buffered(&mut token[pos..]).unwrap_or(0);
        }
    }

    if &token[..4] == role.as_bytes() && token[4] == b'?' {
        let mut usb = Console(usb);
        writeln!(usb, "READY {role}").unwrap();
        usb.end();
        let mut len = [0u8; 2];
        let mut buf = [0u8; 95];
        if read(&mut usb, &mut len)
            && if cfg!(feature = "direct") {
                (1..=32).contains(&len[0]) && (8..=63).contains(&len[1])
            } else {
                len == [18, 32]
            }
            && read(&mut usb, &mut buf[..usize::from(len[0] + len[1])])
            && core::str::from_utf8(&buf[..usize::from(len[0])]).is_ok()
            && buf[usize::from(len[0])..usize::from(len[0] + len[1])]
                .iter()
                .all(|b| (32..=126).contains(b))
            && (cfg!(feature = "direct") || buf[..50].iter().all(u8::is_ascii_alphanumeric))
        {
            let (name, key) = buf[..(len[0] + len[1]) as usize].split_at(len[0] as usize);
            #[cfg(feature = "sta")]
            let _enable = Output::new(p.GPIO3, Level::Low, OutputConfig::default());
            esp_hal::delay::Delay::new().delay_millis(100);
            #[cfg(feature = "sta")]
            let _onboard = Output::new(p.GPIO14, Level::Low, OutputConfig::default());
            esp_hal::delay::Delay::new().delay_millis(1);
            esp_alloc::heap_allocator!(size:96*1024);
            esp_rtos::start(TimerGroup::new(p.TIMG0).timer0);

            let result = match WifiController::new(p.WIFI, Default::default()) {
                Ok(mut wifi) => {
                    let result = measure(
                        &mut wifi,
                        &mut usb,
                        core::str::from_utf8(name).unwrap_or_default(),
                        core::str::from_utf8(key).unwrap(),
                        #[cfg(feature = "sta")]
                        acquire::Hardware(p.ADC1, p.GPIO0, p.TIMG1),
                    );
                    #[cfg(feature = "ap")]
                    {
                        result
                    }
                    #[cfg(feature = "sta")]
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
                Ok(()) => writeln!(usb, "END {role}").unwrap(),
                Err(code) => writeln!(usb, "FAIL {code}").unwrap(),
            }
            usb.end();
        }
    }
    loop {
        core::hint::spin_loop()
    }
}
