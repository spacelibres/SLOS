use super::*;
const STA: [u8; 6] = [2, 0, 0, 0, 0, 1];
const AP: [u8; 6] = [2, 0, 0, 0, 0, 2];
fn session() -> Session {
    Session {
        sta: STA,
        ap: AP,
        nonce: 42352,
    }
}

#[test]
fn session_datagram_bounds_and_endpoints() {
    let peer = session();
    let mut bytes = [0; SIZE];
    assert!(
        peer.datagram(false, &[0; SIZE - HEADER + 1], &mut bytes)
            .is_none()
    );
    for reply in [true, false] {
        let body = [7; SIZE - HEADER];
        let n = peer.datagram(reply, &body, &mut bytes).unwrap();
        assert_eq!(peer.payload(reply, &bytes[..n]), Some(body.as_slice()));
        assert!(peer.payload(!reply, &bytes[..n]).is_none());
        assert!(peer.payload(reply, &bytes[..n - 1]).is_none());
        bytes[5] ^= 1;
        assert!(peer.payload(reply, &bytes).is_none());
        bytes[5] ^= 1;
        bytes[n - 1] ^= 1;
        assert!(peer.payload(reply, &bytes).is_none());
    }
}

fn dhcp(server: &mut Server, request: bool, addr: Ipv4Address) -> Option<DhcpMessageType> {
    let mut body = [0u8; 300];
    let empty = Ipv4Address::UNSPECIFIED;
    let msg = DhcpRepr {
        message_type: if request {
            DhcpMessageType::Request
        } else {
            DhcpMessageType::Discover
        },
        transaction_id: 20,
        secs: 0,
        client_hardware_address: EthernetAddress(STA),
        client_ip: empty,
        your_ip: empty,
        server_ip: empty,
        router: None,
        subnet_mask: None,
        relay_agent_ip: empty,
        broadcast: false,
        requested_ip: request.then_some(addr),
        client_identifier: Some(EthernetAddress(STA)),
        server_identifier: request.then_some(SERVER),
        parameter_request_list: Some(&[1, 3]),
        max_size: Some(1400),
        lease_duration: None,
        renew_duration: None,
        rebind_duration: None,
        dns_servers: None,
        additional_options: &[],
    };
    msg.emit(&mut DhcpPacket::new_unchecked(&mut body[..]))
        .unwrap();
    let mut frame = [0; SIZE];
    let n = emit(
        &mut frame,
        (STA, empty, 68),
        ([255; 6], Ipv4Address::BROADCAST, 67),
        &body,
    );
    let mut out = [0; SIZE];
    let len = server.respond(AP, &frame[..n], &mut out)?;
    let d = parse(&out[..len])?;
    let packet = DhcpPacket::new_checked(d.body).ok()?;
    let reply = DhcpRepr::parse(&packet).ok()?;
    assert_eq!(reply.transaction_id, 20);
    assert_eq!(reply.your_ip, CLIENT);
    assert_eq!(reply.server_identifier, Some(SERVER));
    assert_eq!(reply.router, Some(SERVER));
    Some(reply.message_type)
}

#[test]
fn lease_then_exchange() {
    let mut server = Server::default();
    let client = session();
    let mut frame = [0; SIZE];
    let mut out = [0; SIZE];
    let n = client.request(0, &mut frame);
    assert!(server.respond(AP, &frame[..n], &mut out).is_none());
    assert!(dhcp(&mut server, true, CLIENT).is_none());
    assert_eq!(
        dhcp(&mut server, false, CLIENT),
        Some(DhcpMessageType::Offer)
    );
    assert!(dhcp(&mut server, true, SERVER).is_none());
    assert_eq!(dhcp(&mut server, true, CLIENT), Some(DhcpMessageType::Ack));
    for seq in 0..ROUNDS {
        let n = client.request(seq, &mut frame);
        for _ in 0..2 {
            let len = server.respond(AP, &frame[..n], &mut out).unwrap();
            assert!(client.accepts(seq, &out[..len]));
            assert!(!client.accepts(seq + 1, &out[..len]));
            assert!(!client.accepts(seq, &frame[..n]));
            assert_eq!(server.count(), seq + 1);
        }
    }
    assert_eq!(server.count(), ROUNDS);
}

