//! Direct WLAN. Only boot configuration and the private lease use USB.
//! A host poll acknowledges the prior block. Cached samples never use USB.
use super::{
    BLOCKS, Console, Duration, Instant, PERIOD_US, WifiController, acquire, associate,
    net::Network, read, wait,
};
use chacha20poly1305::{AeadInPlace, ChaCha20Poly1305, KeyInit, Nonce};
use core::fmt::Write;
use sha2::{Digest, Sha256};
use slos_esp_wifi::{Ethernet, Port};
use slos_gp::{direct::Window, radio::Packet};
use slos_ipc::stream::{COUNT, Format, Source};

fn delay(ms: u32) {
    esp_hal::delay::Delay::new().delay_millis(ms)
}
fn nonce(direction: &[u8; 4], seq: u64) -> Nonce {
    let mut n = Nonce::default();
    n[..4].copy_from_slice(direction);
    n[4..].copy_from_slice(&seq.to_le_bytes());
    n
}
struct State {
    cipher: ChaCha20Poly1305,
    salt: [u8; 16],
    window: Window,
    hw: Option<acquire::Hardware>,
    source: Option<Source<'static>>,
    pending: Option<Packet>,
    registered: u32,
    injected: bool,
    done: Option<Instant>,
    started: Instant,
    peak: u32,
}
impl State {
    fn service(
        &mut self,
        port: Port<'_, '_>,
        addr: smoltcp::wire::Ipv4Cidr,
        usb: &mut Console,
    ) -> Result<(), u8> {
        let mut hash = Sha256::new();
        hash.update(b"SLOS-C6-station-v1");
        hash.update(self.salt);
        hash.update(port.address());
        let digest = hash.finalize();
        let session = u32::from_le_bytes(digest[..4].try_into().unwrap()).max(1);
        let mut net = Network::with_prefix(port, addr.address(), addr.prefix_len());
        self.registered += 1;
        writeln!(usb, "LAN {}", addr.address()).unwrap();
        usb.end();
        let mut last = Instant::now();
        loop {
            net.poll()?;
            if self
                .done
                .is_some_and(|t| t.elapsed() > Duration::from_secs(2))
            {
                return Ok(());
            }
            if self.started.elapsed() > Duration::from_secs(780)
                || last.elapsed() > Duration::from_secs(30)
            {
                return Err(71);
            }
            delay(1);
            if !net.udp().can_recv() {
                continue;
            }
            let (b, peer) = net.udp().recv().map_err(|_| 72)?;
            if b.len() != 28
                || !addr.contains_addr(&match peer.endpoint.addr {
                    smoltcp::wire::IpAddress::Ipv4(a) => a,
                })
            {
                continue;
            }
            let seq = u64::from_le_bytes(b[..8].try_into().unwrap());
            let mut next: [u8; 4] = b[8..12].try_into().unwrap();
            if self
                .cipher
                .decrypt_in_place_detached(
                    &nonce(b"REQ8", seq),
                    b"SLOS80",
                    &mut next,
                    b[12..].into(),
                )
                .is_err()
            {
                continue;
            }
            let Some(release) = self.window.poll(seq, u32::from_le_bytes(next)) else {
                continue;
            };
            last = Instant::now();
            let cursor = self.window.cursor();
            if release {
                self.pending = None;
            }
            if cfg!(feature = "direct-test") && cursor == 256 && !self.injected {
                self.injected = true;
                return Err(73);
            }
            if let Some(hw) = self.hw.take() {
                self.source = Some(acquire::start(hw))
            }
            if self.pending.is_none()
                && cursor < BLOCKS
                && let Some(block) = self.source.as_mut().unwrap().pop().map_err(|_| 74)?
            {
                if block.dropped_blocks != 0 {
                    return Err(90);
                }
                if block.gaps != 0 {
                    return Err(91);
                }
                if block.first != u64::from(cursor) * COUNT as u64 + 1 {
                    return Err(92);
                }
                if block.format != Format::Adc12 || block.period_ns != PERIOD_US * 1000 {
                    return Err(93);
                }
                self.pending = Some(Packet {
                    session,
                    sequence: cursor,
                    reply: false,
                    block,
                });
                self.window.offer();
            }
            let produced = acquire::produced()?;
            self.peak = self.peak.max(produced.saturating_sub(cursor));
            let mut out = [0u8; 244];
            out[..8].copy_from_slice(&seq.to_le_bytes());
            let body = &mut out[8..228];
            body[..16].copy_from_slice(&digest[..16]);
            body[16..20].copy_from_slice(&cursor.to_le_bytes());
            body[20..24].copy_from_slice(&produced.to_le_bytes());
            body[24..28].copy_from_slice(&self.registered.to_le_bytes());
            if let Some(p) = self.pending {
                body[28] = 1;
                body[32..].copy_from_slice(&p.encode())
            } else if cursor == BLOCKS {
                body[28] = 2;
                self.done.get_or_insert(Instant::now());
            }
            let tag = self
                .cipher
                .encrypt_in_place_detached(&nonce(b"RSP8", seq), b"SLOS80", body)
                .map_err(|_| 77)?;
            out[228..].copy_from_slice(&tag);
            let _ = net.udp().send_slice(&out, peer.endpoint);
        }
    }
}
pub(super) fn measure(
    wifi: &mut WifiController<'_>,
    usb: &mut Console,
    name: &str,
    password: &str,
    hw: acquire::Hardware,
) -> Result<(), u8> {
    writeln!(usb, "KEY80").unwrap();
    usb.end();
    let mut material = [0u8; 48];
    if !read(usb, &mut material) {
        return Err(78);
    }
    let mut state = State {
        cipher: ChaCha20Poly1305::new((&material[..32]).into()),
        salt: material[32..].try_into().unwrap(),
        hw: Some(hw),
        window: Window::default(),
        source: None,
        pending: None,
        registered: 0,
        injected: false,
        done: None,
        started: Instant::now(),
        peak: 0,
    };
    material.fill(0);
    let result = (|| {
        for attempt in 0..5 {
            let result = associate(wifi, usb, name, password)
                .and_then(|(iface, _, addr)| state.service(Port::station(wifi, iface), addr, usb));
            let Err(code) = result else { return Ok(()) };
            if !matches!(code, 2..=11 | 42 | 73) || attempt == 4 {
                return Err(code);
            }
            if wifi.is_connected() && !matches!(wait(wifi.disconnect_async(), 4), Some(Ok(_))) {
                return Err(79);
            }
            if wifi.is_connected() {
                return Err(80);
            }
            writeln!(usb, "OFFLINE {} {code}", state.window.cursor()).unwrap();
            usb.end();
            delay(200 << attempt);
        }
        Err(81)
    })();
    let complete = state.source.is_some() && acquire::stop();
    if state.source.is_some() {
        let (n, peak, slow, shortest, longest, span) = acquire::timing();
        writeln!(usb, "EDGES {shortest} {longest} {span}").unwrap();
        writeln!(usb, "TIMER {n} {peak} {slow}").unwrap();
        usb.end();
    }
    result?;
    if !complete {
        return Err(82);
    }
    writeln!(
        usb,
        "DIRECT {} {} {} {}",
        state.window.cursor(),
        state.registered,
        state.peak,
        state.injected as u8
    )
    .unwrap();
    usb.end();
    Ok(())
}
