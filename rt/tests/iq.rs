use slos_ipc::iq::{Error, Format, Frame, MAX_FRAME};
use slos_rt::iq::Receiver;
const FORMAT: Format = Format {
    bits: 8,
    decimation: 64,
    shift: 7,
};
fn frame(seq: u32, first: u64, flags: u8, wide: bool) -> Vec<u8> {
    let mut bytes = b"IQS1".to_vec();
    bytes.extend(seq.to_le_bytes());
    bytes.extend(first.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend([
        if wide { 16 } else { 8 },
        flags,
        64,
        0,
        75,
        if wide { 0 } else { 7 },
    ]);
    if wide {
        bytes.extend([0, 128, 255, 127, 1, 0, 0, 0]);
    } else {
        bytes.extend([128, 127, 0, 0]);
    }
    let mut crc = u32::MAX;
    for &b in &bytes {
        for k in 0..8 {
            let xor = (crc ^ (u32::from(b) >> k)) & 1 != 0;
            crc >>= 1;
            if xor {
                crc ^= 0xedb88320
            }
        }
    }
    bytes.extend((!crc).to_le_bytes());
    bytes
}
#[test]
fn reject_all_truncations_and_bit_errors() {
    let good = frame(0, 0, 0, false);
    for len in 0..good.len() {
        assert!(Frame::decode(&good[..len]).is_err())
    }
    for bit in 0..8 * good.len() {
        let mut damaged = good.clone();
        damaged[bit / 8] ^= 1 << (bit % 8);
        assert!(Frame::decode(&damaged).is_err());
    }
    let mut bad = good;
    bad[16..18].copy_from_slice(&513u16.to_le_bytes());
    assert_eq!(Frame::size(&bad), Err(Error::Length));
    bad[16..18].copy_from_slice(&512u16.to_le_bytes());
    assert_eq!(Frame::size(&bad), Ok(MAX_FRAME));
}
#[test]
fn check_both_widths_and_negative_extreme() {
    for (wide, fmt, peak) in [
        (false, FORMAT, 128),
        (
            true,
            Format {
                bits: 16,
                shift: 0,
                ..FORMAT
            },
            32768,
        ),
    ] {
        let mut r = Receiver::new(fmt);
        assert!(!r.stats().unwrap().contiguous());
        r.push(&frame(0, 0, 0, wide)).unwrap();
        r.push(&frame(1, 2, 0, wide)).unwrap();
        let s = r.stats().unwrap();
        assert!(s.contiguous());
        assert_eq!(
            (s.pairs, s.rail_components, s.peaks),
            (4, 4, [peak, peak - 1])
        );
        assert_eq!(s.changed, [true, true]);
    }
}
#[test]
fn flags_and_grid_loss_are_independent() {
    for (start, flags) in [(2, 1), (2, 2), (5, 0), (5, 3)] {
        let mut r = Receiver::new(FORMAT);
        r.push(&frame(0, 0, 0, false)).unwrap();
        r.push(&frame(1, start, flags, false)).unwrap();
        r.push(&frame(2, start + 2, 0, false)).unwrap();
        let s = r.stats().unwrap();
        assert_eq!((s.flags, s.missing, s.pairs), (flags, start - 2, 6));
        assert!(!s.contiguous())
    }
}
#[test]
fn invalid_input_latches_failure() {
    for (bad, err) in [
        (frame(2, 2, 0, false), Error::Order),
        (frame(1, 1, 0, false), Error::Order),
        (frame(1, 2, 0, true), Error::Format),
        (frame(1, u64::MAX, 0, false), Error::Overflow),
        (frame(1, 2, 128, false), Error::Header),
    ] {
        let mut r = Receiver::new(FORMAT);
        r.push(&frame(0, 0, 0, false)).unwrap();
        assert_eq!(r.push(&bad).unwrap_err(), err);
        assert_eq!(r.push(&frame(1, 2, 0, false)).unwrap_err(), err);
        assert_eq!(r.stats(), Err(err))
    }
}
