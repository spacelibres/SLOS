use slos_rt::wifi::{Error, FCS, HEADER, MAX_RAW, Station, append_fcs};
const STA: [u8; 6] = [2, 0, 0, 0, 0, 1];
const AP: [u8; 6] = [2, 0, 0, 0, 0, 2];
const PEER: [u8; 6] = [2, 0, 0, 0, 0, 3];

fn down(seq: u16, flags: u8) -> [u8; 36] {
    let mut a = [0u8; 36];
    a[..2].copy_from_slice(&[8, flags]);
    a[4..10].copy_from_slice(&STA);
    a[10..16].copy_from_slice(&AP);
    a[16..22].copy_from_slice(&PEER);
    a[22..24].copy_from_slice(&(seq << 4).to_le_bytes());
    a[24..32].copy_from_slice(&[170, 170, 3, 0, 0, 0, 0x88, 0xb5]);
    append_fcs(&mut a, 32).unwrap();
    a
}
#[test]
fn station_contract() {
    let mut station = Station::new(STA, AP, 4095).unwrap();
    let packet = down(57, 2);
    let frame = station.receive(&packet).unwrap();
    assert_eq!(
        (frame.source, frame.destination, frame.sequence),
        (PEER, STA, 57)
    );
    assert_eq!(frame.body, &packet[24..32]);
    let mut out = [0x5au8; MAX_RAW + FCS];
    assert_eq!(
        station.transmit(PEER, frame.body, &mut out[..31]),
        Err(Error::Capacity)
    );
    assert_eq!(
        station.transmit(PEER, &[0; 1477], &mut out),
        Err(Error::Length)
    );
    assert!(out.iter().all(|&b| b == 0x5a));
    assert_eq!(station.transmit(PEER, frame.body, &mut out), Ok(32));
    assert_eq!(
        out[..24],
        [
            8, 1, 0, 0, 2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 3, 240, 255
        ]
    );
    assert_eq!(out[24..32], packet[24..32]);
    assert_eq!(append_fcs(&mut out[..35], 32), Err(Error::Capacity));
    assert_eq!(append_fcs(&mut out, 32), Ok(36));
    assert_eq!(station.transmit(PEER, &[], &mut out), Ok(24));
    assert_eq!(out[22..24], [0, 0]);
    assert_eq!(station.transmit(PEER, &[1; 1476], &mut out), Ok(1500));
    assert_eq!(append_fcs(&mut out, 1500), Ok(1504));
}
#[test]
fn reject_bad_input_before_sequence_commit() {
    let mut station = Station::new(STA, AP, 0).unwrap();
    assert!(Station::new(AP, AP, 0).is_err());
    assert!(Station::new([1; 6], AP, 0).is_err());
    assert!(Station::new(STA, AP, 4096).is_err());
    assert_eq!(station.receive(&[0; HEADER + FCS - 1]), Err(Error::Length));
    assert_eq!(station.receive(&[0; MAX_RAW + FCS + 1]), Err(Error::Length));
    for (byte, mask, reason) in [
        (0, 128, Error::Unsupported),
        (0, 1, Error::Unsupported),
        (1, 3, Error::Unsupported),
        (1, 64, Error::Unsupported),
        (1, 128, Error::Unsupported),
        (1, 4, Error::Fragment),
        (22, 1, Error::Fragment),
        (5, 1, Error::Address),
        (11, 1, Error::Address),
        (16, 1, Error::Address),
    ] {
        let mut bad = down(5, 2);
        bad[byte] ^= mask;
        assert_eq!(station.receive(&bad), Err(Error::Fcs));
        append_fcs(&mut bad, 32).unwrap();
        assert_eq!(station.receive(&bad), Err(reason));
    }
    assert!(station.receive(&down(5, 10)).is_ok());
    assert_eq!(station.receive(&down(5, 10)), Err(Error::Duplicate));
    assert!(station.receive(&down(5, 2)).is_ok());
    let mut group = down(6, 2);
    group[4..10].fill(255);
    append_fcs(&mut group, 32).unwrap();
    assert!(station.receive(&group).is_ok());
}
#[test]
fn all_permitted_lengths_and_complete_wrap() {
    let mut sta = Station::new(STA, AP, 0).unwrap();
    let mut bytes = [0; MAX_RAW + FCS];
    for i in 0..4097 {
        let n = HEADER + i % 1477;
        assert_eq!(
            sta.transmit(PEER, &[0; 1476][..n - HEADER], &mut bytes),
            Ok(n)
        );
        assert_eq!(
            u16::from_le_bytes([bytes[22], bytes[23]]) as usize,
            (i % 4096) * 16
        );
        bytes[1] = 2;
        bytes[4..10].copy_from_slice(&STA);
        bytes[10..16].copy_from_slice(&AP);
        let len = append_fcs(&mut bytes, n).unwrap();
        assert_eq!(sta.receive(&bytes[..len]).unwrap().body.len(), n - HEADER);
    }
}
