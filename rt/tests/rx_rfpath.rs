use slos_rt::c6_rfpath::{Capture, check, decode, verify};

const PURE: Capture = [
    0xab076170, 0x1e1e2a00, 0xf4001800, 0x63030cac, 0xab076170, 0x1e1e2a00, 0xf4001800, 0x63030cac,
];

#[test]
fn decode_bus_order_and_status() {
    let mut row = PURE;
    row[6] ^= 0x40000;
    row[7] ^= 0x030201;
    let s = decode(row).unwrap();
    assert_eq!(s.controls, [0x70, 0x61, 7, 0xab, 0, 0x2a, 0x1e, 0x1e]);
    assert_eq!(s.coarse, [0, 24]);
    assert_eq!(s.table3, 244);
    assert_eq!(s.selected(), [32, 64, 3, 2, 0, 32, 0, 0]);
    assert_eq!(s.status, [[172, 12, 3, 0], [173, 14, 0, 4]]);
}

#[test]
fn distinguish_status_bits_from_corruption() {
    for i in 0..256 {
        let mut row = PURE;
        row[i / 32] ^= 1 << (i % 32);
        let status = matches!(i%128,80..=87|96..=119);
        assert_eq!(decode(row).is_some(), status, "bit {i}");
    }
}

#[test]
fn reject_disconnected_banks_and_incomplete_rows() {
    for fill in [0, u32::MAX] {
        for (a, b) in [(0xffffff, 0), (0xff000000, 0xff), (0, 0xffffff00)] {
            let mut row = PURE;
            for i in [0, 4] {
                row[i] = row[i] & !a | fill & a;
                row[i + 1] = row[i + 1] & !b | fill & b;
            }
            assert!(decode(row).is_none());
        }
    }
    let line = format!("RFPATH 4 {}", PURE.map(|x| x.to_string()).join(" "));
    assert_eq!(verify(&line, 4), decode(PURE));
    assert!(verify(&line, 3).is_none());
    assert!(verify(&format!("{line} 1"), 4).is_none());
    assert!(verify(&line.replace("RFPATH 4", "RFPATH 5"), 5).is_none());
    assert!(verify(line.rsplit_once(' ').unwrap().0, 4).is_none());
}

#[test]
fn compare_full_controls_even_outside_selected_bits() {
    let mut records = [decode(PURE).unwrap(); 5];
    records[3].status[0][3] = 4;
    assert!(check(records));
    for i in 0..5 {
        let mut changed = records;
        changed[i].controls[0] ^= 1;
        assert_eq!(changed[i].selected(), records[i].selected());
        assert!(!check(changed));
        let mut changed = records;
        changed[i].bbpll4 = 0x6b;
        assert!(!check(changed));
    }
}
