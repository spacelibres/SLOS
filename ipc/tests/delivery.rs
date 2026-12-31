use slos_ipc::delivery::{BYTES, CAPACITY, FRAMES, Frame, Packet, Queue, candidate};

fn frame(sequence: u32) -> Frame {
    let segment = 1023 + 2 * sequence;
    Frame {
        sequence,
        segment,
        first: (segment - 1) * 10240 + 1,
        cut_us: segment * 640,
        dropped: 0,
        words: core::array::from_fn(|i| (sequence + i as u32) & 0xfffff),
    }
}
#[test]
fn exact_schedule_includes_final_drain() {
    let seq: Vec<_> = (0..=4096).filter_map(candidate).collect();
    assert_eq!(seq, (1..=FRAMES).collect::<Vec<_>>());
    assert_eq!(candidate(1024), None);
    assert_eq!(candidate(4095), Some(1536));
    assert_eq!(candidate(u32::MAX), None);
}

#[test]
fn little_endian_wire_and_corruption() {
    let packet = Packet::Data(frame(1));
    let wire = packet.encode();
    assert_eq!(&wire[..12], b"IQD1\x01\0\0\0\x01\x04\0\0");
    for p in [packet, Packet::End([123; 13])] {
        let wire = p.encode();
        assert_eq!(Packet::decode(&wire), Some(p));
        for i in 0..BYTES * 8 {
            let mut corrupt = wire;
            corrupt[i / 8] ^= 1 << (i % 8);
            assert_eq!(Packet::decode(&corrupt), None)
        }
    }
}

#[test]
fn crc_does_not_override_field_checks() {
    let mut bad = frame(1);
    bad.words[7] = 1 << 20;
    for invalid in [
        bad,
        Frame {
            sequence: 2,
            ..frame(1)
        },
        Frame {
            segment: u32::MAX,
            ..frame(1)
        },
        Frame {
            dropped: 1,
            ..frame(1)
        },
        Frame {
            first: 0,
            ..frame(1)
        },
        Frame {
            cut_us: u32::MAX,
            ..frame(1)
        },
    ] {
        assert_eq!(Packet::decode(&Packet::Data(invalid).encode()), None);
    }
}
#[test]
fn full_preserves_older_frames_then_recovers() {
    let mut q = Queue::default();
    assert_eq!(q.offer(frame(2)), None);
    for n in 1..=8 {
        assert_eq!(q.offer(frame(n)), Some(true))
    }
    for n in 9..=12 {
        assert_eq!(q.offer(frame(n)), Some(false))
    }
    assert_eq!(q.counters(), [12, 4, 8, 8, 9, 12, 0]);
    assert_eq!(q.offer(frame(12)), None);
    assert_eq!(q.pop(), Some(frame(1)));
    assert_eq!(q.offer(frame(13)), Some(true));
    for n in 2..=8 {
        assert_eq!(q.pop(), Some(frame(n)))
    }
    assert_eq!(
        q.pop(),
        Some(Frame {
            dropped: 4,
            ..frame(13)
        })
    );
    assert_eq!(q.pop(), None);
    assert_eq!(q.counters(), [13, 4, 0, 8, 9, 12, 13]);
}

#[test]
fn bounded_accounting_matches_reference_fifo() {
    use std::collections::VecDeque;
    for divisor in [1, 2, 7, 19, 128, 4096] {
        let mut model = VecDeque::new();
        let mut q = Queue::default();
        let mut sent = 0;
        let mut lost = 0;
        for n in 1..=FRAMES {
            let space = model.len() < CAPACITY;
            assert_eq!(q.offer(frame(n)), Some(space));
            if space {
                model.push_back(Frame {
                    dropped: lost,
                    ..frame(n)
                })
            } else {
                lost += 1
            }
            if n % divisor == 0 {
                for _ in 0..divisor.min(10) {
                    if model.is_empty() {
                        break;
                    }
                    assert_eq!(q.pop(), model.pop_front());
                    sent += 1;
                }
            }
            let [selected, drops, left, peak, ..] = q.counters();
            assert_eq!((selected, drops, left), (n, lost, model.len() as u32));
            assert_eq!(selected, sent + drops + left);
            assert!(peak <= CAPACITY as u32);
        }
        while !model.is_empty() {
            assert_eq!(q.pop(), model.pop_front());
            sent += 1;
        }
        assert_eq!(sent + lost, FRAMES);
        assert_eq!(q.pop(), None);
    }
}

