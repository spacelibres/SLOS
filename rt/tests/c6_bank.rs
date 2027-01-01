use slos_rt::c6_bank::{BASE, LIMITS, MASKS, SHIFTS, address, adjusted, unpack, verify};
#[test]
fn addressing() {
    for n in 0..=u16::MAX {
        let word = address(u32::from(n));
        if n >= 64 {
            assert_eq!(word, None);
            continue;
        }
        let v = word.unwrap();
        assert_eq!(v >> 11, u32::from(n));
        assert_eq!(v & 2047, 2047);
        assert_eq!(v & ((1 << 17) | (1 << 19)), 0);
    }
    assert_eq!(address(u32::MAX), None);
}
#[test]
fn fields() {
    for lane in 0..4 {
        for x in 0..=255u32 {
            for background in [0, u32::MAX, 0xa55a55aa] {
                let mut raw = [background; 4];
                raw[lane] = (background & !MASKS[lane]) | (x << SHIFTS[lane]);
                let next = adjusted(raw);
                assert_eq!(unpack(next), LIMITS);
                assert_eq!(adjusted(next), next);
                for i in 0..4 {
                    assert_eq!(next[i] & !MASKS[i], raw[i] & !MASKS[i]);
                    assert_eq!((next[i] & !MASKS[i]) | (raw[i] & MASKS[i]), raw[i]);
                }
            }
        }
    }
}
#[test]
fn reports() {
    for transcript in [
        include_str!("../../verification/v37/c6-table6.txt"),
        include_str!("../../verification/v37/c6-repeat.txt"),
    ] {
        let mut lines = transcript.lines().skip(1);
        let rows = [lines.next().unwrap(), lines.next().unwrap()];
        let audit = verify(rows).unwrap();
        assert_eq!(audit.restored, 2);
        assert_eq!(audit.at_50, 201309);
        assert_eq!(audit.applied, [BASE, LIMITS]);
        assert!(verify([rows[1], rows[0]]).is_none());
        for i in 0..2 {
            for j in 0..rows[i].split_whitespace().count() {
                let mut tokens: Vec<_> = rows[i].split_whitespace().collect();
                tokens[j] = "4294967295";
                let bad = tokens.join(" ");
                let mut trial = rows;
                trial[i] = &bad;
                assert!(verify(trial).is_none());
            }
            for bad in [
                rows[i].replace("201309", "201310"),
                rows[i].replace(" 1 rf=0", " 0 rf=0"),
                format!("{} rf=0", rows[i]),
            ] {
                let mut trial = rows;
                trial[i] = &bad;
                assert!(verify(trial).is_none());
            }
        }
    }
}
