//! Passive, single-channel reference. No association or application TX.
#![no_std]
#![no_main]
#[cfg(feature = "analog-lab")]
#[path = "../../../boards/xiao-c6/src/port/wifi/analog.rs"]
mod analog;
#[path = "../../../rt/src/beacon.rs"]
mod beacon;
#[cfg(feature = "counter-lab")]
#[path = "../../../boards/xiao-c6/src/port/wifi/counters.rs"]
mod counters;
#[cfg(all(feature = "digital-lab", not(feature = "pbus-lab")))]
#[path = "../../../boards/xiao-c6/src/port/wifi/digital.rs"]
mod digital;
#[cfg(feature = "pbus-lab")]
#[path = "../../../boards/xiao-c6/src/port/wifi/pbus.rs"]
mod digital;
#[cfg(feature = "digital-lab")]
const WIDTH: usize = if cfg!(feature = "pbus-lab") { 12 } else { 9 };
#[path = "../../../boards/xiao-c6/src/port/wifi/snapshot.rs"]
mod snapshot;
#[cfg(feature = "digital-lab")]
const LABEL: &str = if cfg!(feature = "pbus-lab") {
    "REF69"
} else {
    "REF66"
};
#[cfg(all(feature = "analog-lab", not(feature = "digital-lab")))]
const LABEL: &str = "REF61";
#[cfg(all(feature = "counter-lab", not(feature = "analog-lab")))]
const LABEL: &str = "REF58";
#[cfg(not(feature = "counter-lab"))]
const LABEL: &str = "REF50";
use core::fmt::Write;
use core::sync::atomic::{AtomicU8, AtomicU32, Ordering::SeqCst};
use esp_hal::{
    clock::CpuClock,
    gpio::{Level, Output, OutputConfig},
    time::{Duration, Instant},
    timer::timg::TimerGroup,
    usb::usb_serial_jtag::{Config, UsbSerialJtag},
};
use esp_radio::wifi::{SecondaryChannel, WifiController, sniffer::PromiscuousPkt};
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

static NAME: [AtomicU8; 32] = [const { AtomicU8::new(0) }; 32];
static N: AtomicU8 = AtomicU8::new(0);
static MATCHES: AtomicU32 = AtomicU32::new(0);
static MIN: AtomicU32 = AtomicU32::new(u32::MAX);
static MAX: AtomicU32 = AtomicU32::new(0);
static ESTIMATE: AtomicU32 = AtomicU32::new(0);
static BUCKETS: [AtomicU32; 16] = [const { AtomicU32::new(0) }; 16];
static INTERFACES: AtomicU32 = AtomicU32::new(0);

// A fixed prefix of matched callbacks. Never copy the frame or print in RX.
#[cfg(feature = "digital-lab")]
static NEXT: AtomicU32 = AtomicU32::new(0);
#[cfg(feature = "digital-lab")]
static RECORDS: [[AtomicU32; WIDTH]; 32] =
    [const { [const { AtomicU32::new(u32::MAX) }; WIDTH] }; 32];

#[cfg(feature = "digital-lab")]
fn report(usb: &mut Console, tag: &str, i: usize, values: [u32; WIDTH]) {
    write!(usb, "{tag} {i}").unwrap();
    for x in values {
        write!(usb, " {x}").unwrap();
    }
    writeln!(usb).unwrap();
}

fn receive(packet: PromiscuousPkt<'_>) {
    let meta = packet.rx_cntl;
    if meta.rx_state != 0
        || meta.channel != 6
        || packet.data.first() != Some(&0x80)
        || packet.len != packet.data.len()
        || meta.sig_len as usize != packet.len + 4
    {
        return;
    }
    let n = N.load(SeqCst) as usize;
    let target = NAME.each_ref().map(|x| x.load(SeqCst));
    if n == 0 || !beacon::matches(packet.data, &target[..n]) {
        return;
    }
    #[cfg(feature = "digital-lab")]
    if let Some(row) = RECORDS.get(NEXT.fetch_add(1, SeqCst) as usize) {
        for (cell, value) in row.iter().zip(digital::sample()) {
            cell.store(value, SeqCst);
        }
    }
    MIN.fetch_min(meta.sig_len, SeqCst);
    MAX.fetch_max(meta.sig_len, SeqCst);
    ESTIMATE.fetch_add(u32::from(meta.rx_channel_estimate_info_vld != 0), SeqCst);
    let set = meta.rxmatch0 | (meta.rxmatch1 << 1) | (meta.rxmatch2 << 2) | (meta.rxmatch3 << 3);
    BUCKETS[set as usize].fetch_add(1, SeqCst);
    INTERFACES.fetch_or(set, SeqCst);
    MATCHES.fetch_add(1, SeqCst);
}

