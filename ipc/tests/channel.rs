use slos_ipc::{Channel, Sample};
fn record(n: u64) -> Sample {
    Sample {
        core: 1,
        number: n,
        start_us: !n,
        adc: n as u16,
        max_late_us: n as u32,
        missed: u32::MAX,
        dropped: 3,
    }
}

#[test]
fn keep_first_and_reset_session() {
    let mut chan = Channel::default();
    let (mut tx, mut rx) = chan.split();
    assert_eq!(rx.try_take(), None);
    assert!(tx.try_publish(record(u64::MAX)));
    assert!(!tx.try_publish(record(2)));
    assert_eq!(rx.progress(), 2);
    assert_eq!(rx.try_take(), Some(record(u64::MAX)));
    assert_eq!(rx.try_take(), None);
    assert!(tx.try_publish(record(3)));
    let (_, mut next) = chan.split();
    assert_eq!(next.progress(), 0);
    assert_eq!(next.try_take(), None);
}

#[test]
fn threaded_record_integrity() {
    let mut chan = Channel::default();
    let (mut tx, mut rx) = chan.split();
    let start = std::time::Instant::now();
    let wait = || {
        assert!(start.elapsed().as_secs() < 15);
        std::thread::yield_now()
    };
    std::thread::scope(|s| {
        s.spawn(move || {
            for n in 1..=50_000 {
                while !tx.try_publish(record(n)) {
                    wait()
                }
            }
        });
        for n in 1..=50_000 {
            loop {
                if let Some(v) = rx.try_take() {
                    assert_eq!(v, record(n));
                    break;
                }
                wait()
            }
        }
    });
}
