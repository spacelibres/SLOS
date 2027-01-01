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