// Keep the legacy projections separate from the passive filter.
fn checkpoint(stage: usize, usb: &mut Console) {
    let row = snapshot::sample(0);
    let policy = if row[10] == 1 {
        [0xd8, 0xdc, 0xe0].map(|off| {
            // SAFETY: aligned MAC controls with the C6 Wi-Fi clock group active.
            unsafe {
                core::ptr::without_provenance::<u32>(0x600a4000 + off).read_volatile() & 0x452
            }
        })
    } else {
        [0; 3]
    };
    write!(usb, "CHECK {stage}").unwrap();
    for value in row[1..].iter().chain(policy.iter()) {
        write!(usb, " {value}").unwrap();
    }
    writeln!(usb).unwrap();
    assert_eq!(row[10], 1);
    // SAFETY: read-only, aligned RX fields, clocks verified by snapshot.
    let (filter, ctrl) = unsafe {
        (
            core::ptr::without_provenance::<u32>(0x600a40e4).read_volatile() & 0x2038f,
            core::ptr::without_provenance::<u32>(0x600a4c40).read_volatile() & 4,
        )
    };
    writeln!(usb, "FILTER {stage} {filter} {ctrl}").unwrap();
    usb.end();
}

/// Provide adjacent reads under the same masks as the Rust-only driver.
/// Count target callbacks on both sides. Do not infer per-frame causality.
#[cfg(feature = "counter-lab")]
fn counters_at(i: usize, usb: &mut Console) {
    let before = MATCHES.load(SeqCst);
    let state = snapshot::sample(0);
    assert_eq!(state[10], 1);
    let (control, values) = counters::project(|offset| {
        // SAFETY: fixed, aligned, read-only MAC statistics. The same clock
        // guards and projections are used on the independent SLOS board.
        unsafe { core::ptr::without_provenance::<u32>(0x600a4000 + offset).read_volatile() }
    });
    #[cfg(feature = "analog-lab")]
    let paired = analog::sample();
    #[cfg(feature = "digital-lab")]
    let inputs = digital::sample();
    let after = MATCHES.load(SeqCst);
    write!(
        usb,
        "COUNT {i} {before} {after} {control} {} {} {}",
        state[1], state[7], state[8]
    )
    .unwrap();
    for v in values {
        write!(usb, " {v}").unwrap();
    }
    writeln!(usb).unwrap();
    #[cfg(feature = "analog-lab")]
    {
        write!(usb, "ANALOG {i}").unwrap();
        for v in paired {
            write!(usb, " {v}").unwrap();
        }
        writeln!(usb).unwrap();
    }
    #[cfg(feature = "digital-lab")]
    report(
        usb,
        if cfg!(feature = "pbus-lab") {
            "PBUS"
        } else {
            "INPUT"
        },
        i,
        inputs,
    );
    usb.end();
}

