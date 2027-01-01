use slos_gp::radio::*;
use slos_ipc::stream::{Block, COUNT, Format, crc32};
fn packet(seq: u32) -> Packet {
    Packet {
        session: 35,
        sequence: seq,
        reply: false,
        block: Block {
            format: Format::Adc12,
            first: seq as u64 * 32 + 1,
            start_us: 1000,
            period_ns: 5000000,
            dropped_blocks: 0,
            gaps: 0,
            words: [100; COUNT],
        },
    }
}
#[test]
fn frame_limits_and_ownership() {
    let addr = [2, 0, 0, 0, 0, 1];
    let mut frame = [0; MAX_FRAME + 1];
    frame[6..12].copy_from_slice(&addr);
    for n in 0..=frame.len() {
        let mut out = [42; MAX_FRAME];
        let r = copy_rx(&frame[..n], &mut out, MAX_FRAME);
        assert_eq!(r.is_ok(), (14..=MAX_FRAME).contains(&n));
        assert_eq!(validate_tx(&frame[..n], addr, MAX_FRAME).is_ok(), r.is_ok());
        if r.is_ok() {
            assert_eq!(&out[..n], &frame[..n]);
        }
    }
    let mut out = [1; 16];
    assert_eq!(copy_rx(&frame[..17], &mut out, 1500), Err(Error::Truncated));
    assert_eq!(out, [1; 16]);
    assert_eq!(validate_tx(&frame[..14], [2; 6], 1500), Err(Error::Source));
    assert_eq!(validate_tx(&frame[..1400], addr, 1399), Err(Error::Length));
}
#[test]
fn session_direction_and_retry() {
    let mut sink = Receiver::default();
    assert!(sink.accept(&packet(1).encode()).is_none());
    for i in 0..32 {
        let p = packet(i);
        let (ack, new) = sink.accept(&p.encode()).unwrap();
        assert!(new && p.acknowledged(&ack.encode()));
        assert!(!p.acknowledged(&p.encode()));
        assert_eq!(sink.accept(&p.encode()), Some((ack, false)));
        assert_eq!(sink.count(), i + 1);
        let mut other = p;
        other.block.words[9] += 1;
        assert!(!other.acknowledged(&ack.encode()));
        assert!(sink.accept(&other.encode()).is_none());
        let wrong = Packet {
            session: 100,
            ..packet(i + 1)
        };
        assert!(sink.accept(&wrong.encode()).is_none());
        assert!(sink.accept(&ack.encode()).is_none());
    }
    assert!(sink.accept(&packet(0).encode()).is_none());
}
#[test]
fn corruption_length_and_inner_crc() {
    let data = packet(0).encode();
    for n in 0..PAYLOAD {
        assert!(Packet::decode(&data[..n]).is_none());
    }
    for bit in 0..PAYLOAD * 8 {
        let mut bad = data;
        bad[bit / 8] ^= 1 << (bit % 8);
        assert!(Packet::decode(&bad).is_none());
    }
    for k in [0, 12, 13, 14, 15, 20, 52] {
        let mut bad = data;
        bad[k] ^= 2;
        let c = crc32(&bad[..PAYLOAD - 4]);
        bad[PAYLOAD - 4..].copy_from_slice(&c.to_le_bytes());
        assert!(Packet::decode(&bad).is_none());
    }
}
