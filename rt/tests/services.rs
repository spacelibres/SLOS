use core::num::NonZeroU64;
use slos_rt::{
    device::{Driver, Error as D, Registry, State},
    scheduler::{
        Action::*,
        Failure, LOCKS,
        LockResult::{Deadlock, Granted, TimedOut},
        Scheduler, Spec,
    },
    timer::{Error as T, Timers},
};

fn spec(priority: u8, period: u32) -> Spec {
    Spec {
        priority,
        period,
        restart_delay: 5,
        restarts: 1,
        critical: false,
    }
}
fn chain() -> Scheduler<3> {
    let mut s = Scheduler::new([spec(1, 100), spec(2, 2), spec(3, 3)]).unwrap();
    assert_eq!(s.select(1, Tick).unwrap().task, Some(2));
    s.select(1, Complete).unwrap();
    s.select(1, Complete).unwrap();
    s.select(1, Lock).unwrap();
    assert_eq!(s.select(3, Tick).unwrap().task, Some(1));
    s.select(
        3,
        Acquire {
            lock: 1,
            timeout: 0,
        },
    )
    .unwrap();
    s.select(
        3,
        Acquire {
            lock: 0,
            timeout: 30,
        },
    )
    .unwrap();
    assert_eq!(s.select(4, Tick).unwrap().task, Some(2));
    assert_eq!(
        s.select(
            4,
            Acquire {
                lock: 1,
                timeout: 2
            }
        )
        .unwrap()
        .task,
        Some(0)
    );
    s
}
#[test]
fn inheritance_propagates_then_retracts() {
    let mut s = chain();
    for i in 0..3 {
        assert_eq!(s.task(i).unwrap().effective, 3)
    }
    s.select(
        5,
        Acquire {
            lock: 1,
            timeout: 10,
        },
    )
    .unwrap();
    assert_eq!(s.task(0).unwrap().result, Deadlock(1));
    assert!(!s.task(0).unwrap().blocked);
    assert_eq!(s.owner(1), Some(1));
    assert_eq!(s.select(6, Tick).unwrap().task, Some(2));
    assert_eq!(s.task(2).unwrap().result, TimedOut(1));
    assert_eq!(s.task(0).unwrap().effective, 2);
    s.select(6, Complete).unwrap();
    assert_eq!(s.select(6, Unlock).unwrap().task, Some(1));
    assert_eq!(s.task(1).unwrap().result, Granted(0));
    assert_eq!(s.task(0).unwrap().effective, 1);
    s.select(6, Release(1)).unwrap();
    s.select(6, Unlock).unwrap();
    assert!(!s.task(1).unwrap().owns_mutex);
}
#[test]
fn deadline_wins_over_simultaneous_handoff() {
    let mut s = chain();
    s.select(4, Unlock).unwrap();
    assert_eq!(s.task(1).unwrap().effective, 3);
    assert_eq!(s.select(6, Release(1)).unwrap().task, Some(2));
    assert_eq!(s.owner(1), None);
    assert_eq!(s.task(2).unwrap().result, TimedOut(1));
    s.select(
        6,
        Acquire {
            lock: 0,
            timeout: 0,
        },
    )
    .unwrap();
    assert_eq!(s.task(2).unwrap().result, TimedOut(0));
    assert_eq!(s.task(1).unwrap().effective, 2);
}
#[test]
fn invalid_operations_latch() {
    let mut s = chain();
    assert_eq!(s.select(4, Release(LOCKS)), Err(Failure::LockProtocol));
    assert_eq!(s.select(5, Tick), Err(Failure::LockProtocol));
    let mut s = chain();
    assert_eq!(
        s.select(
            u64::MAX,
            Acquire {
                lock: 1,
                timeout: 1
            }
        ),
        Err(Failure::Overflow)
    );
}
#[test]
fn alarm_cannot_bypass_restart_or_disabled_state() {
    let mut s = Scheduler::new([spec(1, 100)]).unwrap();
    s.select(1, Tick).unwrap();
    s.select(1, Fault).unwrap();
    assert_eq!(s.select_wake(2, Tick, Some(0)).unwrap().task, None);
    assert!(s.select_wake(6, Tick, Some(0)).unwrap().restart);
    s.select(6, Fault).unwrap();
    assert_eq!(s.select_wake(200, Tick, Some(0)).unwrap().task, None);
}
#[test]
fn alarm_does_not_release_critical_job() {
    let mut s = Scheduler::new([Spec {
        critical: true,
        restarts: 0,
        ..spec(1, 100)
    }])
    .unwrap();
    s.select(1, Tick).unwrap();
    assert_eq!(s.select_wake(1, Complete, Some(0)).unwrap().task, None);
}
#[derive(Debug)]
struct Mock(u32, bool, bool);
impl Driver for Mock {
    fn resources(&self) -> u32 {
        self.0
    }
    fn start(&mut self) -> Result<(), D> {
        if self.1 { Err(D::Driver) } else { Ok(()) }
    }
    fn stop(&mut self) -> Result<(), D> {
        if core::mem::take(&mut self.2) {
            Err(D::Driver)
        } else {
            Ok(())
        }
    }
}
#[test]
fn quarantine_survives_failed_stop_until_quiescent() {
    let mut r = Registry::<_, 3>::new();
    let a = r.register(Mock(3, true, true)).unwrap();
    let b = r.register(Mock(2, false, false)).unwrap();
    let c = r.register(Mock(4, false, false)).unwrap();
    assert_eq!(r.start(a), Err(D::Driver));
    assert_eq!(r.state(a), Ok(State::Failed));
    assert_eq!(r.start(b), Err(D::Busy));
    r.start(c).unwrap();
    assert_eq!(r.stop(a), Err(D::Driver));
    assert_eq!(r.start(b), Err(D::Busy));
    assert_eq!(r.remove(a).unwrap_err(), D::Busy);
    assert_eq!(r.active(a).unwrap_err(), D::Busy);
    r.stop(a).unwrap();
    r.start(b).unwrap();
    assert_eq!(r.state(c), Ok(State::Active));
    assert_eq!(r.start(b), Err(D::Busy));
}
#[test]
fn stale_id_cannot_operate_recycled_slot() {
    let mut r = Registry::<_, 1>::new();
    assert_eq!(r.register(Mock(0, false, false)).unwrap_err().0, D::Invalid);
    let old = r.register(Mock(1, false, false)).unwrap();
    let (err, new_driver) = r.register(Mock(1, false, false)).unwrap_err();
    assert_eq!(err, D::Full);
    r.remove(old).unwrap();
    let new = r.register(new_driver).unwrap();
    assert_ne!(old, new);
    assert_eq!(r.start(old), Err(D::Invalid));
    r.start(new).unwrap();
    assert_eq!(r.stop(old), Err(D::Invalid));
    assert_eq!(r.state(new), Ok(State::Active));
}
#[test]
fn phase_and_skipped_periods() {
    let mut t = Timers::<2>::new(10);
    assert_eq!(t.arm(9, None), Err(T::Invalid));
    let a = t.arm(11, None).unwrap();
    let b = t.arm(11, NonZeroU64::new(7)).unwrap();
    assert_eq!(t.arm(11, None), Err(T::Full));
    assert_eq!(t.poll(10).unwrap(), [None, None]);
    let fires = t.poll(33).unwrap();
    assert_eq!(fires[0].unwrap().token, a);
    let f = fires[1].unwrap();
    assert_eq!((f.token, f.scheduled, f.skipped), (b, 11, 3));
    assert_eq!(t.next_due(), Some(39));
    assert_eq!(t.poll(32), Err(T::Clock));
    let c = t.arm(39, None).unwrap();
    assert_eq!(t.cancel(a), Err(T::Stale));
    t.cancel(c).unwrap();
    assert_eq!(t.poll(39).unwrap()[1].unwrap().skipped, 0);
    assert_eq!(t.next_due(), Some(46));
}
#[test]
fn periodic_overflow_rolls_back_whole_batch() {
    let mut t = Timers::<2>::new(0);
    let a = t.arm(1, None).unwrap();
    let b = t.arm(2, NonZeroU64::new(1)).unwrap();
    assert_eq!(t.poll(u64::MAX), Err(T::Overflow));
    assert_eq!(t.next_due(), Some(1));
    t.cancel(b).unwrap();
    assert_eq!(t.poll(1).unwrap()[0].unwrap().token, a);
    assert_eq!(t.next_due(), None);
}
