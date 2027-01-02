//! TCP registration, UDP telemetry. Only the receiver can confirm delivery.
mod net;
use super::{Console, Duration, Instant, WifiController};
use core::fmt::Write;
use net::Network;
use slos_esp_wifi::Port;
use slos_gp::{
    radio::Packet,
    station::{BLOCKS, DATA, Register, valid},
};
use slos_pair_reference::{CLIENT, SERVER};
use smoltcp::wire::IpEndpoint;

fn sleep(ms: u32) {
    esp_hal::delay::Delay::new().delay_millis(ms)
}
#[cfg(feature = "ap")]
fn commit(usb: &mut Console, kind: &str, record: &[u8]) -> Result<(), u8> {
    let mut text = [0u8; 376];
    const HEX: &[u8] = b"0123456789abcdef";
    for (b, dst) in record.iter().zip(text.chunks_exact_mut(2)) {
        dst[0] = HEX[(b >> 4) as usize];
        dst[1] = HEX[(b & 15) as usize];
    }
    writeln!(
        usb,
        "{kind} {}",
        core::str::from_utf8(&text[..record.len() * 2]).unwrap()
    )
    .map_err(|_| 43)?;
    usb.end();
    let mut ack = [0];
    if super::read(usb, &mut ack) && ack == [b'+'] {
        Ok(())
    } else {
        Err(44)
    }
}

#[cfg(feature = "ap")]
pub(super) fn serve(wifi: &WifiController<'_>, usb: &mut Console) -> Result<(), u8> {
    use slos_gp::{radio::Receiver, station::CONTROL};
    let mut net = Network::new(Port::access_point(wifi), SERVER);
    let mut rx = Receiver::default();
    let mut active = None;
    let mut reg = [0; 12];
    let mut filled = 0;
    let mut regs = 0u32;
    let mut last = 0;
    let mut done = None;
    let mut retries = 0;
    let mut registered = false;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(540) {
        if !net.tcp().is_open() {
            filled = 0;
            net.tcp().listen(CONTROL).map_err(|_| 45)?;
        }
        net.poll()?;
        let tcp = net.tcp();
        if tcp.can_recv() && filled < reg.len() {
            if tcp.remote_endpoint().map(|ep| ep.addr) != Some(CLIENT.into()) {
                return Err(46);
            }
            filled += tcp.recv_slice(&mut reg[filled..]).map_err(|_| 47)?;
            if filled == reg.len() {
                let r = Register::decode(&reg).ok_or(48)?;
                if !r.resumes(active, rx.count()) {
                    return Err(49);
                }
                commit(usb, "REG", &reg)?;
                active = Some(r.session);
                regs += 1;
                registered = true;
                if tcp.send_slice(&reg).map_err(|_| 50)? != reg.len() {
                    return Err(51);
                }
                tcp.close();
            }
        }
        if net.udp().can_recv() {
            let (body, meta) = net.udp().recv().map_err(|_| 52)?;
            if registered
                && meta.endpoint == IpEndpoint::new(CLIENT.into(), DATA)
                && let Some(p) = Packet::decode(body)
                && Some(p.session) == active
                && valid(&p)
                && let Some((ack, fresh)) = rx.accept(body)
            {
                if fresh {
                    if p.block.start_us <= last {
                        return Err(53);
                    }
                    commit(usb, "DATA", body)?;
                    last = p.block.start_us;
                } else {
                    retries += 1;
                }
                if rx.count() == BLOCKS && done.is_none() {
                    done = Some(Instant::now());
                }
                // A lost reply must never deliver the block twice to the host.
                if !(cfg!(feature = "recovery-test") && p.sequence == 31 && fresh) {
                    net.udp()
                        .send_slice(&ack.encode(), meta.endpoint)
                        .map_err(|_| 54)?;
                }
            }
        }
        if done.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) {
            writeln!(usb, "STORED {} {regs} {retries}", rx.count()).unwrap();
            usb.end();
            return Ok(());
        }
        sleep(1)
    }
    Err(55)
}

