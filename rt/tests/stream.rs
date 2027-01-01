use slos_rt::c6_stream::{HALF, MARK, N, Row, layout, parse, summarize};

#[test]
fn banks_never_overlap() {
    for bank in 0..2 {
        let head = 0x40820100 + (bank as u32) * 0x20000;
        let l = layout(bank, head).unwrap();
        assert_eq!(l.owner, 4 >> bank);
        assert_eq!(l.offset, (1 - bank) * HALF);
        for j in l.offset..l.offset + HALF {
            assert!(j < 2 * HALF);
            assert!(!(bank * HALF..bank * HALF + HALF).contains(&j));
        }
        for bit in 0..32 {
            assert!(layout(bank, head ^ (1 << bit)).is_none());
        }
    }
    assert!(layout(2, 0x40820100).is_none());
}

fn receipt(words: &[u32; N]) -> Row {
    let mut r = [0; slos_rt::c6_stream::WORDS];
    r[..11].copy_from_slice(&[4, 80001, 205, 1, 125, 120, 16360, 3, 1, 0, 0]);
    r[11..].copy_from_slice(&summarize(words));
    r
}
fn line(r: Row) -> String {
    format!("FLOW 0 {}", r.map(|v| v.to_string()).join(" "))
}
#[test]
fn delivered_zero_and_missing_are_distinct() {
    let mut words = [0; N];
    let r = receipt(&words);
    assert_eq!(r[11], N as u32);
    assert_eq!(r[12], 0);
    assert_eq!(parse(&line(r), 0), Some(r));
    words[42] = MARK;
    words[43] = 31;
    let hole = receipt(&words);
    assert_eq!(hole[11], 16383);
    assert_eq!(hole[13], 1);
    assert!(parse(&line(hole), 0).is_none());
}

#[test]
fn transitions_and_guard_corruption() {
    let words = core::array::from_fn(|j| if j % 2 == 0 { 0 } else { 0x7fe00 });
    let r = receipt(&words);
    assert_eq!(&r[13..18], &[16383, 16383, 512, 511, 16384]);
    assert_eq!(&r[22..26], &[4095; 4]);
    assert_eq!(parse(&line(r), 0), Some(r));
    for (k, x) in [
        (0, 2),
        (1, 1),
        (2, 2001),
        (3, 0),
        (4, 0),
        (5, 126),
        (6, 16384),
        (7, 2),
        (8, 0),
        (9, 1),
        (10, 1),
        (11, 16383),
        (13, 16384),
        (15, 0),
        (20, 0),
        (22, 4094),
        (26, 1),
        (27, 0),
        (28, 1),
    ] {
        let mut bad = r;
        bad[k] = x;
        assert!(parse(&line(bad), 0).is_none());
    }
}
#[test]
fn a_fixed_offset_and_periodic_flags_are_not_zero_or_dynamic_iq() {
    let words = core::array::from_fn(|j| 0xf07c1 | ((j as u32 & 32) << 23));
    let r = receipt(&words);
    assert_eq!(&r[12..18], &[16384, 0, 0, 0, 0, 0]);
    assert_eq!(&r[30..], &[16352, 0, 0, 0]);
    assert_eq!(parse(&line(r), 0), Some(r));
    for k in [12, 26, 31, 32, 33] {
        let mut bad = r;
        bad[k] ^= 1;
        if k == 31 {
            bad[k] = 16321;
        }
        assert!(parse(&line(bad), 0).is_none());
    }
}

#[test]
fn upper_bits_cannot_create_candidate_changes() {
    let words = core::array::from_fn(|j| ((j as u32) & 4095) << 20);
    let r = receipt(&words);
    assert_eq!(&r[12..18], &[0; 6]);
    assert_eq!(r[19], 16383);
    assert_eq!(&r[26..28], &[0, 0xfff00000]);
    assert_eq!(&r[28..], &slos_rt::c6_stream::LAGS.map(|d| (N - d) as u32));
    assert_eq!(parse(&line(r), 0), Some(r));
}
