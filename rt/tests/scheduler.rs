use slos_rt::scheduler::{Action::*, Failure::*, Scheduler, Spec};
const FAST: Spec = Spec {
    priority: 2,
    period: 1,
    critical: true,
    restart_delay: 0,
    restarts: 0,
};
const SLOW: Spec = Spec {
    priority: 1,
    period: 8,
    critical: false,
    restart_delay: 32,
    restarts: 1,
};

#[test]
fn preempt_resume_and_idle() {
    let mut s = Scheduler::new([SLOW, FAST]).unwrap();
    assert_eq!(s.select(0, Tick).unwrap().task, None);
    assert_eq!(s.select(1, Tick).unwrap().task, Some(1));
    assert_eq!(s.select(1, Complete).unwrap().task, Some(0));
    let high = s.select(2, Tick).unwrap();
    assert!(high.preempted);
    assert_eq!(high.task, Some(1));
    let resume = s.select(2, Complete).unwrap();
    assert_eq!(resume.task, Some(0));
    assert!(!resume.restart);
    assert_eq!(s.select(2, Complete).unwrap().task, None);
}
#[test]
fn noncritical_quarantine_and_finite_restart() {
    let mut s = Scheduler::new([FAST, SLOW]).unwrap();
    s.select(1, Tick).unwrap();
    s.select(1, Complete).unwrap();
    assert_eq!(s.select(1, Fault).unwrap().task, None);
    for n in 2..=100 {
        assert_eq!(s.select(n, Tick).unwrap().task, Some(0));
        let choice = s.select(n, Complete).unwrap();
        if n == 33 {
            assert_eq!(choice.task, Some(1));
            assert!(choice.restart);
            assert_eq!(s.select(n, Fault).unwrap().task, None);
        } else {
            assert_eq!(choice.task, None)
        }
    }
}
#[test]
fn critical_deadline_fault_clock_and_overflow_latch() {
    for (time, action, reason) in [(2, Tick, Deadline), (1, Fault, Critical), (0, Tick, Clock)] {
        let mut s = Scheduler::new([FAST]).unwrap();
        s.select(1, Tick).unwrap();
        assert_eq!(s.select(time, action), Err(reason));
        assert_eq!(s.select(3, Complete), Err(reason));
    }
    assert_eq!(
        Scheduler::new([SLOW]).unwrap().select(u64::MAX, Tick),
        Err(Overflow)
    );
    assert_eq!(
        Scheduler::new([FAST]).unwrap().select(0, Complete),
        Err(NoTask)
    );
}
#[test]
fn reject_ambiguous_and_unbounded_policies() {
    assert!(Scheduler::<0>::new([]).is_err());
    assert!(Scheduler::new([FAST, FAST]).is_err());
    for spec in [
        Spec { period: 0, ..FAST },
        Spec {
            priority: 0,
            ..FAST
        },
        Spec {
            restart_delay: 0,
            ..SLOW
        },
        Spec {
            critical: true,
            ..SLOW
        },
    ] {
        assert!(matches!(Scheduler::new([spec]), Err(Configuration)))
    }
}
#[test]
fn exhaustive_two_task_releases() {
    for a in 1..=12 {
        for b in 1..=12 {
            let mut s =
                Scheduler::new([Spec { period: a, ..SLOW }, Spec { period: b, ..FAST }]).unwrap();
            for t in 1..=144 {
                let mut next = s.select(t, Tick).unwrap();
                if (t - 1) % u64::from(b) == 0 {
                    assert_eq!(next.task, Some(1));
                    next = s.select(t, Complete).unwrap()
                }
                if (t - 1) % u64::from(a) == 0 {
                    assert_eq!(next.task, Some(0));
                    next = s.select(t, Complete).unwrap()
                }
                assert_eq!(next.task, None);
            }
        }
    }
}
