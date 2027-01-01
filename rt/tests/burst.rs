use slos_rt::dsss::burst::{lab::*, *};
#[test]
fn records() {
    let mut buf = [[0; 2]; SIZE];
    let mut positions = 0;
    for i in 0..COUNT {
        let samples = fill(&mut buf, i).unwrap();
        positions += samples.len();
        assert_eq!(
            acquire_compact(samples, Clock::M16),
            acquire_fast(samples, Clock::M16)
        );
        assert!(check_method(samples, i, 2));
        assert!(check_with(samples, i, true), "ranked {i}");
        assert!(
            check(samples, i),
            "case {i} {:?}",
            acquire(samples, Clock::M16)
        );
    }
    assert_eq!(positions, 155_648);
    assert_eq!(positions / Clock::M16.mhz() as usize, 9728);
}
#[test]
fn reject() {
    let mut buf = [[0; 2]; SIZE];
    let input = fill(&mut buf, 3).unwrap();
    for n in [0, 500, 576, 9000] {
        assert!(acquire(&input[..n], Clock::M16).is_err());
    }
    assert!(acquire(input, Clock::M40).is_err());
    assert!(verify("BURST 0 65535 1024 64").is_some());
    for line in [
        "BURST 0 65534 1024 64",
        "BURST 0 65535 1025 64",
        "BURST 1 65535 1024 64",
        "BURST 0 65535 0 0",
    ] {
        assert!(verify(line).is_none())
    }
}

#[test]
fn comparison() {
    let good = "SEARCH 0 65535 120 40 10 65535 48 16 4";
    assert_eq!(timing(good).unwrap()[1], [65535, 48, 16, 4]);
    for (p, q) in [
        ("120", "121"),
        ("65535", "65534"),
        ("40 10", "41 10"),
        ("16 4", "16 0"),
        ("48 16", "11 16"),
        ("16 4", "16 49"),
    ] {
        assert!(timing(&good.replace(p, q)).is_none());
    }
}
#[test]
fn boundary() {
    let mut buf = [[0; 2]; SIZE];
    for level in [i8::MIN, 0, i8::MAX] {
        buf.fill([level, level]);
        for rate in [Clock::M16, Clock::M22, Clock::M40, Clock::M80] {
            assert!(acquire_fast(&buf, rate).is_err());
            assert!(acquire_fast(&buf[..575], rate).is_err());
        }
    }
    let record = fill(&mut buf, 0).unwrap();
    for n in [576, 3072, 6400, 9000] {
        assert!(acquire_fast(&record[..n], Clock::M16).is_err());
    }
}

#[test]
fn costs() {
    let good = "COST 0 65535 120 40 10 10 10 65535 48 16 4 4 4 65535 24 8 2 2 2";
    assert_eq!(timing44(good).unwrap()[2], [65535, 24, 8, 2, 2, 2]);
    for (a, b) in [
        ("65535", "65534"),
        ("10 10 10", "10 11 9"),
        (" 40 ", " 19 "),
        (" 120 ", " 121 "),
        (" 8 2 2 2", " 8 2 2 0"),
        (" 4 4 4", " 99 4 4"),
    ] {
        assert!(timing44(&good.replace(a, b)).is_none());
    }
}

#[test]
fn last_chip_boundary() {
    let mut buf = [[0; 2]; SIZE];
    for i in 0..VALID {
        let input = fill(&mut buf, i).unwrap();
        let start = acquire_fast(input, Clock::M16).unwrap().start_sample;
        let end = start + 576 * 16;
        assert!(acquire_compact(&input[..end - 8], Clock::M16).is_err());
        assert!(acquire_compact(&input[..end + 8], Clock::M16).is_ok());
        for n in end - 8..=end + 8 {
            assert_eq!(
                acquire_fixed(&input[..n], Clock::M16),
                acquire_compact(&input[..n], Clock::M16)
            );
            assert_eq!(
                acquire_cached(&input[..n], Clock::M16, &mut [0; 5]),
                acquire_compact(&input[..n], Clock::M16)
            );
            assert_eq!(
                acquire_fast(&input[..n], Clock::M16),
                acquire_compact(&input[..n], Clock::M16)
            );
        }
    }
}