#[test]
fn reject_truncation_corruption_wrong_peer_and_nonce() {
    let mut server = Server {
        leased: true,
        offered: Some(STA),
        ..Default::default()
    };
    let mut frame = [0; SIZE];
    let mut out = [0; SIZE];
    let mut client = session();
    let n = client.request(0, &mut frame);
    for cut in 0..n {
        assert_eq!(server.respond(AP, &frame[..cut], &mut out), None)
    }
    for i in HEADER..n {
        frame[i] ^= 1;
        assert_eq!(server.respond(AP, &frame[..n], &mut out), None);
        frame[i] ^= 1;
    }
    server.respond(AP, &frame[..n], &mut out).unwrap();
    for bad in [
        Session {
            sta: AP,
            ..session()
        },
        Session {
            ap: STA,
            ..session()
        },
        Session {
            nonce: 0,
            ..session()
        },
    ] {
        bad.request(1, &mut frame);
        assert_eq!(server.respond(AP, &frame[..n], &mut out), None);
    }
    client.request(2, &mut frame);
    assert_eq!(server.respond(AP, &frame[..n], &mut out), None);
    client.nonce += 1;
    assert!(!client.accepts(0, &out[..n]));
    assert_eq!(server.count(), 1);
}

// Same UDP state machines as the board trial. Use synthetic, chip-aligned
// data in both directions. No hardware, key exchange or encryption here.
#[test]
fn roundtrips_through_independent_rust_mac_and_dsss() {
    use slos_rt::{
        dsss::link::{CAPACITY, DataRx, DataTx},
        wifi::{ApPeer, Received, Station},
    };
    const SNAP: [u8; 8] = [0xaa, 0xaa, 3, 0, 0, 0, 8, 0];
    fn msdu(eth: &[u8]) -> [u8; HEADER + N - 6] {
        let mut out = [0; HEADER + N - 6];
        out[..8].copy_from_slice(&SNAP);
        out[8..].copy_from_slice(&eth[14..]);
        out
    }
    fn ethernet(data: Received<'_>) -> [u8; HEADER + N] {
        assert_eq!(data.body[..8], SNAP);
        let mut out = [0; HEADER + N];
        out[..6].copy_from_slice(&data.destination);
        out[6..12].copy_from_slice(&data.source);
        out[12..].copy_from_slice(&data.body[6..]);
        out
    }
    let mut ap = ApPeer::new(AP, STA, 4094).unwrap();
    let mut sta = Station::new(STA, AP, 4092).unwrap();
    let mut decoder = DataRx::new();
    let mut buf = [0; CAPACITY];
    let mut network = [0; SIZE];
    let client = session();
    let mut server = Server::default();
    assert_eq!(
        dhcp(&mut server, false, CLIENT),
        Some(DhcpMessageType::Offer)
    );
    assert_eq!(dhcp(&mut server, true, CLIENT), Some(DhcpMessageType::Ack));
    for seq in 0..ROUNDS {
        let len = client.request(seq, &mut network);
        let mut up = DataTx::uplink(&mut sta, AP, &msdu(&network[..len]), &mut buf).unwrap();
        let request = ethernet(ap.receive(decoder.aligned(&mut up).unwrap()).unwrap());
        assert_eq!(request, network[..len]);
        let n = server.respond(AP, &request, &mut network).unwrap();
        let mut down = DataTx::downlink(&mut ap, STA, &msdu(&network[..n]), &mut buf).unwrap();
        let response = ethernet(sta.receive(decoder.aligned(&mut down).unwrap()).unwrap());
        assert_eq!(response, network[..n]);
        assert!(client.accepts(seq, &response));
    }
    assert_eq!(server.count(), ROUNDS);
}
