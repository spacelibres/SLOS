use slos_rt::{
    c6_analog::pure,
    c6_clock::active,
    c6_queue::{reference58, reference61},
};
const REF: &str = include_str!("../../verification/v61/reference.txt");
const PURE: &str = include_str!("../../verification/v61/c6-analog6.txt");

#[test]
fn enforce_window_power_clocks_and_identity() {
    for (i, line) in PURE.lines().skip(1).take(20).enumerate() {
        let pair = pure(line, i).unwrap();
        assert_eq!(
            active("analog6", i / 5),
            active("fe6", if (5..15).contains(&i) { 2 } else { i / 5 })
        );
        assert_eq!(pair[1] & 15, if (5..15).contains(&i) { 14 } else { 0 });
        assert!(pure(line, (i + 1) % 20).is_none());
        assert!(pure(&format!("{line} 0"), i).is_none());
        for j in 0..8 {
            let mut changed = pair;
            changed[j] ^= 1 << 31;
            let bad = format!("ANALOG {i} {}", changed.map(|v| v.to_string()).join(" "));
            assert!(pure(&bad, i).is_none());
        }
    }
    assert!(pure("ANALOG 20 0 0 0 0 0 0 0 0", 20).is_none());
}

#[test]
fn distinguish_live_bits_from_control_mismatch() {
    let row = |a, b, c, d| format!("ANALOG 5 16384 12302 0 3195071 {a} {b} {c} {d}");
    assert!(pure(&row(81920, 12302, 262143, 3194880), 5).is_some());
    for invalid in [
        row(16385, 12302, 0, 3195071),
        row(16384, 12303, 0, 3195071),
        row(16384, 12302, 262144, 3195071),
        row(16384, 12302, 0, 3195327),
    ] {
        assert!(pure(&invalid, 5).is_none());
    }
}

#[test]
fn require_separate_bracketed_passive_reference() {
    let (rx, counts, pairs) = reference61(REF).unwrap();
    assert_eq!(rx.target, [14, 207, 207, 0, 8]);
    assert_eq!(
        counts.map(|r| [r[0], r[1]]),
        [[0, 0], [1, 1], [3, 3], [14, 14]]
    );
    // Already high before the listener. Never sufficient for frame detection.
    assert!(pairs.iter().all(|p| p[0] >> 16 == 1 && p[4] >> 16 == 1));
    assert!(reference58(REF).is_none());
    for (from, to) in [
        ("END REF61", "END REF58"),
        ("ANALOG 2", "ANALOG 1"),
        ("8207", "8206"),
        ("COUNT 3 14 14", "COUNT 3 15 15"),
        ("ANALOG 0", "ANALOG 0 0"),
    ] {
        let bad = REF.replacen(from, to, 1);
        assert_ne!(bad, REF);
        assert!(reference61(&bad).is_none());
    }
}
