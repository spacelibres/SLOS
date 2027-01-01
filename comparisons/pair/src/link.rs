use core::task::{Context, Waker};
use embassy_net_driver::{Driver, RxToken, TxToken};
use esp_hal::time::{Duration, Instant};
use esp_radio::wifi::Interface;
use slos_pair_reference::{ROUNDS, SIZE};

#[cfg(feature = "ap")]
pub fn serve(usb: &mut super::Console) -> Result<(), u8> {
    use core::fmt::Write;
    let mut dev = Interface::access_point();
    let mac = dev.mac_address();
    let mut server = slos_pair_reference::Server::default();
    let mut out = [0; SIZE];
    let mut cx = Context::from_waker(Waker::noop());
    let start = Instant::now();
    let mut done = None;
    while start.elapsed() < Duration::from_secs(360) {
        if let Some((rx, tx)) = Driver::receive(&mut dev, &mut cx) {
            let was_leased = server.leased();
            if let Some(n) = rx.consume(|frame| server.respond(mac, frame, &mut out)) {
                tx.consume(n, |b| b.copy_from_slice(&out[..n]));
                if !was_leased && server.leased() {
                    writeln!(usb, "AP LEASE 1").unwrap();
                    usb.end();
                }
                if server.count() == ROUNDS && done.is_none() {
                    done = Some(Instant::now())
                }
            }
        }
        if done.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            writeln!(usb, "AP RX {ROUNDS}").unwrap();
            usb.end();
            return Ok(());
        }
        esp_hal::delay::Delay::new().delay_millis(1);
    }
    Err(17)
}

#[cfg(feature = "sta")]
pub fn exchange(dev: &mut Interface, ap: [u8; 6]) -> Result<(), u8> {
    let session = slos_pair_reference::Session {
        sta: dev.mac_address(),
        ap,
        nonce: esp_hal::rng::Rng::new().random(),
    };
    let mut cx = Context::from_waker(Waker::noop());
    let mut out = [0; SIZE];
    let mut seq = 0;
    let start = Instant::now();
    let mut sent: Option<Instant> = None;
    while start.elapsed() < Duration::from_secs(10) {
        if sent.is_none_or(|t| t.elapsed() >= Duration::from_millis(150))
            && let Some(tx) = Driver::transmit(dev, &mut cx)
        {
            let n = session.request(seq, &mut out);
            tx.consume(n, |b| b.copy_from_slice(&out[..n]));
            sent = Some(Instant::now());
        }
        if let Some((rx, _)) = Driver::receive(dev, &mut cx)
            && rx.consume(|data| session.accepts(seq, data))
        {
            seq += 1;
            if seq == ROUNDS {
                return Ok(());
            }
            sent = None;
        }
        esp_hal::delay::Delay::new().delay_millis(1);
    }
    Err(18)
}
