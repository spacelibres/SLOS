use slos_gp::{Reply::*, Service};
use slos_ipc::{Channel, Sample};
fn request(g: &mut Service<'_>, bytes: &[u8], now: u64) -> slos_gp::Reply {
    for &b in bytes {
        assert_eq!(g.dispatch(b, || panic!()), None)
    }
    g.dispatch(b'\n', || now).unwrap()
}
fn sample(number: u64) -> Sample {
    Sample {
        number,
        core: 1,
        start_us: 7,
        adc: 52,
        max_late_us: 0,
        missed: 0,
        dropped: 0,
    }
}

#[test]
fn allowlist_and_resynchronization() {
    let mut c = Channel::default();
    let (mut tx, rx) = c.split();
    let mut gp = Service::new(rx, 1, 5, 0, 100);
    assert!(tx.try_publish(sample(1)));
    for b in 0u8..=255 {
        if b == b'\n' {
            continue;
        }
        assert_eq!(request(&mut gp, &[b, b'R', b'E', b'A', b'D'], 9), Denied);
    }
    for cmd in [
        &b"HELLO\r"[..],
        b"",
        b"READ ",
        b"RF",
        b"MEM",
        b"TX",
        b"READAAAAAAAAAAAAAAAAAAAAAAREAD",
    ] {
        assert_eq!(request(&mut gp, cmd, 9), Denied);
    }
    assert_eq!(request(&mut gp, b"HELLO", 9), Hello);
    assert_eq!(request(&mut gp, b"READ", 12), Data(sample(1)));
    assert_eq!(request(&mut gp, b"READ", 12), Empty);
}
#[test]
fn reject_wrong_source_replay_stale_and_future() {
    let mut c = Channel::default();
    let (mut tx, rx) = c.split();
    let mut gp = Service::new(rx, 1, 5, 0, 100);
    for (s, now, r) in [
        (
            Sample {
                core: 0,
                ..sample(1)
            },
            10,
            Invalid,
        ),
        (sample(1), 6, Invalid),
        (sample(1), 13, Stale),
        (sample(1), 9, Invalid),
        (sample(2), 10, Data(sample(2))),
    ] {
        assert!(tx.try_publish(s));
        assert_eq!(request(&mut gp, b"READ", now), r)
    }
}
#[test]
fn detect_stall_and_clock_fault_even_with_unread_data() {
    for fault_time in [9, 110] {
        let mut c = Channel::default();
        let (mut tx, rx) = c.split();
        let mut gp = Service::new(rx, 1, 1000, 0, 100);
        assert!(tx.try_publish(sample(1)));
        gp.supervise(10);
        assert_eq!(request(&mut gp, b"HEALTH", 10), Progress(1));
        gp.supervise(fault_time);
        assert!(!tx.try_publish(sample(2)));
        gp.supervise(120);
        assert_eq!(request(&mut gp, b"READ", 120), Offline);
        assert_eq!(request(&mut gp, b"HEALTH", 120), Offline);
        assert_eq!(request(&mut gp, b"HELLO", 120), Hello);
    }
}

#[test]
fn phy_is_read_only_and_lab_only() {
    let mut bus = Channel::default();
    let (_, rx) = bus.split();
    let mut service = Service::new(rx, 1, 5, 0, 100);
    #[cfg(feature = "phy-lab")]
    assert_eq!(request(&mut service, b"PHY", 0), Phy);
    #[cfg(not(feature = "phy-lab"))]
    assert_eq!(request(&mut service, b"PHY", 0), Denied);
    for command in [b"PHYSTART".as_slice(), b"PHYRESET", b"TX", b"CAL", b"TUNE"] {
        assert_eq!(request(&mut service, command, 1), Denied)
    }
    service.supervise(100);
    #[cfg(feature = "phy-lab")]
    assert_eq!(request(&mut service, b"PHY", 100), Offline);
    #[cfg(not(feature = "phy-lab"))]
    assert_eq!(request(&mut service, b"PHY", 100), Denied);
}