#[cfg(feature = "sta")]
struct Transfer {
    id: u32,
    cursor: u32,
    pending: Option<Packet>,
    source: Option<slos_ipc::stream::Source<'static>>,
    hw: Option<super::acquire::Hardware>,
    injected: bool,
    registrations: u32,
    retries: u32,
}
#[cfg(feature = "sta")]
impl Transfer {
    fn upload(
        &mut self,
        net: &mut Network<'_, '_>,
        attempt: u16,
        usb: &mut Console,
    ) -> Result<(), u8> {
        net.connect(49000 + attempt)?;
        let request = Register {
            session: self.id,
            cursor: self.cursor,
        }
        .encode();
        let mut reply = [0; 12];
        let (mut sent, mut read) = (0, 0);
        let start = Instant::now();
        while read < reply.len() {
            net.poll()?;
            if start.elapsed() > Duration::from_secs(8) {
                return Err(56);
            }
            let tcp = net.tcp();
            if tcp.can_send() && sent < request.len() {
                sent += tcp.send_slice(&request[sent..]).map_err(|_| 57)?;
            }
            if tcp.can_recv() {
                read += tcp.recv_slice(&mut reply[read..]).map_err(|_| 58)?;
            }
            sleep(1);
        }
        if sent != request.len() || reply != request {
            return Err(59);
        }
        net.tcp().close();
        self.registrations += 1;
        writeln!(usb, "REGISTER {}", self.cursor).unwrap();
        usb.end();
        if let Some(hw) = self.hw.take() {
            self.source = Some(super::acquire::start(hw));
        }
        let endpoint = IpEndpoint::new(SERVER.into(), DATA);
        let mut sent: Option<Instant> = None;
        let mut progress = Instant::now();
        while self.cursor < BLOCKS {
            net.poll()?;
            if progress.elapsed() > Duration::from_secs(3) {
                return Err(60);
            }
            if self.pending.is_none()
                && let Some(block) = self.source.as_mut().unwrap().pop().map_err(|_| 61)?
            {
                let p = Packet {
                    session: self.id,
                    sequence: self.cursor,
                    reply: false,
                    block,
                };
                if !valid(&p) {
                    return Err(62);
                }
                self.pending = Some(p);
            }
            if let Some(p) = self.pending
                && sent.is_none_or(|t| t.elapsed() >= Duration::from_millis(120))
            {
                if sent.is_some() {
                    self.retries += 1
                }
                net.udp()
                    .send_slice(&p.encode(), endpoint)
                    .map_err(|_| 63)?;
                sent = Some(Instant::now());
            }
            if net.udp().can_recv() {
                let (body, peer) = net.udp().recv().map_err(|_| 64)?;
                if peer.endpoint == endpoint && self.pending.is_some_and(|p| p.acknowledged(body)) {
                    self.pending = None;
                    self.cursor += 1;
                    sent = None;
                    progress = Instant::now();
                    if cfg!(feature = "recovery-test") && self.cursor == 64 && !self.injected {
                        self.injected = true;
                        return Err(65);
                    }
                }
            }
            sleep(1)
        }
        Ok(())
    }
}

#[cfg(feature = "sta")]
pub(super) fn measure(
    wifi: &mut WifiController<'_>,
    usb: &mut Console,
    name: &str,
    password: &str,
    hw: super::acquire::Hardware,
) -> Result<(), u8> {
    let mut t = Transfer {
        id: esp_hal::rng::Rng::new().random().max(1),
        cursor: 0,
        pending: None,
        source: None,
        hw: Some(hw),
        injected: false,
        registrations: 0,
        retries: 0,
    };
    let result = (|| {
        for attempt in 0..5 {
            let run = super::associate(wifi, usb, name, password).and_then(|(iface, _, _)| {
                let mut net = Network::new(Port::station(wifi, iface), CLIENT);
                t.upload(&mut net, attempt, usb)
            });
            let Err(code) = run else { return Ok(()) };
            if matches!(code, 59 | 61 | 62) || attempt == 4 {
                return Err(code);
            }
            if wifi.is_connected()
                && !matches!(super::wait(wifi.disconnect_async(), 4), Some(Ok(_)))
            {
                return Err(66);
            }
            if wifi.is_connected() {
                return Err(67);
            }
            writeln!(usb, "OFFLINE {} {code}", t.cursor).unwrap();
            usb.end();
            sleep(200 << attempt);
        }
        Err(68)
    })();
    let complete = t.source.is_some() && super::acquire::stop();
    result?;
    if !complete {
        return Err(69);
    }
    writeln!(
        usb,
        "UPLOAD {} {} {} {}",
        t.cursor,
        t.cursor * 32,
        t.registrations,
        t.retries
    )
    .unwrap();
    usb.end();
    Ok(())
}
