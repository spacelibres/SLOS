use slos_gp::{Reply, Service, watchdog::FeedGate};
use slos_ipc::{Channel, Sample};
#[test]
fn fresh_counter_cannot_hide_supervision_gap() {
    let mut bus = Channel::default();
    let (mut tx, rx) = bus.split();
    let mut gp = Service::new(rx, 1, 50_000, 0, 100_000);
    assert!(tx.try_publish(Sample {
        core: 1,
        number: 12,
        start_us: 99_999,
        adc: 0,
        max_late_us: 0,
        missed: 0,
        dropped: 0
    }));
    gp.supervise(100_000);
    assert!(!gp.live());
    for cmd in [
        b"HEALTH".as_slice(),
        b"STATUS",
        b"KERNEL",
        b"BENCH",
        b"OBJECTS",
        b"CAPTURE",
        b"PROFILE",
        b"TIMING",
        b"FRAME",
        b"READ",
    ] {
        for &ch in cmd {
            assert!(gp.dispatch(ch, || panic!()).is_none())
        }
        assert_eq!(gp.dispatch(b'\n', || panic!()), Some(Reply::Offline));
    }
}
#[test]
fn independent_jobs_and_time_window() {
    let mut g = FeedGate::new(0);
    assert!(!g.allow(19_999, true, [1, 1]));
    assert!(g.allow(20_000, true, [1, 1]));
    assert!(!g.allow(40_000, true, [2, 1]));
    assert!(!g.allow(50_000, true, [1, 2]));
    assert!(g.allow(119_999, true, [2, 2]));
    assert!(!g.allow(219_999, true, [3, 3]));
    assert!(g.tripped());
    assert!(!g.allow(220_000, true, [4, 4]));
}
#[test]
fn gate_latches_on_regression_or_loss() {
    for (t, live) in [(1, false), (0, true)] {
        let mut g = FeedGate::new(1);
        assert!(!g.allow(t, live, [1, 1]));
        assert!(!g.allow(20_002, true, [2, 2]));
        assert!(g.tripped());
    }
}
#[test]
fn watchdog_counter_wrap() {
    let mut g = FeedGate::new(0);
    assert!(g.allow(20_000, true, [u32::MAX; 2]));
    assert!(g.allow(40_000, true, [0; 2]));
}
#[test]
fn offline_discloses_only_identity_and_fault_class() {
    let mut bus = Channel::default();
    let (_, rx) = bus.split();
    let mut gp = Service::new(rx, 1, 50_000, 0, 100_000);
    let mut request = |cmd: &[u8], offline: bool| {
        if offline {
            gp.supervise(100_000)
        }
        for &c in cmd {
            assert!(gp.dispatch(c, || panic!()).is_none())
        }
        gp.dispatch(b'\n', || panic!()).unwrap()
    };
    assert_eq!(request(b"BENCH", false), Reply::Bench);
    for offline in [false, true] {
        assert_eq!(request(b"FAULT", offline), Reply::Fault);
        assert_eq!(request(b"HELLO", offline), Reply::Hello);
        for bad in [
            b"FAULT 0".as_slice(),
            b"RESET",
            b"CLEAR",
            b"GRANT",
            b"FEED",
            b"BENCH\0",
        ] {
            assert_eq!(request(bad, offline), Reply::Denied);
        }
    }
    assert_eq!(request(b"BENCH", true), Reply::Offline);
}
#[test]
fn test_ingress_is_confined_to_live_lab() {
    let mut bus = Channel::default();
    let (_, rx) = bus.split();
    let mut service = Service::new(rx, 1, 50_000, 0, 100_000);
    for online in [true, false] {
        if !online {
            service.supervise(100_000);
        }
        let reply = b"IQTEST\n"
            .iter()
            .find_map(|b| service.dispatch(*b, || panic!()));
        #[cfg(feature = "iq-lab")]
        assert_eq!(
            reply,
            Some(if online {
                Reply::IqTest
            } else {
                Reply::Offline
            })
        );
        #[cfg(not(feature = "iq-lab"))]
        assert_eq!(reply, Some(Reply::Denied));
    }
}
