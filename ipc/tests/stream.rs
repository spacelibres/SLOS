use slos_ipc::stream::*;
fn iq(n: u64) -> Block {
    Block {
        first: n,
        start_us: !n,
        format: Format::Iq16,
        period_ns: 400,
        dropped_blocks: 3,
        gaps: 2,
        words: core::array::from_fn(|i| ((n as u32).wrapping_add(i as u32)) ^ 0x8000_7fff),
    }
}
#[test]
fn fifo_wrap_full_and_session_reset() {
    let mut pipe = Pipe::default();
    let (mut tx, mut rx) = pipe.split();
    for i in 1..=8 {
        tx.push(&iq(i)).unwrap()
    }
    assert_eq!(tx.push(&iq(9)), Err(Error::Full));
    for i in 1..=8 {
        assert_eq!(rx.pop().unwrap(), Some(iq(i)));
        tx.push(&iq(i + 8)).unwrap();
    }
    let (_, mut next) = pipe.split();
    assert!(next.pop().unwrap().is_none())
}
#[test]
fn crc_and_format_validation() {
    let b = iq(1 << 40);
    let raw = b.encode();
    assert_eq!(Block::decode(&raw), Some(b));
    for k in 0..BYTES * 8 {
        let mut corrupt = raw;
        corrupt[k / 8] ^= 1 << (k % 8);
        assert!(Block::decode(&corrupt).is_none());
    }
    for invalid in [
        Block { first: 0, ..b },
        Block {
            first: u64::MAX,
            ..b
        },
        Block { period_ns: 0, ..b },
        Block {
            format: Format::Adc12,
            ..b
        },
    ] {
        assert!(Block::decode(&invalid.encode()).is_none())
    }
}
#[test]
fn concurrent_iq_integrity() {
    let mut pipe = Pipe::default();
    let (mut tx, mut rx) = pipe.split();
    let start = std::time::Instant::now();
    let wait = || {
        assert!(start.elapsed().as_secs() < 30);
        core::hint::spin_loop()
    };
    std::thread::scope(|s| {
        s.spawn(move || {
            for i in 1..=100_000 {
                let b = iq(i * 32);
                loop {
                    match tx.push(&b) {
                        Ok(()) => break,
                        Err(Error::Full) => wait(),
                        Err(e) => panic!("{e:?}"),
                    }
                }
            }
        });
        for i in 1..=100_000 {
            loop {
                if let Some(b) = rx.pop().unwrap() {
                    assert_eq!(b, iq(i * 32));
                    break;
                }
                wait()
            }
        }
    });
    println!(
        "100000 synthetic IQ blocks, 3200000 pairs, host only, elapsed {:?}",
        start.elapsed()
    )
}
