//! Single-peer, one-lease test protocol. No forwarding or external services.
#![no_std]
#![forbid(unsafe_code)]
use smoltcp::{phy::ChecksumCapabilities, wire::*};

pub const CLIENT: Ipv4Address = Ipv4Address::new(192, 168, 56, 2);
pub const SERVER: Ipv4Address = Ipv4Address::new(192, 168, 56, 1);
pub const ROUNDS: u8 = 16;
const PORT: u16 = 5056;
const N: usize = 256;
const HEADER: usize = 42;
pub const SIZE: usize = HEADER + 300;

struct Datagram<'a> {
    src: [u8; 6],
    dst: [u8; 6],
    ip: Ipv4Repr,
    ports: UdpRepr,
    body: &'a [u8],
}

fn parse(data: &[u8]) -> Option<Datagram<'_>> {
    let eth = EthernetFrame::new_checked(data).ok()?;
    if eth.ethertype() != EthernetProtocol::Ipv4 || !eth.src_addr().is_unicast() {
        return None;
    }
    let packet = Ipv4Packet::new_checked(eth.payload()).ok()?;
    let caps = ChecksumCapabilities::default();
    let ip = Ipv4Repr::parse(&packet, &caps).ok()?;
    if ip.next_header != IpProtocol::Udp {
        return None;
    }
    let udp = UdpPacket::new_checked(packet.payload()).ok()?;
    let ports = UdpRepr::parse(&udp, &ip.src_addr.into(), &ip.dst_addr.into(), &caps).ok()?;
    Some(Datagram {
        src: eth.src_addr().0,
        dst: eth.dst_addr().0,
        ip,
        ports,
        body: udp.payload(),
    })
}

type Endpoint = ([u8; 6], Ipv4Address, u16);
fn emit(
    out: &mut [u8; SIZE],
    (src, from, sport): Endpoint,
    (dst, to, dport): Endpoint,
    body: &[u8],
) -> usize {
    let len = HEADER + body.len();
    let mut eth = EthernetFrame::new_unchecked(&mut out[..len]);
    eth.set_src_addr(EthernetAddress(src));
    eth.set_dst_addr(EthernetAddress(dst));
    eth.set_ethertype(EthernetProtocol::Ipv4);
    let caps = ChecksumCapabilities::default();
    let mut ip = Ipv4Packet::new_unchecked(eth.payload_mut());
    Ipv4Repr {
        src_addr: from,
        dst_addr: to,
        next_header: IpProtocol::Udp,
        payload_len: 8 + body.len(),
        hop_limit: 16,
    }
    .emit(&mut ip, &caps);
    UdpRepr {
        src_port: sport,
        dst_port: dport,
    }
    .emit(
        &mut UdpPacket::new_unchecked(ip.payload_mut()),
        &from.into(),
        &to.into(),
        body.len(),
        |buf| buf.copy_from_slice(body),
        &caps,
    );
    len
}

fn message(nonce: u32, seq: u8, reply: bool) -> [u8; N] {
    let mut b = [0; N];
    b[..4].copy_from_slice(&nonce.to_be_bytes());
    b[4] = seq;
    b[5] = u8::from(reply);
    for (i, v) in b.iter_mut().enumerate().skip(6) {
        *v = (i as u8).wrapping_mul(37) ^ seq ^ (nonce.rotate_left(i as u32) as u8);
    }
    b
}

pub struct Session {
    pub sta: [u8; 6],
    pub ap: [u8; 6],
    pub nonce: u32,
}
impl Session {
    /// Carry an application payload on the private pair subnet. No forwarding.
    pub fn datagram(&self, reply: bool, body: &[u8], out: &mut [u8; SIZE]) -> Option<usize> {
        if body.len() > SIZE - HEADER {
            return None;
        }
        let client = (self.sta, CLIENT, PORT);
        let server = (self.ap, SERVER, PORT);
        Some(if reply {
            emit(out, server, client, body)
        } else {
            emit(out, client, server, body)
        })
    }
    pub fn payload<'a>(&self, reply: bool, frame: &'a [u8]) -> Option<&'a [u8]> {
        let d = parse(frame)?;
        let (src, dst, from, to) = if reply {
            (self.ap, self.sta, SERVER, CLIENT)
        } else {
            (self.sta, self.ap, CLIENT, SERVER)
        };
        (d.src == src
            && d.dst == dst
            && d.ip.src_addr == from
            && d.ip.dst_addr == to
            && d.ports.src_port == PORT
            && d.ports.dst_port == PORT)
            .then_some(d.body)
    }
    pub fn request(&self, seq: u8, out: &mut [u8; SIZE]) -> usize {
        emit(
            out,
            (self.sta, CLIENT, PORT),
            (self.ap, SERVER, PORT),
            &message(self.nonce, seq, false),
        )
    }
    pub fn accepts(&self, seq: u8, frame: &[u8]) -> bool {
        parse(frame).is_some_and(|d| {
            seq < ROUNDS
                && d.src == self.ap
                && d.dst == self.sta
                && d.ip.src_addr == SERVER
                && d.ip.dst_addr == CLIENT
                && d.ports.src_port == PORT
                && d.ports.dst_port == PORT
                && d.body == message(self.nonce, seq, true)
        })
    }
}

