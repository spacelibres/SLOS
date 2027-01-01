use slos_rt::c6_synth::{self, CHANNEL6, RESET, divider::*, packed};

#[test]
fn all_words() {
    // Independent absolute frequency in Q20, integer part includes the 16
    // removed by the candidate SDM encoding. Compare exact rational errors.
    let target = 2_437_000_000u64 << 20;
    for tail in 0..8u8 {
        let chosen = nearest(tail).unwrap();
        let exact = |word: u16| {
            let field = (8u64 << 19) + 8 * u64::from(word) + u64::from(tail);
            ((16 << 20) + field) * 120_000_000
        };
        let error = target.abs_diff(exact(chosen));
        for word in 0..=u16::MAX {
            let value = packed(word) & !7 | u32::from(tail);
            let hz = modeled_hz(value).unwrap();
            assert!((u64::from(hz) << 20).abs_diff(exact(word)) <= 1 << 19);
            if word != chosen {
                assert!(error < target.abs_diff(exact(word)));
            }
        }
    }
    assert_eq!(TARGET, 0x9ddd);
    assert_eq!(packed(TARGET) ^ packed(RESET), 1 << 22);
    assert_eq!(modeled_hz(packed(TARGET)), Some(2_437_000_008));
    assert_eq!(modeled_hz(packed(CHANNEL6)), Some(2_437_000_923));
    assert_eq!(modeled_hz(0x089ddd06), Some(2_436_999_893));
    assert_eq!(modeled_hz(0x099ddd07), None);
    for v in 8..=255 {
        assert_eq!(nearest(v), None);
        assert_eq!(modeled_hz(0x089ddd00 | u32::from(v)), None);
    }
}

#[test]
fn code_projection() {
    for pair in 0..=u16::MAX {
        let [lo, hi] = pair.to_le_bytes();
        assert_eq!(
            control(lo, hi),
            u16::from(lo) + if hi & 16 == 0 { 0 } else { 256 }
        );
        assert_eq!(
            readback(lo, hi),
            u16::from(lo) + if hi & 4 == 0 { 0 } else { 256 }
        );
        let both = u32::from(pair) * 65537;
        assert_eq!(stable(both), (pair != 65535).then_some(pair));
        for bit in 0..32 {
            assert_eq!(stable(both ^ (1 << bit)), None);
        }
    }
}

#[test]
fn checked_records() {
    const ORIGINAL: &str = include_str!("../../verification/v51/c6-ready6.txt");
    let mut old = ORIGINAL.lines().filter(|l| l.starts_with("SYN "));
    let rows: [&str; 4] = core::array::from_fn(|_| old.next().unwrap());
    let nrx = ORIGINAL.lines().find(|l| l.starts_with("NRX ")).unwrap();
    let actual = c6_synth::verify_reference(rows, nrx).unwrap();
    assert_eq!(actual.code, [[172; 4]; 2]);

    // Construct the new profile for tests only. No historical control
    // readings exist. Different command and observed codes are deliberate.
    let fake =
        rows.map(|line| line.replace(&packed(CHANNEL6).to_string(), &packed(TARGET).to_string()));
    let synthetic = fake.each_ref().map(String::as_str);
    let commands: [String; 4] = core::array::from_fn(|i| {
        let v = [0, 0x1823, 0x00ab, 0][i] * 65537u32;
        format!("COARSE {i} {v} {v} {v} {v}")
    });
    let controls = commands.each_ref().map(String::as_str);
    assert!(verify(rows, nrx, controls).is_none());
    assert!(c6_synth::verify_reference(synthetic, nrx).is_none());
    let new = verify(synthetic, nrx, controls).unwrap();
    assert_eq!(new.control, [291, 171]);
    assert_eq!(new.readback, actual.code);
    assert_eq!(new.restored, 2);
    assert_eq!(
        new.to_string(),
        "DIV55 word=40413 modeled_hz=2437000008 restored=2 control=291,171 172,172,172,172 172,172,172,172 lock=unknown rf=0"
    );
    assert!(verify(synthetic, &nrx.replace("386151343", "386151342"), controls).is_none());
    for i in 0..4 {
        for j in 0..6 {
            let mut words = controls[i].split_whitespace().collect::<Vec<_>>();
            words[j] = "4294967295";
            let bad = words.join(" ");
            let mut changed = controls;
            changed[i] = &bad;
            assert!(verify(synthetic, nrx, changed).is_none());
        }
    }
    for row in [
        "COARSE 1 0 0 65537 0",
        "COARSE 1 0 0 0",
        "COARSE 1 0 0 0 0 0",
        "COARSE 1 4294967295 4294967295 4294967295 4294967295",
    ] {
        let mut changed = controls;
        changed[1] = row;
        assert!(verify(synthetic, nrx, changed).is_none());
    }
}
