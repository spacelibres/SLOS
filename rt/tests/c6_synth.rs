use slos_rt::c6_synth::{CHANNEL6, NRX6, RESET, nominal_hz, packed, verify};

#[test]
fn exhaustive_model() {
    let mut best = u64::MAX;
    let mut last = 0;
    for word in 0..=u16::MAX {
        let expected = 2_400_000_000_u64 * 65536 + u64::from(word) * 60_000_000;
        let hz = nominal_hz(word);
        assert!(hz > last);
        last = hz;
        assert!((u64::from(hz) * 65536).abs_diff(expected) <= 32768);
        assert_eq!(
            packed(word).to_be_bytes(),
            [8, (word >> 8) as u8, word as u8, 7]
        );
        let err = expected.abs_diff(2_437_000_000u64 * 65536);
        if word != CHANNEL6 {
            best = best.min(err);
        }
    }
    assert!(best > 8_000_000);
    assert_eq!(CHANNEL6, 40414);
    assert_eq!(nominal_hz(CHANNEL6), 2_437_000_122);
    assert_eq!(NRX6, 0x170433ae);
}
fn rows() -> [String; 4] {
    core::array::from_fn(|i| {
        let mut r = format!("SYN {i}");
        for k in 0..4 {
            if i == 0 || i == 3 {
                r.push_str(" 99 0 32 0 0");
                continue;
            }
            let active = matches!(k, 1 | 2);
            let word = packed(if active { CHANNEL6 } else { RESET });
            let status = if active { 0x73040cacu32 } else { 0x73000cac };
            r.push_str(&format!(" 1534067555 {word} 42 {status} 16821028"));
        }
        r + " rf=0"
    })
}
fn nrx(upper: u32) -> String {
    let orig = upper | 123;
    let scale = upper | NRX6;
    let a = format!("{orig} {orig} {orig} {orig}");
    let b = format!("{orig} {scale} {scale} {orig}");
    format!("NRX {a} {b} {b} {a} rf=0")
}
#[test]
fn reject_stale() {
    let raw = rows();
    let lines = raw.each_ref().map(String::as_str);
    let bb = nrx(0);
    let a = verify(lines, &bb).unwrap();
    assert_eq!(a.restored, 2);
    assert_eq!(a.status, [4; 4]);
    for i in 0..4 {
        for j in 0..23 {
            let mut v = lines[i].split_ascii_whitespace().collect::<Vec<_>>();
            v[j] = "4294967295";
            let bad = v.join(" ");
            let mut changed = lines;
            changed[i] = &bad;
            assert!(verify(changed, &bb).is_none());
        }
    }
    let tx = raw[1].replace(" 42 ", " 43 ");
    let mut bad = lines;
    bad[1] = &tx;
    assert!(verify(bad, &bb).is_none());
    let stale = raw[1].replace("144563719", "148757767");
    bad[1] = &stale;
    assert!(verify(bad, &bb).is_none());
}
#[test]
fn ratio() {
    let raw = rows();
    let lines = raw.each_ref().map(String::as_str);
    for hi in 0..8 {
        let bb = nrx(hi << 29);
        assert!(verify(lines, &bb).is_some());
        for j in 0..18 {
            let mut v = bb.split_ascii_whitespace().collect::<Vec<_>>();
            v[j] = "0";
            assert!(verify(lines, &v.join(" ")).is_none());
        }
    }
}
