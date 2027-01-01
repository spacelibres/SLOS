use slos_rt::c6_sync::{clock, verify, verify_clock};

#[test]
fn ckgen_only_accept_exact_phase_power_and_full_poll_count() {
    for (i, values) in [
        [0, 0, 0, 0, 250],
        [10, 10, 10, 10, 250],
        [10, 14, 14, 10, 250],
        [0, 0, 0, 0, 250],
    ]
    .into_iter()
    .enumerate()
    {
        let render = |[a, b, c, d, e]: [u32; 5]| format!("CKGEN {i} {a} {b} {c} {d} {e}");
        let valid = render(values);
        assert_eq!(clock(&valid, i), Some(values));
        assert!(clock(&valid, (i + 1) % 4).is_none());
        assert!(clock(&format!("{valid} 0"), i).is_none());
        for field in 0..5 {
            for bit in 0..32 {
                let mut corrupt = values;
                corrupt[field] ^= 1 << bit;
                assert!(clock(&render(corrupt), i).is_none());
            }
        }
    }
    assert!(clock("CKGEN 4 0 0 0 0 250", 4).is_none());
}

#[test]
fn no_power_and_reset_confounding() {
    let pre = "BBPRE 2 0 0 0 0 0 0 0 0 0 0";
    let post = "BBPOST 2 0 0 0 0 0 0 0 0 0 0";
    for held in [0, 256] {
        for start in 0..16 {
            for end in 0..16 {
                let controls = format!("BBGATE 2 0 {held} 0 {start} {end} 2 2 2 2");
                let lines = [controls.as_str(), pre, post];
                assert_eq!(
                    verify_clock(lines, 2).is_some(),
                    (held, start, end) == (0, 14, 14)
                );
                assert_eq!(
                    verify(lines, 2).is_some(),
                    (held, start, end) == (256, 10, 10)
                );
            }
        }
    }
}
