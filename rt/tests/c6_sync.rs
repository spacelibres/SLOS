use slos_rt::c6_sync::{ready, verify};

#[test]
fn boundary_modes() {
    assert_eq!(slos_rt::c6_cold::first("sync6"), Some(23));
    for i in 0..4 {
        let enabled = u32::from(matches!(i, 1 | 2));
        let line =
            format!("READYRX {i} {enabled} 0 0 12 256 5 0 0 12 256 5 0 0 12 256 1 0 0 12 256");
        assert!(ready(&line, i).is_some());
        assert!(ready(&line.replacen("5 0 0 12", "5 0 0 0", 1), i).is_none());
        let gate = format!(
            "BBGATE {i} 0 {} 0 {} {} {} {} 2 2",
            u32::from(i == 2) << 8,
            enabled * 10,
            enabled * 10,
            enabled * 2,
            enabled * 2
        );
        let pre = format!("BBPRE {i} 0 0 0 0 0 0 0 0 0 0");
        let post = format!("BBPOST {i} 0 0 0 0 0 0 0 0 0 0");
        let a = verify([&gate, &pre, &post], i).unwrap();
        assert_eq!((a.changed, a.ambiguous), (0, 0));
        assert!(verify([&gate, &pre, &post], (i + 1) % 4).is_none());
        for j in 2..=8 {
            let mut fields = gate.split_whitespace().collect::<Vec<_>>();
            fields[j] = "1";
            assert!(verify([&fields.join(" "), &pre, &post], i).is_none());
        }
    }
}

#[test]
fn boundary_mask_and_ambiguity() {
    let gate = "BBGATE 2 0 256 0 10 10 2 2 2 2";
    let pre = "BBPRE 2 0 0 0 0 0 0 0 0 0 0";
    let post = "BBPOST 2 0 0 0 0 0 0 0 0 0 0";
    for i in 0..10 {
        let mut parts = post.split_whitespace().collect::<Vec<_>>();
        let index = 2 + i;
        let max = if i < 5 { "67044351" } else { "4294967295" };
        parts[index] = max;
        let a = verify([gate, pre, &parts.join(" ")], 2).unwrap();
        assert_eq!((a.changed, a.ambiguous), (1 << i, 0));
        for value in ["1", "65536"] {
            parts[index] = value;
            let a = verify([gate, pre, &parts.join(" ")], 2).unwrap();
            assert_eq!((a.changed, a.ambiguous), (0, 1 << i));
        }
        if i < 5 {
            for invalid in ["1024", "67108864"] {
                parts[index] = invalid;
                assert!(verify([gate, pre, &parts.join(" ")], 2).is_none());
            }
        }
    }
    let unstable = "BBGATE 2 0 256 0 10 10 2 2 0 2";
    assert_eq!(verify([unstable, pre, post], 2).unwrap().ambiguous, 1023);
    assert!(verify([gate, post, pre], 2).is_none());
    assert!(verify([gate, pre, &format!("{post} 1")], 2).is_none());
}
