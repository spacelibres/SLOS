use slos_ipc::{Channel, stream::Pipe};
use slos_rt::{Event::*, Executive, Fault, packet::Packetizer};

#[test]
fn short_failure_recovers_but_persistent_failure_stops() {
    let (mut diag, mut work) = (Channel::default(), Channel::default());
    let (tx, mut rx) = diag.split();
    let (tap, mut bg) = work.split();
    let mut rt = Executive::new(tx, 1, 0, 1000.try_into().unwrap()).with_background(tap, 2);
    assert_eq!(rt.on_interrupt(1000, || None), Retry);
    assert_eq!(rt.on_interrupt(2000, || None), Retry);
    assert_eq!(rx.progress(), 0);
    assert!(bg.try_take().is_none());
    assert_eq!(rt.on_interrupt(3000, || Some(7)), Published);
    assert_eq!(bg.try_take(), rx.try_take());
    assert_eq!(rt.on_interrupt(4000, || None), Retry);
    assert_eq!(rt.on_interrupt(5000, || None), Retry);
    assert_eq!(rt.on_interrupt(6000, || None), Halted(Fault::Acquisition));
    assert_eq!(
        rt.on_interrupt(7000, || panic!()),
        Halted(Fault::Acquisition)
    );
    assert!(bg.try_take().is_none());
}
#[test]
fn nearest_interrupt_detects_gap_one_microsecond_early() {
    let mut bus = Channel::default();
    let (tx, mut rx) = bus.split();
    let mut rt = Executive::new(tx, 1, 0, 1000.try_into().unwrap());
    assert_eq!(rt.on_interrupt(1001, || Some(10)), Published);
    rx.try_take().unwrap();
    assert_eq!(rt.on_interrupt(1010, || panic!()), Idle);
    assert_eq!(rt.on_interrupt(3000, || Some(20)), Published);
    assert_eq!(rx.try_take().unwrap().missed, 1);
    assert_eq!(rt.on_interrupt(4001, || Some(30)), Published);
    assert_eq!(rx.try_take().unwrap().missed, 1);
}
#[test]
fn discard_partial_frame_and_account_for_overload() {
    let (mut diag, mut work, mut pipe) = (Channel::default(), Channel::default(), Pipe::default());
    let (tx, _) = diag.split();
    let (tap, bg) = work.split();
    let (sink, mut src) = pipe.split();
    let mut task = Packetizer::new(bg, sink, 1_000_000.try_into().unwrap());
    let mut rt = Executive::new(tx, 1, 0, 1000.try_into().unwrap()).with_background(tap, 2);
    for i in 1..=340 {
        let event = rt.on_interrupt(i * 1000, || (i != 20).then_some(i as u16));
        assert_eq!(task.step().unwrap(), event != Retry);
        let accepted = if event == Retry { i - 1 } else { i };
        assert_eq!(task.last_start_us(), Some(accepted * 1000));
        assert!(!task.step().unwrap());
        assert_eq!(task.last_start_us(), Some(accepted * 1000));
    }
    for i in 0..8 {
        let b = src.pop().unwrap().unwrap();
        assert_eq!(b.first, 20 + 32 * i);
        assert_eq!(b.words[0] as u64, b.first + 1);
        assert_eq!((b.gaps, b.dropped_blocks), (1, 0));
    }
    assert!(src.pop().unwrap().is_none());
    for i in 341..=372 {
        rt.on_interrupt(i * 1000, || Some(i as u16));
        task.step().unwrap();
    }
    assert_eq!(src.pop().unwrap().unwrap().dropped_blocks, 2);
}