#[test]
fn dump_keys_are_cached_diagnostics_only() {
    let mut bus = Channel::default();
    let (_, rx) = bus.split();
    let mut service = Service::new(rx, 1, 5, 0, 100);
    let keys = [
        b"DUMP".as_slice(),
        b"DUMPBUS",
        b"DUMPMEM",
        b"DUMPMID",
        b"DUMPFAST",
    ];
    for key in keys {
        #[cfg(feature = "dump-lab")]
        assert_eq!(
            request(&mut service, key, 0),
            Dump(keys.iter().position(|k| *k == key).unwrap())
        );
        #[cfg(not(feature = "dump-lab"))]
        assert_eq!(request(&mut service, key, 0), Denied);
    }
    for key in [
        b"DUMPSTART".as_slice(),
        b"DUMP 1",
        b"DUMPFASTX",
        b"SETLO",
        b"TRIGGER",
        b"WRITEREG",
    ] {
        assert_eq!(request(&mut service, key, 1), Denied);
    }
    service.supervise(100);
    for key in keys {
        #[cfg(feature = "dump-lab")]
        assert_eq!(request(&mut service, key, 100), Offline);
        #[cfg(not(feature = "dump-lab"))]
        assert_eq!(request(&mut service, key, 100), Denied);
    }
}

#[test]
fn rx_key_space_is_closed_and_offline_safe() {
    let mut bus = Channel::default();
    let (_, rx) = bus.split();
    let mut service = Service::new(rx, 1, 5, 0, 100);
    for k in [
        b"RX".as_slice(),
        b"RXSTART",
        b"RXDSET 0",
        b"RXGSET 1",
        b"RXHLOW 1",
        b"RXLONG 1",
        b"GAIN",
        b"RXRESTART",
        b"RXD0L",
        b"RXDTESTX",
        b"RXREBOOT 1",
        b"RXON 1",
        b"RXPATHX",
        b"rxon",
        b"PBUS",
        b"SETGAIN",
    ] {
        assert_eq!(request(&mut service, k, 0), Denied);
    }
    #[cfg(feature = "rx-lab")]
    for (i, key) in slos_gp::RX_KEYS.into_iter().enumerate() {
        assert_eq!(request(&mut service, key.as_bytes(), 0), Dump(i + 5));
    }
    #[cfg(not(feature = "rx-lab"))]
    for key in [
        b"RXPATH".as_slice(),
        b"RXON",
        b"RXSTATS",
        b"RXDAL",
        b"RXREBOOT",
        b"RXDSET",
    ] {
        assert_eq!(request(&mut service, key, 0), Denied);
    }
    service.supervise(100);
    #[cfg(feature = "rx-lab")]
    for key in slos_gp::RX_KEYS {
        assert_eq!(request(&mut service, key.as_bytes(), 100), Offline);
    }
}

#[test]
fn ring_cache_has_no_mutating_or_offline_entry() {
    let mut bus = Channel::default();
    let (_, rx) = bus.split();
    let mut service = Service::new(rx, 1, 5, 0, 100);
    for key in [
        b"RG".as_slice(),
        b"RGSTART",
        b"RGRUN 1",
        b"RGTIMEX",
        b"RGSET",
        b"RGRUN0",
        b"RGSEGQ",
        b"RGSEG0",
        b"RGFAST 1",
        b"RGSLOWC",
        b"RGBENCHX",
        b"RGLONG 1",
        b"RGSTARTLONG",
        b"RGMISSSET",
        b"RGFEED",
        b"RGBACK 1",
    ] {
        assert_eq!(request(&mut service, key, 0), Denied);
    }
    #[cfg(feature = "ring-lab")]
    for (n, k) in slos_gp::RING_KEYS.into_iter().enumerate() {
        assert_eq!(
            request(&mut service, k.as_bytes(), 1),
            Dump(slos_gp::RING_BASE + n)
        );
    }
    #[cfg(not(feature = "ring-lab"))]
    assert_eq!(request(&mut service, b"RGRUN", 1), Denied);
    service.supervise(100);
    #[cfg(feature = "ring-lab")]
    for key in slos_gp::RING_KEYS {
        assert_eq!(request(&mut service, key.as_bytes(), 100), Offline)
    }
}

#[test]
#[cfg(feature = "delivery-lab")]
fn delivery_exposes_only_the_six_supported_diagnostics() {
    assert_eq!(
        slos_gp::RING_KEYS,
        [
            "RGPATH",
            "RGLONG",
            "RGLONGTIME",
            "RGLONGEDGE",
            "RGCOUNTS",
            "RGSTAMPS"
        ]
    );
}