#[derive(Default)]
pub struct Server {
    offered: Option<[u8; 6]>,
    leased: bool,
    nonce: Option<u32>,
    count: u8,
}
impl Server {
    pub fn count(&self) -> u8 {
        self.count
    }
    pub fn peer(&self) -> Option<[u8; 6]> {
        self.offered.filter(|_| self.leased)
    }
    pub fn leased(&self) -> bool {
        self.leased
    }
    pub fn respond(&mut self, ap: [u8; 6], frame: &[u8], out: &mut [u8; SIZE]) -> Option<usize> {
        let d = parse(frame)?;
        if d.ports.src_port == 68
            && d.ports.dst_port == 67
            && d.dst == [255; 6]
            && d.ip.dst_addr == Ipv4Address::BROADCAST
            && d.ip.src_addr == Ipv4Address::UNSPECIFIED
            && self.count == 0
        {
            let packet = DhcpPacket::new_checked(d.body).ok()?;
            let mut dhcp = DhcpRepr::parse(&packet).ok()?;
            if dhcp.client_hardware_address.0 != d.src || self.offered.is_some_and(|m| m != d.src) {
                return None;
            }
            dhcp.message_type = match dhcp.message_type {
                DhcpMessageType::Discover => DhcpMessageType::Offer,
                DhcpMessageType::Request
                    if self.offered == Some(d.src)
                        && dhcp.requested_ip == Some(CLIENT)
                        && dhcp.server_identifier == Some(SERVER) =>
                {
                    DhcpMessageType::Ack
                }
                _ => return None,
            };
            dhcp.your_ip = CLIENT;
            dhcp.router = Some(SERVER);
            dhcp.server_ip = SERVER;
            dhcp.server_identifier = Some(SERVER);
            dhcp.subnet_mask = Some(Ipv4Address::new(255, 255, 255, 0));
            dhcp.lease_duration = Some(600);
            dhcp.requested_ip = None;
            dhcp.max_size = None;
            dhcp.parameter_request_list = None;
            let mut body = [0u8; 300];
            if dhcp.buffer_len() > body.len() {
                return None;
            }
            dhcp.emit(&mut DhcpPacket::new_unchecked(&mut body[..]))
                .ok()?;
            self.offered = Some(d.src);
            self.leased = dhcp.message_type == DhcpMessageType::Ack;
            return Some(emit(
                out,
                (ap, SERVER, 67),
                ([255; 6], Ipv4Address::BROADCAST, 68),
                &body,
            ));
        }
        if !self.leased
            || Some(d.src) != self.offered
            || d.dst != ap
            || d.ip.src_addr != CLIENT
            || d.ip.dst_addr != SERVER
            || d.ports.src_port != PORT
            || d.ports.dst_port != PORT
            || d.body.len() != N
        {
            return None;
        }
        let nonce = u32::from_be_bytes(d.body[..4].try_into().ok()?);
        let seq = d.body[4];
        if self.nonce.is_some_and(|n| n != nonce)
            || seq >= ROUNDS
            || (seq != self.count && seq + 1 != self.count)
            || d.body != message(nonce, seq, false)
        {
            return None;
        }
        self.nonce = Some(nonce);
        self.count = seq + 1;
        Some(emit(
            out,
            (ap, SERVER, PORT),
            (d.src, CLIENT, PORT),
            &message(nonce, seq, true),
        ))
    }
}

#[cfg(test)]
mod tests;
