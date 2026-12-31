use slos_rt::{
    phy::{
        Bootstrap,
        Failure::{self, *},
        screen, trial,
    },
    protection::{Resource, Role},
};
const REF: u32 = 40_000_000;

#[test]
fn supervisor_only() {
    for r in [
        Role::Supervisor,
        Role::Capture,
        Role::Packet,
        Role::Audit,
        Role::Idle,
    ] {
        assert_eq!(r.permits(Resource::PhyBootstrap), r == Role::Supervisor)
    }
}

#[test]
fn median_rounding_and_spread() {
    let r = screen([292478, 292410, 292446], REF).unwrap();
    assert_eq!(r.edges, [292410, 292446, 292478]);
    assert_eq!(r.slow_hz, 140060);
    assert!(screen([300000, 300000, 303000], REF).is_ok());
    assert_eq!(screen([300000, 300000, 303001], REF), Err(Spread));
}

#[test]
fn count_and_frequency_boundaries() {
    for e in [
        [0, 0, 0],
        [0, 1, 2],
        [u32::MAX; 3],
        [170666; 3],
        [512001; 3],
    ] {
        assert_eq!(screen(e, REF), Err(Range))
    }
    assert_eq!(screen([512000; 3], REF).unwrap().slow_hz, 80000);
    assert_eq!(screen([170667; 3], REF).unwrap().slow_hz, 240000);
    assert_eq!(screen([1; 3], 0), Err(Range));
    assert_eq!(screen([1; 3], u32::MAX), Err(Range));
}

struct Fake {
    fail: usize,
    calls: String,
    restore: bool,
    edges: u32,
}
impl Fake {
    fn new(fail: usize) -> Self {
        Self {
            fail,
            calls: String::new(),
            restore: true,
            edges: 300000,
        }
    }
    fn step(&mut self, c: char) -> bool {
        self.calls.push(c);
        self.calls.len() != self.fail
    }
}
impl Bootstrap for Fake {
    fn idle(&self) -> bool {
        self.fail != 0
    }
    fn power(&mut self) -> bool {
        self.step('P')
    }
    fn clock(&mut self) -> bool {
        self.step('C')
    }
    fn reset(&mut self) -> bool {
        self.step('R')
    }
    fn de_isolate(&mut self) -> bool {
        self.step('I')
    }
    fn count(&mut self) -> Option<u32> {
        self.step('N').then_some(self.edges)
    }
    fn restore(&mut self) -> bool {
        self.calls.push('X');
        self.restore
    }
}

#[test]
fn reject_without_writes_then_roll_back_every_partial_transaction() {
    let cases: [(Failure, &str); 8] = [
        (Busy, ""),
        (Power, "PX"),
        (Clock, "PCX"),
        (Reset, "PCRX"),
        (Isolation, "PCRIX"),
        (Counter, "PCRINX"),
        (Counter, "PCRINNX"),
        (Counter, "PCRINNNX"),
    ];
    for (i, (fault, trace)) in cases.into_iter().enumerate() {
        let mut port = Fake::new(i);
        assert_eq!(trial(&mut port, REF), Err(fault));
        assert_eq!(port.calls, trace)
    }
}

#[test]
fn restore_takes_precedence_even_after_success() {
    for i in 1..=8 {
        let mut port = Fake::new(i);
        port.restore = false;
        assert_eq!(trial(&mut port, REF), Err(Restore));
        assert!(port.calls.ends_with('X'))
    }
}

#[test]
fn failed_screen_also_restores_and_retry_starts_from_idle() {
    let mut port = Fake::new(8);
    port.edges = 0;
    assert_eq!(trial(&mut port, REF), Err(Range));
    assert_eq!(port.calls, "PCRINNNX");
    port.edges = 300000;
    assert!(trial(&mut port, REF).is_ok());
    assert_eq!(port.calls, "PCRINNNXPCRINNNX");
}

#[test]
fn observation_requires_every_precondition_and_clock_check() {
    use slos_rt::phy::trial_with;
    for i in 0..=8 {
        let mut port = Fake::new(i);
        if i == 8 {
            port.edges = 0
        }
        assert!(trial_with(&mut port, REF, || panic!("premature observation")).is_err());
    }
}
#[test]
fn observe_once_and_discard_on_restore_failure() {
    use slos_rt::phy::trial_with;
    for restore in [false, true] {
        let mut port = Fake::new(8);
        port.restore = restore;
        let mut calls = 0;
        let result = trial_with(&mut port, REF, || {
            calls += 1;
            17
        });
        assert_eq!(calls, 1);
        assert_eq!(port.calls, "PCRINNNX");
        assert_eq!(
            result.map(|(_, v)| v),
            if restore { Ok(17) } else { Err(Restore) }
        );
    }
}
