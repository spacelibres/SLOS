use slos_rt::c6_queue::*;

#[test]
fn only_rx_projection_changes() {
    for saved in [0, u32::MAX, 0x380, 0x12345678, 0xa55a5aa5] {
        let active = passive(saved);
        assert_eq!(active & MASK, LISTEN);
        assert_eq!(active & !MASK, saved & !MASK);
        assert_eq!(passive(active), active);
        assert_eq!((active & !MASK) | (saved & MASK), saved);
    }
}

#[test]
fn queue_lifecycle() {
    let row = "QUEUE 2 63 63 896 131072 131072 131072 1 896 896 1";
    assert!(verify(row, 2).is_some());
    assert!(verify(&row.replacen("63", "31", 1), 2).is_some());
    for i in 1..12 {
        let mut parts = row.split_whitespace().collect::<Vec<_>>();
        parts[i] = "0";
        assert!(verify(&parts.join(" "), 2).is_none());
    }
    assert!(verify(&row.replace("QUEUE 2", "QUEUE 1"), 1).is_none());
    assert!(verify(&row.replace("131072", "896"), 2).is_none());
    assert!(
        verify(
            &row.replace("QUEUE 2", "QUEUE 1").replace("131072", "896"),
            1
        )
        .is_some()
    );
    assert!(verify(&row.replace("896", "65536"), 2).is_none());
}

#[test]
fn histogram_is_not_a_union() {
    let mut log = String::new();
    for i in 0..5 {
        let filter = if matches!(i, 2 | 3) { 131072 } else { 911 };
        log += &format!(
            "CHECK {i} 15 124927 0 72 1330531919 386151342 29 201470 1028 1 0 0 0\nFILTER {i} {filter} 0\n"
        );
    }
    log += "TARGET 6 3 343 343 0 8\nIFACE 0 1 0 0 0 0 0 0 0 2 0 0 0 0 0 0 0\nEND REF50\n";
    let r = reference(&log).unwrap();
    assert_eq!(r.buckets[8], 2);
    assert_eq!(r.target[0], 3);
    for (old, new) in [
        ("IFACE 0 1", "IFACE 0 0"),
        ("IFACE 0 1", "IFACE 0 4294967295"),
        ("343 0 8", "343 0 9"),
        ("FILTER 2", "FILTER 3"),
        ("131072", "131088"),
        ("END REF50", "END REF49"),
    ] {
        assert!(reference(&log.replace(old, new)).is_none());
    }
}

#[test]
fn controls_and_buffer_order() {
    for mode in ["ready6", "buf6"] {
        assert_eq!(slos_rt::c6_cold::first(mode), Some(21));
    }
    let q = "QUEUE 1 63 63 896 131072 131072 131072 1 896 896 1";
    assert!(verify51(q, 1).is_some());
    assert!(verify51(&q.replace("131072", "896"), 1).is_none());
    assert!(verify51(&q.replace("QUEUE 1", "QUEUE 0"), 0).is_none());
    let a = "READYRX 1 0 0 0 12 256 5 0 0 12 256 5 0 0 12 256 1 0 0 12 256";
    assert!(ready51(a, 1, false).is_some());
    assert!(ready51(a, 1, true).is_none());
    let b = "READYRX 2 1 0 0 12 256 5 0 0 0 256 5 0 0 0 256 1 0 0 12 256";
    assert!(ready51(b, 2, true).is_some());
    assert!(ready51(b, 2, false).is_none());
    for (k, v) in [
        (1, "3"),
        (2, "0"),
        (3, "1"),
        (4, "2"),
        (5, "268"),
        (6, "65536"),
        (7, "13"),
        (10, "12"),
        (12, "1"),
        (15, "12"),
        (17, "5"),
        (20, "0"),
    ] {
        let mut fields = b.split_whitespace().collect::<Vec<_>>();
        fields[k] = v;
        assert!(ready51(&fields.join(" "), 2, true).is_none());
    }
    assert!(ready51(&format!("{b} 0"), 2, true).is_none());
}

#[test]
fn split_bits() {
    for bit in 0..32 {
        let mask = 1u32 << bit;
        assert_eq!(last_address(mask, 0), if bit < 20 { mask } else { 0 });
        assert_eq!(last_address(0, mask), if bit < 20 { 0 } else { mask });
    }
    for bank in 0..2 {
        let head = [0x20100, 0x40100][bank];
        for (n, event, next, last, status) in [
            (0, 0, head, 0, 0),
            (1, 16384, head + 32, head, 17),
            (2, 16384, 0, head + 32, 51),
        ] {
            let check = |b, e, x, l, h, s| completions(b, e, x, l, h, s);
            assert_eq!(check(bank, event, next, last, REGION, status), Some(n));
            assert_eq!(
                check(
                    bank,
                    event,
                    next,
                    last | !OFFSET_MASK,
                    REGION | OFFSET_MASK,
                    status
                ),
                Some(n)
            );
            for other in [1 - bank, 2, usize::MAX] {
                assert!(check(other, event, next, last, REGION, status).is_none());
            }
            for bit in 0..32 {
                let flip = 1u32 << bit;
                assert!(check(bank, event ^ flip, next, last, REGION, status).is_none());
                assert!(check(bank, event, next ^ flip, last, REGION, status).is_none());
                assert!(check(bank, event, next, last ^ flip, REGION ^ flip, status).is_none());
                assert!(check(bank, event, next, last, REGION, status ^ flip).is_none());
            }
        }
    }
}
