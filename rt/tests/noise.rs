use slos_rt::{
    c6_agc_watch::COUNT,
    c6_noise::{FIRST, MASK, Row, SECOND, WORDS, parse, projection, push, stages},
};
fn record(r: Row, i: usize) -> String {
    format!("NOISE {i} {}", r.map(|x| x.to_string()).join(" "))
}
#[test]
fn noise_independent_of_upper_7_bits() {
    for code in 0..128 {
        for raw in 0..4096 {
            let w = 0xfff80000 | code << 12 | raw;
            assert_eq!(projection(w), (raw / 4) as i32 - 1024);
            let mut r = [0; WORDS];
            push(&mut r, w, 0);
            assert_eq!(&r[6..10], &[raw; 4]);
        }
    }
}
#[test]
fn stages_and_restoration_preserve_unrelated_and_existing_bits() {
    for other in [0, !MASK, 0x55555555 & !MASK] {
        for held in [0, FIRST, SECOND, MASK] {
            let initial = other | held;
            let s = stages(initial, true);
            assert_eq!(stages(initial, false), [initial; 5]);
            assert_eq!(
                s,
                [
                    initial,
                    initial | FIRST,
                    other | MASK,
                    other | MASK,
                    initial
                ]
            );
            assert_eq!(s[2] & !(MASK & !initial), initial);
        }
    }
}
#[test]
fn reject_drift_bad_stage_or_damaged_statistics() {
    let mut r = [0; WORDS];
    r[..5].copy_from_slice(&stages(4, true));
    for i in 0..COUNT {
        push(&mut r, if i % 2 == 0 { 4095 } else { 0 }, 4 | MASK);
    }
    assert_eq!(parse(&record(r, 2), 2), Some(r));
    assert_eq!(&r[5..], &[7500, 0, 4095, 4095, 0, 7499, 0, 4095]);
    for (k, v) in [
        (0, 5),
        (1, 4),
        (2, 4),
        (3, 0),
        (4, 0),
        (5, 7499),
        (6, 1),
        (7, 4096),
        (8, 4096),
        (9, 4096),
        (10, 7500),
        (11, 1),
        (12, 4094),
    ] {
        let mut bad = r;
        bad[k] = v;
        assert!(parse(&record(bad, 2), 2).is_none());
    }
    assert!(parse(&record(r, 1), 1).is_none());
    let mut flat = [0; WORDS];
    for _ in 0..COUNT {
        push(&mut flat, 3800, 0);
    }
    assert_eq!(parse(&record(flat, 1), 1), Some(flat));
}
