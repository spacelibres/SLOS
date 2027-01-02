use core::num::NonZeroU32;
use slos_ipc::Channel;
use slos_rt::{Event, Executive, Fault};

#[test]
fn absolute_phase_can_report_a_gap_for_a_continuous_hardware_timer() {
    let mut channel = Channel::default();
    let (tx, mut rx) = channel.split();
    let mut rt = Executive::new(tx, 0, 0, NonZeroU32::new(10_000).unwrap());
    // A model at +13 ppm. No adjacent interval exceeds 10,001 us.
    for n in 0..=38470u64 {
        let t = 10_000 * n + n * 13 / 100;
        assert_eq!(rt.on_interrupt(t, || Some(1)), Event::Published);
        let s = rx.try_take().unwrap();
        if s.missed != 0 {
            assert_eq!(n, 38470);
            return;
        }
    }
    panic!("expected the nearest absolute slot to advance");
}

use slos_rt::external_timer::ExternalTimer;

#[test]
fn keep_all_65536_observed_ticks_including_their_real_timestamps() {
    let mut channel = Channel::default();
    let (tx, mut rx) = channel.split();
    let mut rt = ExternalTimer::new(Executive::new(tx, 0, 0, NonZeroU32::new(10_000).unwrap()));
    for n in 0..65536u64 {
        let t = 5000 + 10_000 * n + n * 13 / 100;
        assert_eq!(rt.on_interrupt(t, || Some(1)), Event::Published);
        let s = rx.try_take().unwrap();
        assert_eq!((s.number, s.missed, s.start_us), (n + 1, 0, t));
        assert_eq!(rt.span_us(), t - 5000);
    }
}
#[test]
fn reject_missing_duplicate_backward_fast_and_slow_ticks() {
    for second in [99, 100, 101, 9599, 10601, 20100] {
        let mut channel = Channel::default();
        let (tx, mut rx) = channel.split();
        let mut rt = ExternalTimer::new(Executive::new(tx, 0, 0, NonZeroU32::new(10_000).unwrap()));
        assert_eq!(rt.on_interrupt(100, || Some(1)), Event::Published);
        assert_eq!(
            rt.on_interrupt(second, || panic!()),
            Event::Halted(Fault::Clock)
        );
        assert_eq!(
            rt.on_interrupt(10100, || panic!()),
            Event::Halted(Fault::Clock)
        );
        assert_eq!(rx.try_take().unwrap().number, 1);
        assert!(rx.try_take().is_none())
    }
}
#[test]
fn limit_cumulative_error_even_when_intervals_are_in_range() {
    let mut channel = Channel::default();
    let (tx, mut rx) = channel.split();
    let mut rt = ExternalTimer::new(Executive::new(tx, 0, 0, NonZeroU32::new(10_000).unwrap()));
    for i in 0..=5 {
        assert_eq!(rt.on_interrupt(i * 10100, || Some(1)), Event::Published);
        rx.try_take().unwrap();
    }
    assert_eq!(
        rt.on_interrupt(60600, || panic!()),
        Event::Halted(Fault::Clock)
    );
}
