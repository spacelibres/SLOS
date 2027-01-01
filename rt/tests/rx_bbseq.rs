use slos_rt::{
    c6_bbseq::{self, Audit, ENABLE, GATE_WORDS, OBSERVED},
    c6_sync,
};

fn sample(i: usize, reverse: bool, base: u32) -> [u32; GATE_WORDS] {
    let on = if i == 1 || i == 2 {
        base | ENABLE
    } else {
        base
    };
    let mut g = [on; GATE_WORDS];
    g[0] = base;
    g[1] = base;
    g[12] = base;
    g[13] = 250;
    if (i == 1 && reverse) || (i == 2 && !reverse) {
        g[4] = base;
    }
    g
}
fn audit(g: [u32; GATE_WORDS], window: usize, mode: &str) -> Option<Audit> {
    let seq = format!("BBSEQ {window} {}", g.map(|x| x.to_string()).join(" "));
    let input = format!("BBIN {window} 1 2 3 4 5 6 7 8 11 12 13 14 15 16 17 18");
    c6_bbseq::verify([&seq, &input], mode, window)
}
#[test]
fn two_orders_distinguish_identical_endpoints() {
    for (reverse, mode, other) in [(false, "bbseq6", "bbrev6"), (true, "bbrev6", "bbseq6")] {
        for initial in [0, OBSERVED & !ENABLE, !ENABLE] {
            for i in 0..4 {
                let g = sample(i, reverse, initial);
                let s = audit(g, i, mode).unwrap();
                assert_eq!(s.before, [1, 2, 3, 4, 5, 6, 7, 8]);
                assert_eq!(s.stopped, [11, 12, 13, 14, 15, 16, 17, 18]);
                assert_eq!(s.edge, g[4] != g[5]);
                assert_eq!(audit(g, i, other).is_some(), matches!(i, 0 | 3));
            }
        }
    }
}
#[test]
fn reject_changed_unrelated_bits_wrong_restore_and_missing_polls() {
    for i in 1..=2 {
        let expected = sample(i, false, 0);
        for j in 0..GATE_WORDS {
            for bit in 0..32 {
                let mut altered = expected;
                altered[j] ^= 1 << bit;
                assert!(audit(altered, i, "bbseq6").is_none(), "{i}/{j}/{bit}");
            }
        }
    }
    assert!(audit(sample(1, false, 0), 1, "analog6").is_none());
    assert!(audit(sample(3, false, 0), 4, "bbseq6").is_none());
}
#[test]
fn full_gate_must_agree_with_both_independent_views() {
    let s = audit(sample(2, false, 0x800), 2, "bbseq6").unwrap();
    let mut c = [0; 9];
    c[5] = 0x802;
    c[6] = 0x802;
    assert!(s.matches_boundary(c));
    c[6] = 2;
    assert!(!s.matches_boundary(c));
    let mut pair = [0; 8];
    pair[1] = 8192;
    assert!(!s.matches_analog(pair, 0));
    pair[5] = 8192;
    assert!(s.matches_analog(pair, 4));
    assert!(!s.matches_analog(pair, 5));
}
#[test]
fn reset_is_only_valid_in_first_unpowered_window() {
    let mut rows = [
        "BBGATE 0 0 256 0 0 0 0 0 2 2",
        "BBPRE 0 0 0 0 0 0 0 0 0 0 0",
        "BBPOST 0 0 0 0 0 0 0 0 0 0 0",
    ];
    assert!(c6_sync::verify_sequence(rows, 0).is_some());
    assert!(c6_sync::verify_hold(rows, 0).is_none());
    rows[0] = "BBGATE 0 0 256 0 14 14 0 0 2 2";
    assert!(c6_sync::verify_sequence(rows, 0).is_none());
    rows[0] = "BBGATE 0 0 0 0 0 0 0 0 2 2";
    assert!(c6_sync::verify_sequence(rows, 0).is_none());
    assert!(c6_sync::verify_hold(rows, 0).is_some());
}
