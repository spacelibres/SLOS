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
