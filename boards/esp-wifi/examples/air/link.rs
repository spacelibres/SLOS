use super::{BLOCKS, Console, PERIOD_US};
use core::fmt::Write;
use esp_hal::time::{Duration, Instant};
use slos_esp_wifi::{Error, Ethernet, Port};
use slos_gp::radio::Packet;
use slos_ipc::stream::{COUNT, Format};
use slos_pair_reference::{SIZE, Session};

fn valid(p: &Packet) -> bool {
    let b = &p.block;
    p.sequence < BLOCKS
        && b.format == Format::Adc12
        && b.first == 1 + u64::from(p.sequence) * COUNT as u64
        && b.gaps == 0
        && b.dropped_blocks == 0
        && b.period_ns == PERIOD_US * 1000
}
fn submit(dev: &mut Port<'_, '_>, bytes: &[u8]) -> Result<(), u8> {
    let begin = Instant::now();
    loop {
        match dev.send(bytes) {
            Ok(()) => return Ok(()),
            Err(Error::Busy) if begin.elapsed() < Duration::from_millis(100) => {
                esp_hal::delay::Delay::new().delay_millis(1)
            }
            _ => return Err(30),
        }
    }
}
fn report(usb: &mut Console, dev: &Port<'_, '_>, blocks: u32) {
    let s = dev.stats();
    writeln!(
        usb,
        "AIR {blocks} {} {} {} {} {}",
        blocks * COUNT as u32,
        s.received,
        s.submitted,
        s.busy,
        s.rejected
    )
    .unwrap();
    usb.end();
}

#[cfg(feature = "ap")]
pub fn serve(wifi: &esp_radio::wifi::WifiController<'_>, usb: &mut Console) -> Result<(), u8> {
    let mut dev = Port::access_point(wifi);
    let ap = dev.address();
    let mut server = slos_pair_reference::Server::default();
    let mut rx = slos_gp::radio::Receiver::default();
    let mut input = [0; 1514];
    let mut out = [0; SIZE];
    let mut done = None;
    let mut last_time = 0;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(100) {
        if let Some(n) = dev.receive(&mut input).map_err(|_| 31)? {
            let data = &input[..n];
            let leased = server.leased();
            if rx.count() == 0
                && let Some(len) = server.respond(ap, data, &mut out)
            {
                submit(&mut dev, &out[..len])?;
                if !leased && server.leased() {
                    writeln!(usb, "AP LEASE 1").unwrap();
                    usb.end();
                }
            } else if let Some(sta) = server.peer() {
                let peer = Session { sta, ap, nonce: 0 };
                if let Some(body) = peer.payload(false, data)
                    && let Some(p) = Packet::decode(body)
                    && valid(&p)
                    && let Some((ack, fresh)) = rx.accept(body)
                {
                    if fresh {
                        if p.block.start_us <= last_time {
                            return Err(32);
                        }
                        last_time = p.block.start_us;
                    }
                    let len = peer.datagram(true, &ack.encode(), &mut out).ok_or(33)?;
                    submit(&mut dev, &out[..len])?;
                    if rx.count() == BLOCKS && done.is_none() {
                        done = Some(Instant::now());
                    }
                }
            }
        }
        if done.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            report(usb, &dev, rx.count());
            return Ok(());
        }
        esp_hal::delay::Delay::new().delay_millis(1);
    }
    Err(17)
}

#[cfg(feature = "sta")]
pub fn exchange(
    dev: &mut Port<'_, '_>,
    ap: [u8; 6],
    hw: super::acquire::Hardware,
    usb: &mut Console,
) -> Result<(), u8> {
    let nonce = esp_hal::rng::Rng::new().random();
    let peer = Session {
        sta: dev.address(),
        ap,
        nonce,
    };
    let mut source = super::acquire::start(hw);
    let result = (|| {
        let mut input = [0; 1514];
        let mut out = [0; SIZE];
        let mut seq = 0;
        let mut pending: Option<Packet> = None;
        let mut sent: Option<Instant> = None;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(24) {
            if pending.is_none()
                && let Some(block) = source.pop().map_err(|_| 34)?
            {
                let p = Packet {
                    session: nonce,
                    sequence: seq,
                    reply: false,
                    block,
                };
                if !valid(&p) {
                    return Err(35);
                }
                pending = Some(p);
            }
            if let Some(p) = pending
                && sent.is_none_or(|t| t.elapsed() >= Duration::from_millis(100))
            {
                let len = peer.datagram(false, &p.encode(), &mut out).ok_or(36)?;
                submit(dev, &out[..len])?;
                sent = Some(Instant::now());
            }
            if let Some(n) = dev.receive(&mut input).map_err(|_| 37)?
                && let Some(body) = peer.payload(true, &input[..n])
                && pending.is_some_and(|p| p.acknowledged(body))
            {
                seq += 1;
                pending = None;
                sent = None;
                if seq == BLOCKS {
                    return Ok(());
                }
            }
            esp_hal::delay::Delay::new().delay_millis(1);
        }
        Err(18)
    })();
    let complete = super::acquire::stop();
    result?;
    if !complete {
        return Err(38);
    }
    report(usb, dev, BLOCKS);
    Ok(())
}
