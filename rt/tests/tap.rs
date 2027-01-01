use slos_rt::c6_tap::*;
#[test]
fn periods() {
    let mut w = [0; 16384];
    assert_eq!(period(&w), 1);
    for p in [2, 3, 32, 64, 255, 256, 257] {
        for (i, t) in w.iter_mut().enumerate() {
            *t = (i % p) as u32;
        }
        assert_eq!(period(&w), if p <= 256 { p as u32 } else { 0 });
        w[16383] ^= 1;
        assert_eq!(period(&w), 0);
    }
}
#[test]
fn route() {
    let line = "TAP 18 3 8 8192 131075 20 2 16384 16384 0 0 0 0 16384 0 0 0 6144 3 0 0 15 64";
    assert!(!packed20(&verify(line, 18).unwrap()));
    assert!(verify(line, 19).is_none());
    for (from, to) in [
        ("15 64", "15 1"),
        ("15 64", "14 64"),
        ("15 64", "15 257"),
        (" 20 2 ", " 20 12 "),
        (" 131075 ", " 131575 "),
        (" 6144 ", " 0 "),
        (" 0 0 0 6144", " 1 0 0 6144"),
    ] {
        assert!(verify(&line.replace(from, to), 18).is_none());
    }
    assert!(verify(&line.replace("18 ", "72 "), 72).is_none());
}

#[test]
fn split_order() {
    let row =
        "SPLIT 19 0 8 1639 131118 96 2 16384 16384 10099 10851 5 7 0 0 0 0 0 0 0 0 15 0 573 573";
    assert!(split(row, 19).is_some());
    for (p, q) in [
        ("573 573", "61 61"),
        ("573 573", "573 61"),
        ("15 0 573", "0 0 573"),
        (" 96 2 ", " 96 11 "),
        (" 8 1639 ", " 7 1639 "),
    ] {
        assert!(split(&row.replace(p, q), 19).is_none());
    }
    assert!(split(&row.replace("SPLIT 19", "SPLIT 33"), 33).is_none());
    assert!(split(&row.replace("SPLIT 19", "SPLIT 72"), 72).is_none());
}

#[test]
fn sweeps() {
    use slos_rt::c6_tap::{lane_stats, rotation, route_record, route44};
    for j in 0..17 {
        assert_eq!(route44(j), route44(50 - j));
        assert_eq!(route44(j + 17), route44(67 - j));
    }
    let base = core::array::from_fn(|i| i as u32);
    for k in 0..64 {
        let mut other = core::array::from_fn(|i| base[(k + i) % 64]);
        assert_eq!(rotation(&base, &other), k as u32);
        other[63] = 99;
        assert_eq!(rotation(&base, &other), 64);
    }
    let samples = core::array::from_fn(|i| {
        if i % 2 == 0 {
            1 | (1023 << 10)
        } else {
            1023 | (1 << 10)
        }
    });
    assert_eq!(lane_stats(&samples), [4096, 4096, (-4096i32) as u32]);
    let r = "ROUTE 17 0 8 1638 131104 98 2 16384 16384 0 0 0 0 16384 0 0 0 2304 3 0 0 15 64 0 0 0 0 189 189";
    assert!(route_record(r, 17).is_some());
    for (a, b) in [
        ("189 189", "189 573"),
        ("15 64", "14 64"),
        ("0 189", "1 189"),
        ("64 0", "64 1"),
        ("0 0 189", "2 0 189"),
    ] {
        assert!(route_record(&r.replace(a, b), 17).is_none());
    }
    assert!(route_record(&r.replace("17 ", "68 "), 68).is_none());
}
