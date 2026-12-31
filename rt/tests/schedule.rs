use slos_ipc::Channel;
use slos_rt::{Event::*, Executive, Fault};

#[test]
fn phase_and_backpressure() {
    let mut c = Channel::default();
    let (tx, mut rx) = c.split();
    let mut rt = Executive::new(tx, 1, 100, 10.try_into().unwrap());
    assert_eq!(rt.poll(99, || panic!()), Idle);
    assert_eq!(rt.poll(100, || Some(77)), Published);
    assert_eq!(rt.poll(134, || Some(33)), Full);
    assert_eq!(rx.try_take().unwrap().adc, 77);
    assert_eq!(rt.poll(139, || panic!()), Idle);
    assert_eq!(rt.poll(140, || Some(4)), Published);
    let s = rx.try_take().unwrap();
    assert_eq!(
        (s.number, s.missed, s.dropped, s.max_late_us),
        (3, 2, 1, 24)
    );
}

#[test]
fn faults_are_latched() {
    for (time, why) in [
        (9, Fault::Clock),
        (u64::MAX, Fault::Exhausted),
        (11, Fault::Acquisition),
    ] {
        let mut c = Channel::default();
        let (tx, mut rx) = c.split();
        let mut rt = Executive::new(tx, 1, 11, 1.try_into().unwrap());
        assert_eq!(rt.poll(10, || panic!()), Idle);
        assert_eq!(rt.poll(time, || None), Halted(why));
        assert_eq!(rt.poll(55, || panic!()), Halted(why));
        assert!(rx.try_take().is_none());
    }
}

#[test]
fn saturating_statistics() {
    let mut c = Channel::default();
    let (tx, mut rx) = c.split();
    let mut rt = Executive::new(tx, 1, 0, 1.try_into().unwrap());
    assert_eq!(rt.poll(1 << 40, || Some(1)), Published);
    let s = rx.try_take().unwrap();
    assert_eq!((s.missed, s.max_late_us), (u32::MAX, u32::MAX));
}
