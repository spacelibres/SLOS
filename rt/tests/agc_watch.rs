use slos_rt::{
    c6_agc_watch::{COUNT, WORDS, control, gate, parse, push},
    c6_rx_switch::Profile,
};

#[test]
fn isolate_only_the_gate() {
    assert_eq!(gate(false) ^ gate(true), 1 << 6);
    assert_eq!(control(false) ^ control(true), 1 << 5);
    for i in 0..4 {
        let expected = matches!(i, 1 | 2).then_some(Profile::Configured);
        assert_eq!(Profile::from_window("track6", i), expected);
    }
}

#[test]
fn unsigned_projection_threshold_and_count_limit() {
    let mut row = [0; WORDS];
    for i in 0..COUNT {
        let code = if i % 2 == 0 { 69 } else { 70 };
        push(&mut row, 0xfff80fff | (code << 12), false);
    }
    push(&mut row, 0, true);
    assert_eq!(row, [7500, 69, 70, 69, 70, 7499, 3750, 0]);
    assert_eq!(parse("AGCW 2 7500 69 70 69 70 7499 3750 0", 2), Some(row));
    let mut held = [0; WORDS];
    for _ in 0..COUNT {
        push(&mut held, u32::MAX, true);
    }
    assert_eq!(parse("AGCW 1 7500 127 127 127 127 0 0 7500", 1), Some(held));
}

#[test]
fn reject_impossible_or_truncated_watch() {
    for bad in [
        "1 7500 127 127 127 127 0 0 0",
        "2 7499 0 0 0 0 0 7499 0",
        "2 7500 0 128 0 128 1 1 0",
        "2 7500 1 3 2 2 2 7500 0",
        "2 7500 0 127 0 127 0 100 0",
        "2 7500 1 127 1 127 1 0 0",
        "2 7500 127 127 127 127 0 0",
        "2 7500 127 127 127 127 0 0 0 0",
    ] {
        assert!(parse(&format!("AGCW {bad}"), 2).is_none());
    }
}
