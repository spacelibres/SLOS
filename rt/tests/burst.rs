use slos_rt::dsss::burst::{lab::*, *};
#[test]
fn records() {
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let samples = fill(&mut buf, i).unwrap();
        assert!(check_with(samples, i, true), "ranked {i}");
        assert!(
            check(samples, i),
            "case {i} {:?}",
            acquire(samples, Clock::M16)
        );
    }
}
#[test]
fn reject() {
    let mut buf = [[0; 2]; SIZE];
    let input = fill(&mut buf, 3).unwrap();
    for n in [0, 500, 576, 9000] {
        assert!(acquire(&input[..n], Clock::M16).is_err());
    }
    assert!(acquire(input, Clock::M40).is_err());
    assert!(verify("BURST 0 65535 1024 64").is_some());
    for line in [
        "BURST 0 65534 1024 64",
        "BURST 0 65535 1025 64",
        "BURST 1 65535 1024 64",
        "BURST 0 65535 0 0",
    ] {
        assert!(verify(line).is_none())
    }
}

#[test]
fn comparison() {
    let good = "SEARCH 0 65535 120 40 10 65535 48 16 4";
    assert_eq!(timing(good).unwrap()[1], [65535, 48, 16, 4]);
    for (p, q) in [
        ("120", "121"),
        ("65535", "65534"),
        ("40 10", "41 10"),
        ("16 4", "16 0"),
        ("48 16", "11 16"),
        ("16 4", "16 49"),
    ] {
        assert!(timing(&good.replace(p, q)).is_none());
    }
}
#[test]
fn boundary() {
    let mut buf = [[0; 2]; SIZE];
    for level in [i8::MIN, 0, i8::MAX] {
        buf.fill([level, level]);
        for rate in [Clock::M16, Clock::M22, Clock::M40, Clock::M80] {
            assert!(acquire_fast(&buf, rate).is_err());
            assert!(acquire_fast(&buf[..575], rate).is_err());
        }
    }
    let record = fill(&mut buf, 0).unwrap();
    for n in [576, 3072, 6400, 9000] {
        assert!(acquire_fast(&record[..n], Clock::M16).is_err());
    }
}
