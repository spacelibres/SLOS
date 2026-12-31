//! Fixed XIAO C6 path experiment. Only accepts the all-zero negative
//! control signature. A different observation needs independent review.
pub fn negative_control(row: &str, index: usize) -> Option<()> {
    let mut fields = row
        .strip_prefix("C6P ")?
        .strip_suffix(" rf=0")?
        .split_ascii_whitespace();
    let mut r = [0u32; 17];
    for v in &mut r {
        *v = fields.next()?.parse().ok()?;
    }
    let source = match index {
        0..=5 => 15,
        6..=21 => index as u32 - 6,
        _ => return None,
    };
    let cfg = match index {
        0 => 0,
        1 | 2 => 1,
        4 => 3,
        _ => 2,
    };
    let (stage, time, n) = if source == 15 {
        (3, 60..=72, 1024)
    } else {
        (2, 2000..=2010, 0)
    };
    (fields.next().is_none()
        && time.contains(&r[4])
        && r == [
            stage,
            99328,
            794688,
            source << 15,
            r[4],
            n,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            cfg,
            if cfg == 3 { 2 } else { 0 },
            2,
            0,
        ])
    .then_some(())
}

#[test]
fn rejects_wrong_order_or_changed_evidence() {
    let r = "C6P 3 99328 794688 491520 66 1024 0 0 0 0 0 0 0 3 2 2 0 rf=0";
    negative_control(r, 4).unwrap();
    assert!(negative_control(r, 3).is_none());
    extern crate alloc;
    for i in 0..17 {
        let mut parts: alloc::vec::Vec<_> = r.split_whitespace().collect();
        parts[i + 1] = "999999";
        assert!(negative_control(&parts.join(" "), 4).is_none());
    }
    let t = "C6P 2 99328 794688 0 2001 0 0 0 0 0 0 0 0 2 0 2 0 rf=0";
    negative_control(t, 6).unwrap();
    assert!(negative_control(t, 7).is_none());
    assert!(negative_control(t, 22).is_none());
    assert!(negative_control(&t.replace("2001 0", "2001 1"), 6).is_none());
}
