use slos_rt::c6_domain::{ANCHOR, PHASES, RANGE, RECORDS, WORDS, compare, plan, verify};
use slos_rt::window::signed10;

fn encode(hi: i32, lo: i32) -> u32 {
    ((hi as u32 & 1023) << 10) | (lo as u32 & 1023)
}
fn series() -> [u32; WORDS] {
    let mut seed = 0x31d009a1u32;
    core::array::from_fn(|_| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        encode(
            ((seed >> 12) & 255) as i32 - 134,
            ((seed >> 20) & 127) as i32 - 32,
        )
    })
}
fn sums(v: &[u32]) -> [u32; 3] {
    let mut u = 0i64;
    let mut w = 0i64;
    let mut p = 0i64;
    for &word in v {
        let h = i64::from(signed10(word >> 10));
        let l = i64::from(signed10(word));
        u += h;
        w += l;
        p += h * h + l * l;
    }
    [u as u32, w as u32, p as u32]
}
fn registers([u, w, p]: [u32; 3]) -> [u32; 3] {
    [u.wrapping_mul(64), w.wrapping_mul(64), p / 8]
}
#[test]
fn rolling_match_requires_length_order_and_energy() {
    let stream = series();
    for field in [1024, 4096] {
        let n = field + 1;
        for start in [0, 1, ANCHOR, RANGE] {
            let input = sums(&stream[start..start + n]);
            let regs = registers(input);
            let check = |r| compare(&stream, field as u32, true, r).unwrap();
            let row = check(regs);
            assert_eq!(row[..3], sums(&stream));
            assert_eq!(row[3..6], sums(&stream[ANCHOR..ANCHOR + n]));
            assert_eq!(row[6..9], input);
            assert_eq!(row[9..11], [start as u32, 1]);
            assert_eq!(row[13..15], [0, 0]);
            assert_eq!(row[16], 1025);
            let [u, w, p] = regs;
            assert_eq!(check([w, u, p])[13], 1);
            assert_eq!(check([w, u, p])[10], 0);
            assert_eq!(check([u, w, p + 1])[10], 0);
            let short = check(registers(sums(&stream[start..start + field])));
            assert_eq!([short[10], short[14]], [0, 1]);
        }
    }
}
#[test]
fn reject_bad_bank_and_unready_data() {
    let mut v = series();
    for n in [0, 1023, 4097, u32::MAX] {
        assert!(compare(&v, n, false, [0; 3]).is_none());
    }
    assert!(compare(&v[..WORDS - 1], 4096, true, [0; 3]).is_none());
    assert!(compare(&v, 1024, false, [0, 0, 1]).is_none());
    assert!(compare(&v, 1024, true, [1, 0, 0]).is_none());
    let idle = compare(&v, 1024, false, [0; 3]).unwrap();
    assert_eq!(idle[6..], [0; 11]);
    v[WORDS - 1] |= 1 << 20;
    assert!(compare(&v, 1024, true, [0; 3]).is_none());
}
#[test]
fn ambiguous_constant_and_extreme_power() {
    for val in [-512, -63, 0, 511] {
        let v = [encode(val, val); WORDS];
        for field in [1024, 4096] {
            let regs = registers(sums(&v[..=field]));
            let a = compare(&v, field as u32, true, regs).unwrap();
            assert_eq!(a[10], 1025);
            assert_eq!(a[13], 1025);
            assert_eq!(a[14], if val == 0 { 1025 } else { 0 });
            assert_eq!(a[2], (2 * 8192 * val as i64 * val as i64) as u32);
        }
    }
}
#[test]
fn balanced_order_and_strict_replay() {
    assert!(plan(PHASES, 0).is_none());
    assert!(plan(0, RECORDS).is_none());
    for i in 0..RECORDS {
        let (_, a, _) = plan(0, i).unwrap();
        assert_eq!(a + plan(3, i).unwrap().1, 3);
    }
    for log in [
        include_str!("../../verification/v31/c6-domain.txt"),
        include_str!("../../verification/v31/c6-domain2.txt"),
    ] {
        let rows: Vec<_> = log.lines().skip(1).take(3 * PHASES * RECORDS).collect();
        let a = verify(rows.iter().copied()).unwrap();
        assert_eq!(a.completions, [0, 48, 48, 48]);
        assert_eq!(a.varying, 48);
        assert!(verify(rows.iter().copied().skip(1)).is_none());
        assert!(verify(rows.iter().copied().chain(["extra"])).is_none());
        assert_eq!(
            log.lines().nth(1 + rows.len()).unwrap(),
            a.summary().to_string()
        );
        for i in [0, 1, 2, 39, 40, 41, 42, 43, 44] {
            let mut corrupt = rows.clone();
            corrupt.swap(i, i + 3);
            assert!(verify(corrupt.iter().copied()).is_none());
            for field in 1..=17 {
                let mut cols: Vec<_> = rows[i].split_ascii_whitespace().collect();
                cols[field] = if i == 44 && field <= 9 && field % 3 != 0 {
                    "2147483648"
                } else {
                    "4294967295"
                };
                let bad = cols.join(" ");
                let mut v = rows.clone();
                v[i] = &bad;
                assert!(verify(v.into_iter()).is_none(), "row {i} col {field}");
            }
        }
    }
}
