use slos_rt::c6_rx_iq::{Correction, FIELDS};

#[test]
fn two_pass_residual_arithmetic_matches_signed_low_byte_for_each_axis() {
    let signed = |n: i32| (n + 128).rem_euclid(256) - 128;
    for x in 0..=255u8 {
        let first = Correction::bounded(signed(x.into()), signed(-i32::from(x)));
        let [a, b] = first.codes();
        for y in 0..=255u8 {
            let second = Correction::bounded(
                signed(i32::from(a) + i32::from(y)),
                signed(i32::from(b) - i32::from(y)),
            );
            assert_eq!(
                Correction::from_residuals([[x, x], [y, y]]),
                [first, second]
            );
        }
    }
    let steps = Correction::from_residuals([[254, 1], [3, 255]]);
    assert_eq!(steps.map(Correction::codes), [[-2, -1], [1, 0]]);
}

#[test]
fn all_encoded_rx_iq_pairs_preserve_every_control_and_tx_bit() {
    let mut valid = 0;
    for raw in 0..8192u32 {
        let a = (raw & 63) as i32;
        let b = (raw >> 6) as i32;
        let code = raw << 16;
        let decoded = Correction::decode(code);
        if a == 32 || b == 64 {
            assert!(decoded.is_none());
            continue;
        }
        valid += 1;
        let correct = Correction::bounded(
            if a < 32 { a } else { a - 64 },
            if b < 64 { b } else { b - 128 },
        );
        assert_eq!(decoded, Some(correct));
        for base in [0, u32::MAX, 0x5a5a_a5a5, 0xa5a5_5a5a] {
            let merged = correct.merge(base);
            assert_eq!((merged ^ base) & !FIELDS, 0);
            assert_eq!(merged & FIELDS, code);
            assert_eq!(Correction::decode(merged), decoded);
        }
    }
    assert_eq!(valid, 63 * 127);
    assert_eq!(Correction::bounded(i32::MIN, i32::MAX).codes(), [-31, 63]);
    assert_eq!(Correction::bounded(i32::MAX, i32::MIN).codes(), [31, -63]);
}

use slos_rt::c6_digital::{self, Row};

fn encoded(row: Row) -> String {
    format!("INPUT 0 {}", row.map(|w| w.to_string()).join(" "))
}

#[test]
fn check_analog_projections_and_order() {
    let mut row = [0; 9];
    let mut a = [0; 8];
    for n in 0..4 {
        row[0] = 0x10000800 | (n & 2);
        row[5] = (n & 1) << 29;
        a[1] = n << 12;
        a[5] = a[1];
        let line = encoded(row);
        assert_eq!(c6_digital::input(&line, 0, a), Some(row));
        assert_eq!(c6_digital::input(&line, 1, a), None);
        for h in [1, 5] {
            for bit in [12, 13] {
                let mut altered = a;
                altered[h] ^= 1 << bit;
                assert!(c6_digital::input(&line, 0, altered).is_none());
            }
        }
        assert!(c6_digital::input(&(line + " 0"), 0, a).is_none());
    }
    assert!(c6_digital::input(&encoded([u32::MAX; 9]), 0, a).is_none());
}

#[test]
fn every_bit_requires_two_opposite_constant_groups() {
    for i in 0..9 {
        for bit in 0..32 {
            let mut rows = [[0; 9]; 4];
            for pattern in 0..16 {
                for (j, row) in rows.iter_mut().enumerate() {
                    row[i] = (pattern >> j & 1u32) << bit;
                }
                let mut expected = [0; 9];
                if matches!(pattern, 3 | 12) {
                    expected[i] = 1 << bit;
                }
                assert_eq!(
                    c6_digital::stable_difference(&rows[..2], &rows[2..]),
                    Some(expected)
                );
            }
        }
    }
    assert!(c6_digital::stable_difference(&[], &[[0; 9]]).is_none());
    assert!(c6_digital::stable_difference(&[[0; 9]], &[]).is_none());
}

// Synthetic transport cases derived from a historical REF61 log.
// These checks do not constitute evidence of live digital samples.
fn synthetic(n: usize) -> String {
    let mut log = String::new();
    for line in include_str!("../../verification/v64/reference.txt").lines() {
        if line.starts_with("TARGET ") {
            break;
        }
        log.push_str(line);
        log.push('\n');
        if let Some(tail) = line.strip_prefix("ANALOG ") {
            let j = tail.split_whitespace().next().unwrap();
            let gate = if j == "0" { 0 } else { 2 };
            log.push_str(&format!("INPUT {j} {gate} 0 0 0 0 0 0 0 0\n"));
        }
    }
    log.push_str(&format!(
        "TARGET 6 {n} 207 207 0 8\nIFACE 0 0 0 0 0 0 0 0 0 {n} 0 0 0 0 0 0 0\n"
    ));
    for i in 0..n.min(32) {
        log.push_str(&format!("CALL {i} 2 0 0 0 0 0 0 0 0\n"));
    }
    log + "END REF66\n"
}

#[test]
fn keep_bounded_callback_prefix_and_reject_spliced_receipts() {
    use slos_rt::c6_queue::{reference61, reference66};
    for n in [15, 32, 33, 100] {
        let log = synthetic(n);
        let (target, _, _, r) = reference66(&log).unwrap();
        assert_eq!(r.calls().len(), n.min(32));
        assert_eq!(target.target[0] as usize, n);
        assert!(reference61(&log).is_none());
        for (from, to) in [
            ("CALL 0 2", "CALL 0 0"),
            ("CALL 2 ", "CALL 1 "),
            ("INPUT 2 2", "INPUT 2 0"),
            ("END REF66", "END REF61"),
            ("END REF66", "CALL 32 2 0 0 0 0 0 0 0 0\nEND REF66"),
            ("COUNT 3 15 15", "COUNT 3 2 15"),
            ("CALL 14 2 0 0 0 0 0 0 0 0\n", ""),
        ] {
            let bad = log.replacen(from, to, 1);
            assert_ne!(log, bad);
            assert!(reference66(&bad).is_none(), "{from}");
        }
    }
}