fn measure(wifi: &mut WifiController<'_>, usb: &mut Console) -> Result<(), u8> {
    checkpoint(0, usb);
    let mut listener = wifi.sniffer();
    listener.set_receive_cb(receive);
    wifi.set_channel(6, SecondaryChannel::None).map_err(|_| 1)?;
    if wifi.channel().map_err(|_| 2)?.0 != 6 || wifi.is_connected() {
        return Err(3);
    }
    checkpoint(1, usb);
    #[cfg(feature = "counter-lab")]
    counters_at(0, usb);
    listener.set_promiscuous_mode(true).map_err(|_| 4)?;
    let delay = esp_hal::delay::Delay::new();
    delay.delay_millis(50);
    checkpoint(2, usb);
    #[cfg(feature = "counter-lab")]
    counters_at(1, usb);
    delay.delay_millis(200);
    checkpoint(3, usb);
    #[cfg(feature = "counter-lab")]
    counters_at(2, usb);
    delay.delay_millis(1250);
    #[cfg(feature = "counter-lab")]
    counters_at(3, usb);
    listener.set_promiscuous_mode(false).map_err(|_| 5)?;
    delay.delay_millis(50);
    if wifi.channel().map_err(|_| 6)?.0 != 6 || wifi.is_connected() {
        return Err(7);
    }
    checkpoint(4, usb);
    let count = MATCHES.load(SeqCst);
    let lo = if count > 0 { MIN.load(SeqCst) } else { 0 };
    writeln!(
        usb,
        "TARGET 6 {count} {lo} {} {} {}",
        MAX.load(SeqCst),
        ESTIMATE.load(SeqCst),
        INTERFACES.load(SeqCst)
    )
    .unwrap();
    write!(usb, "IFACE 0").unwrap();
    for bucket in &BUCKETS {
        write!(usb, " {}", bucket.load(SeqCst)).unwrap();
    }
    writeln!(usb).unwrap();
    #[cfg(feature = "digital-lab")]
    {
        if NEXT.load(SeqCst) != count {
            return Err(9);
        }
        for (i, row) in RECORDS.iter().take(count as usize).enumerate() {
            report(
                usb,
                if cfg!(feature = "pbus-lab") {
                    "RXBUS"
                } else {
                    "CALL"
                },
                i,
                row.each_ref().map(|x| x.load(SeqCst)),
            );
        }
    }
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
            let _ = usb.write(if cfg!(feature = "pbus-lab") {
                b"WAIT REF69\n"
            } else if cfg!(feature = "digital-lab") {
                b"WAIT REF66\n"
            } else if cfg!(feature = "analog-lab") {
                b"WAIT REF61\n"
            } else if cfg!(feature = "counter-lab") {
                b"WAIT REF58\n"
            } else {
                b"WAIT REF50\n"
            });
            let _ = usb.flush();
            beat = Instant::now();
        }
        if usb.read_ready() {
            pos += usb.read_buffered(&mut token[pos..]).unwrap_or(0);
        }
    }

    if &token == b"REFB?" {
        let mut usb = Console(usb);
        writeln!(usb, "READY {LABEL}").unwrap();
        usb.end();

        let mut packet = [0; 33];
        if read(&mut usb, &mut packet)
            && (1..=32).contains(&packet[0])
            && packet[1..=packet[0] as usize].iter().any(|&x| x != 0)
            && packet[packet[0] as usize + 1..].iter().all(|&x| x == 0)
        {
            for (v, &byte) in NAME.iter().zip(&packet[1..]) {
                v.store(byte, SeqCst)
            }
            N.store(packet[0], SeqCst);
            packet.fill(0);
            let _enable = Output::new(p.GPIO3, Level::Low, OutputConfig::default());
            esp_hal::delay::Delay::new().delay_millis(100);
            let _onboard = Output::new(p.GPIO14, Level::Low, OutputConfig::default());
            esp_hal::delay::Delay::new().delay_millis(1);
            esp_alloc::heap_allocator!(size:96*1024);
            esp_rtos::start(TimerGroup::new(p.TIMG0).timer0);

            let result = match WifiController::new(p.WIFI, Default::default()) {
                Ok(mut wifi) => measure(&mut wifi, &mut usb),
                Err(_) => Err(8),
            };
            N.store(0, SeqCst);
            for v in &NAME {
                v.store(0, SeqCst)
            }
            match result {
                Ok(()) => writeln!(usb, "END {LABEL}").unwrap(),
                Err(code) => writeln!(usb, "FAIL {code}").unwrap(),
            }
            usb.end();
        }
    }
    loop {
        core::hint::spin_loop()
    }
}