#[test]
fn rate_schedule_stride_and_wire_separation() {
    use slos_ipc::delivery::{RATE_FRAMES, START, STRIDE, WIDTH, endpoint, ready};
    assert_eq!(slos_ipc::delivery::endpoint(0), None);
    assert_eq!(endpoint(RATE_FRAMES + 1), None);
    for count in [9600, 10240, 10247, 11000] {
        let mut seq = 0;
        for n in 1..=slos_ipc::delivery::RATE_SEGMENTS {
            let total = n * count;
            if let Some(k) = ready(total, count) {
                seq += 1;
                assert_eq!(k, seq);
                let first = endpoint(k).unwrap();
                assert_eq!(first, START + (seq - 1) * WIDTH);
                let end = first + 7 * STRIDE;
                assert!((total - count + 1..=total).contains(&end));
                if count == 10240 {
                    let f = Frame {
                        sequence: k,
                        segment: n,
                        first,
                        cut_us: n * 640,
                        dropped: 0,
                        words: [0xc0003fe0; 8],
                    };
                    let p = Packet::Data(f);
                    let wire = p.encode_mode(true);
                    assert_eq!(Packet::decode_mode(&wire, true), Some(p));
                    assert_eq!(Packet::decode(&wire), None);
                    for wrong in [
                        Frame {
                            first: first + 1,
                            ..f
                        },
                        Frame { segment: 0, ..f },
                        Frame {
                            words: [16353; 8],
                            ..f
                        },
                    ] {
                        assert_eq!(
                            Packet::decode_mode(&Packet::Data(wrong).encode_mode(true), true),
                            None
                        );
                    }
                }
            }
        }
        assert_eq!(seq, RATE_FRAMES);
    }
    assert!(Packet::decode_mode(&Packet::Data(frame(1)).encode(), true).is_none());
    assert!(Packet::decode_mode(&Packet::End([0; 13]).encode(), true).is_none());
}

#[test]
fn repeated_random_credit_starvation_matches_reference() {
    use slos_ipc::delivery::{Fifo, RATE_FRAMES, STRIDE, WIDTH, endpoint};
    use std::collections::VecDeque;
    for seed in 1..=32u32 {
        let mut rng = seed;
        let mut oracle = VecDeque::new();
        let mut fifo = Fifo::<true>::default();
        let (mut drops, mut high, mut first, mut last, mut recovery) = (0, 0, 0, 0, 0);
        for sequence in 1..=RATE_FRAMES {
            let position = endpoint(sequence).unwrap();
            let segment = (position + WIDTH - STRIDE).div_ceil(10240);
            let f = Frame {
                sequence,
                segment,
                first: position,
                cut_us: segment * 640,
                ..Frame::default()
            };
            let accepted = oracle.len() < CAPACITY;
            assert_eq!(fifo.offer(f), Some(accepted));
            if accepted {
                oracle.push_back(Frame {
                    dropped: drops,
                    ..f
                });
                high = high.max(oracle.len() as u32);
                if last != 0 && recovery == 0 {
                    recovery = sequence;
                }
            } else {
                if first == 0 {
                    first = sequence;
                }
                last = sequence;
                recovery = 0;
                drops += 1;
            }
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            if rng >> 28 == 0 {
                for _ in 0..((rng >> 20) & 15) {
                    assert_eq!(fifo.pop(), oracle.pop_front());
                }
            }
            assert_eq!(
                fifo.counters(),
                [
                    sequence,
                    drops,
                    oracle.len() as u32,
                    high,
                    first,
                    last,
                    recovery
                ]
            );
        }
        while !oracle.is_empty() {
            assert_eq!(fifo.pop(), oracle.pop_front())
        }
        assert_eq!(fifo.pop(), None);
        assert!(drops > 0 && high == 8);
    }
}