#[test]
fn reuse() {
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let input = fill(&mut buf, i).unwrap();
        let mut work = [u32::MAX; 5];
        assert!(check_work(input, i, 3, &mut work));
        assert_eq!(
            acquire_cached(input, Clock::M16, &mut work),
            acquire_compact(input, Clock::M16)
        );
        if i == 14 {
            assert_eq!(work[..3], [576; 3]);
            assert!(work[3] > work[4] && work[3] + work[4] <= 1728);
        }
    }
}

#[test]
fn layouts() {
    let mut buf = [[0; 2]; SIZE];
    let hist = overlap46().unwrap();
    assert_eq!(hist.iter().sum::<u32>(), 1152);
    assert_eq!(hist[11], 143);
    for i in 0..COUNT {
        let input = fill(&mut buf, i).unwrap();
        assert!(check_method(input, i, 4));
        assert_eq!(
            acquire_fixed(input, Clock::M16),
            acquire_cached(input, Clock::M16, &mut [0; 5])
        );
    }
    let mut state = 0x1234_5678u32;
    for _ in 0..128 {
        for xy in &mut buf {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            *xy = [(state >> 24) as i8, (state >> 16) as i8];
        }
        assert!(acquire_fixed(&buf, Clock::M16).is_err());
        assert_eq!(
            acquire_shared(&buf, Clock::M16),
            acquire_fixed(&buf, Clock::M16)
        );
    }
}

#[test]
fn stages() {
    let mut buf = [[0; 2]; SIZE];
    for i in 0..COUNT {
        let input = fill(&mut buf, i).unwrap();
        let mut tick = 0;
        let result = profile47(input, i, || {
            tick += 2;
            tick
        });
        if !PROFILE_CASES.contains(&i) {
            assert!(result.is_none());
            continue;
        }
        let [rank, decode, correlation, symbols, digest] = result.unwrap();
        assert_eq!([rank, decode, correlation], [2; 3]);
        assert!((1..=1728).contains(&symbols));
        let row = format!("STAGE {i} 2 2 2 {symbols} {digest}");
        assert_eq!(stages47(&row, i), result);
        assert!(stages47(&format!("STAGE {i} 2 2 2 {symbols} {}", digest ^ 1), i).is_none());
        assert!(stages47(&format!("STAGE {i} 0 2 2 {symbols} {digest}"), i).is_none());
        assert!(stages47(&format!("STAGE {i} 1 2 2 0 {digest}"), i).is_none());
        assert!(
            profile47(input, i, || {
                tick -= 1;
                tick
            })
            .is_none()
        );
    }
}

#[test]
fn ranking_reuse() {
    let mut buf = [[0; 2]; SIZE];
    let mut hits = 0;
    for i in 0..COUNT {
        let input = fill(&mut buf, i).unwrap();
        assert!(check_method(input, i, 5));
        assert_eq!(
            acquire_shared(input, Clock::M16),
            acquire_fixed(input, Clock::M16)
        );
        let mut ticks = 0;
        let measured = profile48(input, i, || {
            ticks += 3;
            ticks
        });
        if !PROFILE_CASES.contains(&i) {
            assert_eq!(measured, None);
            continue;
        }
        let r = measured.unwrap();
        assert_eq!(r[..4], [3; 4]);
        assert!(r[4] <= 208);
        hits += r[4];
        assert_eq!(rank48(&format!("RANK {i} 3 3 3 3 {}", r[4]), i), Some(r));
        assert!(rank48(&format!("RANK {i} 3 3 3 3 {}", r[4] + 1), i).is_none());
        assert!(rank48(&format!("RANK {i} 0 3 3 3 {}", r[4]), i).is_none());
    }
    assert!(hits > 0);
    let row = "SHARED 0 65535 1200 400 100 100 100 65535 12800 800";
    assert!(shared48(row).is_some());
    assert!(shared48(&row.replace("12800", "12801")).is_none());
    assert!(shared48(&row.replace("65535", "65534")).is_none());
}
