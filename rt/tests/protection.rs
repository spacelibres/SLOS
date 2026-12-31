use slos_rt::protection::{Fatal, FaultLatch};
use std::{sync::Barrier, thread};

#[test]
fn concurrent_first_fault_is_stable() {
    let latch = FaultLatch::new();
    let start = Barrier::new(2);
    thread::scope(|s| {
        let run = |cause| {
            start.wait();
            latch.raise(cause);
            let first = latch.code();
            assert!(first == Fatal::Panic as u32 || first == Fatal::Protection as u32);
            for _ in 0..1_000 {
                latch.raise(Fatal::Progress);
                assert_eq!(latch.code(), first);
            }
            first
        };
        let other = s.spawn(move || run(Fatal::Protection));
        assert_eq!(run(Fatal::Panic), other.join().unwrap());
    });
}
