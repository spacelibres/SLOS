use slos_rt::c6_edge::{MASK, Row, STEPS, initial, selected, verify};
fn line(i: usize, row: Row) -> String {
    format!("EDGE {i} {}", row.map(|x| x.to_string()).join(" "))
}
#[test]
fn swapped_order_and_frozen_control() {
    let base = 0x40000021;
    for (mode, i) in [("edge6", 2), ("flip6", 1)] {
        let mut r = [base, base | 512, base | 768, base, 1, 2, 250, 0, base, 3];
        assert_eq!(verify(&line(i, r), mode, i), Some(r));
        assert_eq!(selected(mode, i), Some(true));
        assert!(verify(&line(3 - i, r), mode, 3 - i).is_none());
        for k in [0, 1, 2, 3, 6, 7, 8, 9] {
            for bit in 0..32 {
                let mut bad = r;
                bad[k] ^= 1 << bit;
                assert!(verify(&line(i, bad), mode, i).is_none());
            }
        }
        for dt in [0, 21, u32::MAX] {
            let mut bad = r;
            bad[4] = dt;
            assert!(verify(&line(i, bad), mode, i).is_none());
        }
        r[1] = base;
        r[2] = base;
        r[9] = 0;
        assert_eq!(verify(&line(3 - i, r), mode, 3 - i), Some(r));
        assert!(verify(&line(i, r), mode, i).is_none());
    }
    assert!(selected("speed6", 2).is_none());
}
#[test]
fn preserve_neighbors() {
    for bit in 0..32 {
        let base = 1 << bit;
        assert_eq!(initial(base), !matches!(bit, 8 | 9 | 14 | 15 | 31));
        if initial(base) {
            let mut x = base;
            for step in STEPS {
                x = (x & !MASK) | step;
                assert_eq!(x & !MASK, base);
            }
            assert_eq!(x, base);
        }
    }
}
