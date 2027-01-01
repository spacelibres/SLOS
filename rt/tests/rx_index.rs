use slos_rt::c6_index::{armed, running, secondary_offset, selected, verify};

#[test]
fn keep_secondary_boundary_out_of_primary_index_selection() {
    for b in 0..=255u8 {
        let parsed = secondary_offset(b);
        assert_eq!(parsed.is_some(), (80..=159).contains(&b));
        if let Some(n) = parsed {
            assert_eq!(n + 80, b);
        }
    }
    assert_eq!(secondary_offset(151), Some(71));
    assert_eq!(secondary_offset(192), None);
    assert_eq!(armed("index6", 2, 0x30004f00, 0x974f), None);
    assert_eq!(armed("index6", 2, 0x30804f00, 0xc04f), None);
    assert_eq!(armed("index6", 2, 0x32004f00, 0xc04f), None);
    assert_eq!(armed("index6", 2, 0x30004e00, 0xc04f), None);
}

#[test]
fn both_orders_preserve_every_admissible_lower_field() {
    for n in 0..65536u32 {
        let before = 0x30004f00 | (n & 255) | ((n >> 8) << 15);
        for (mode, w, index) in [
            ("index6", 1, 48),
            ("index6", 2, 50),
            ("reverse6", 1, 50),
            ("reverse6", 2, 48),
        ] {
            let word = armed(mode, w, before, 0xc04f).unwrap();
            assert_eq!(word >> 24, index);
            assert_eq!(word & 0xffffff, before & 0xffffff);
        }
    }
    for (mode, w) in [
        ("analog6", 1),
        ("index6", 0),
        ("reverse6", 3),
        ("index6", usize::MAX),
    ] {
        assert!(selected(mode, w).is_none());
    }
}

#[test]
fn detect_corrupted_receipts_and_swapped_orders() {
    let before = 0x30004fe9;
    for mode in ["index6", "reverse6"] {
        for w in 1..=2 {
            let word = armed(mode, w, before, 0xc04f).unwrap();
            let row = [before, word, word, before, 0xc04f, 0xc04f, 250];
            let line = |r: [u32; 7]| format!("INDEX {w} {}", r.map(|x| x.to_string()).join(" "));
            assert_eq!(verify(&line(row), mode, w), Some(row));
            assert!(
                verify(
                    &line(row),
                    if mode == "reverse6" {
                        "index6"
                    } else {
                        "reverse6"
                    },
                    w
                )
                .is_none()
            );
            for j in 0..7 {
                for k in 0..32 {
                    let mut bad = row;
                    bad[j] ^= 1 << k;
                    assert_eq!(verify(&line(bad), mode, w), None);
                }
            }
            let active = (word >> 24) << 16 | 0xc0bf;
            let r = format!(
                "ANALOG {} 16384 12302 0 {active} 16384 12302 0 {active}",
                w * 5
            );
            assert!(running(&r, mode, w * 5).is_some());
            assert!(running(&r, mode, 0).is_none());
        }
    }
}
