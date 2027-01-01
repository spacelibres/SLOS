use slos_rt::dsss::burst::{lab::*, *};
#[test]
fn records() {
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let samples = fill(&mut buf, i).unwrap();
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
