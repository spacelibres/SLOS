use slos_rt::wifi::{ApPeer, Error, FCS, HEADER, MAX_RAW, Station, append_fcs};
const AP: [u8; 6] = [2, 1, 2, 3, 4, 5];
const STA: [u8; 6] = [2, 6, 7, 8, 9, 10];
const OTHER: [u8; 6] = [2, 0, 0, 0, 0, 42];

#[test]
fn peer_rejects_wrong_direction_address_retry_and_bad_fcs() {
    let mut ap = ApPeer::new(AP, STA, 0).unwrap();
    let mut sta = Station::new(STA, AP, 1).unwrap();
    let mut frame = [0; MAX_RAW + FCS];
    let n = sta.transmit(AP, b"data", &mut frame).unwrap();
    let len = append_fcs(&mut frame, n).unwrap();
    let mut bad = frame;
    bad[HEADER] ^= 1;
    assert_eq!(ap.receive(&bad[..len]), Err(Error::Fcs));
    for (offset, value, error) in [
        (4, 4, Error::Address),
        (10, 4, Error::Address),
        (16, 4, Error::Address),
        (1, 2, Error::Unsupported),
        (1, 0x41, Error::Unsupported),
        (22, 1, Error::Fragment),
    ] {
        let mut bad = frame;
        bad[offset] = value;
        append_fcs(&mut bad, n).unwrap();
        assert_eq!(ap.receive(&bad[..len]), Err(error));
    }
    frame[1] |= 8;
    append_fcs(&mut frame, n).unwrap();
    let ok = ap.receive(&frame[..len]).unwrap();
    assert_eq!((ok.source, ok.destination, ok.sequence), (STA, AP, 1));
    assert_eq!(ap.receive(&frame[..len]), Err(Error::Duplicate));
}
#[test]
fn failed_build_does_not_consume_sequence_or_write() {
    for bad in [AP, [0; 6], [255; 6]] {
        assert!(ApPeer::new(AP, bad, 0).is_err())
    }
    assert!(ApPeer::new(AP, STA, 4096).is_err());
    let mut ap = ApPeer::new(AP, STA, 4095).unwrap();
    let mut sta = Station::new(STA, AP, 0).unwrap();
    let mut bytes = [77; MAX_RAW + FCS];
    assert_eq!(ap.transmit(OTHER, &[], &mut bytes), Err(Error::Address));
    assert_eq!(
        ap.transmit(STA, &[0; MAX_RAW], &mut bytes),
        Err(Error::Length)
    );
    assert_eq!(
        ap.transmit(STA, &[], &mut bytes[..23]),
        Err(Error::Capacity)
    );
    assert_eq!(bytes, [77; MAX_RAW + FCS]);
    for (dest, seq) in [(STA, 4095), ([255; 6], 0)] {
        let n = ap
            .transmit(dest, &[42; MAX_RAW - HEADER], &mut bytes)
            .unwrap();
        assert_eq!(&bytes[..4], &[8, 2, 0, 0]);
        assert_eq!(&bytes[4..10], &dest);
        assert_eq!(&bytes[10..16], &AP);
        assert_eq!(&bytes[16..22], &AP);
        let len = append_fcs(&mut bytes, n).unwrap();
        let received = sta.receive(&bytes[..len]).unwrap();
        assert_eq!(received.sequence, seq);
        assert_eq!(received.body, &[42; MAX_RAW - HEADER]);
    }
}
