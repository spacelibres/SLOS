use slos_rt::{
    objects::{Events, Queue, Semaphore},
    scheduler::{Action::*, Failure, Scheduler, Spec},
};
fn spec(priority: u8, period: u32) -> Spec {
    Spec {
        priority,
        period,
        critical: false,
        restarts: 0,
        restart_delay: 0,
    }
}
#[test]
fn inheritance_beats_unrelated_medium_and_restores_priority() {
    // Leave L running when H and M are released again.
    let mut s = Scheduler::new([spec(3, 1), spec(2, 1), spec(1, 10)]).unwrap();
    for (action, id) in [(Tick, 0), (Complete, 1), (Complete, 2), (Lock, 2)] {
        assert_eq!(s.select(1, action).unwrap().task, Some(id));
    }
    assert_eq!(s.select(2, Tick).unwrap().task, Some(0));
    assert_eq!(s.select(2, Lock).unwrap().task, Some(2));
    assert!(s.task(0).unwrap().blocked);
    assert_eq!(s.task(2).unwrap().effective, 3);
    assert_eq!(s.select(2, Unlock).unwrap().task, Some(0));
    assert!(s.task(0).unwrap().owns_mutex);
    assert_eq!(s.task(2).unwrap().effective, 1);
    assert_eq!(s.select(2, Unlock).unwrap().task, Some(0));
    assert_eq!(s.select(2, Complete).unwrap().task, Some(1));
    assert!(s.task(3).is_none());
}
#[test]
fn highest_waiter_gets_direct_handoff() {
    let mut s = Scheduler::new([spec(1, 10), spec(2, 1), spec(3, 2)]).unwrap();
    for (t, a, id) in [
        (1, Tick, 2),
        (1, Complete, 1),
        (1, Complete, 0),
        (1, Lock, 0),
        (2, Tick, 1),
        (2, Lock, 0),
        (3, Tick, 2),
        (3, Lock, 0),
        (3, Unlock, 2),
        (3, Unlock, 2),
        (3, Complete, 1),
        (3, Unlock, 1),
    ] {
        assert_eq!(s.select(t, a).unwrap().task, Some(id));
        if a == Lock && t > 1 {
            assert_eq!(s.task(0).unwrap().effective, t as u8)
        }
    }
}
#[test]
fn protocol_errors_latch() {
    for a in [Lock, Complete, Fault] {
        let mut s = Scheduler::new([spec(1, 1)]).unwrap();
        s.select(1, Tick).unwrap();
        s.select(1, Lock).unwrap();
        assert_eq!(s.select(1, a), Err(Failure::LockProtocol));
        assert_eq!(s.select(1, Unlock), Err(Failure::LockProtocol));
    }
    let mut s = Scheduler::new([spec(2, 1), spec(1, 3)]).unwrap();
    for a in [Tick, Complete, Lock] {
        s.select(1, a).unwrap();
    }
    s.select(2, Tick).unwrap();
    assert_eq!(s.select(2, Unlock), Err(Failure::LockProtocol));
}
#[test]
fn blocked_critical_task_still_has_deadline() {
    let mut s = Scheduler::new([
        Spec {
            critical: true,
            ..spec(2, 1)
        },
        spec(1, 3),
    ])
    .unwrap();
    for a in [Tick, Complete, Lock] {
        s.select(1, a).unwrap();
    }
    s.select(2, Tick).unwrap();
    s.select(2, Lock).unwrap();
    assert_eq!(s.select(3, Tick), Err(Failure::Deadline));
}
#[test]
fn flags_preserve_unselected_events_and_coalesce() {
    let mut e = Events::new();
    e.post(5);
    e.post(6);
    assert_eq!(e.take(0), 0);
    assert_eq!(e.take(3), 3);
    assert_eq!(e.take(3), 0);
    assert_eq!(e.take(u32::MAX), 4);
}
#[test]
fn permits_never_wrap() {
    let mut sem = Semaphore::<2>::new(1);
    assert!(sem.try_take());
    assert!(!sem.try_take());
    assert!(sem.try_give() && sem.try_give());
    assert!(!sem.try_give());
    assert_eq!(sem.available(), 2);
}
#[test]
fn queue_matches_all_short_histories() {
    use std::collections::VecDeque;
    for history in 0..4096 {
        let mut q = Queue::<usize, 3>::new();
        let mut reference = VecDeque::new();
        for step in 0..12 {
            if history & (1 << step) != 0 {
                if reference.len() == 3 {
                    assert_eq!(q.send(step), Err(step))
                } else {
                    reference.push_back(step);
                    q.send(step).unwrap()
                }
            } else {
                assert_eq!(q.receive(), reference.pop_front())
            }
            assert_eq!(q.available() + reference.len(), 3);
            assert_eq!(q.readable(), !reference.is_empty());
        }
    }
}
