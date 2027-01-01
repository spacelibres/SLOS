use slos_rt::c6_gain_plan::{
    Bank::{self, *},
    Trim, expected, running, trial,
};

#[test]
fn match_both_incremental_schedules_and_terminators() {
    for (bank, offset, threshold, lengths, seeds) in [
        (
            Primary,
            0,
            33,
            &[11, 10, 6, 6, 6, 6, 8][..],
            &[3, 8, 8, 8, 8, 8, 8, 8][..],
        ),
        (
            Secondary,
            80,
            28,
            &[11, 14, 6, 5, 6, 8][..],
            &[0, 0, 8, 8, 8, 8, 8][..],
        ),
    ] {
        let mut stage = 0;
        let mut step = seeds[0];
        let mut address = offset;
        loop {
            if stage < lengths.len() && step == lengths[stage] + seeds[stage] {
                stage += 1;
                step = seeds[stage];
            }
            let e = bank.entry(address).unwrap();
            assert_eq!(
                (e.address(), e.stage(), e.step()),
                (address, stage as u8, step)
            );
            let coarse = [0, 32, 48, 56, 60, 62, 63][usize::from(step / 6)];
            assert_eq!(e.bb(), coarse + 64 * u16::from(step % 6));
            assert!(bank.candidates(e.bb()).any(|v| v == address));
            address += 1;
            if step > threshold {
                break;
            }
            step += 1;
        }
        assert_eq!(
            offset..address,
            match bank {
                Primary => 0..80,
                Secondary => 80..152,
            }
        );
        for i in 0..=255 {
            assert_eq!(bank.entry(i).is_some(), (offset..address).contains(&i))
        }
    }
}
fn trim(bank: Bank, stage: u8) -> Trim {
    Trim {
        bank,
        stage,
        dc: [511, 257],
        primary: (bank == Primary).then_some([8191, 511, 73]),
        config: 0xc5,
    }
}
#[test]
fn check_all_rows_and_decoded_trim_fields() {
    for bank in [Primary, Secondary] {
        for a in bank.addresses() {
            let row = bank.entry(a).unwrap();
            let t = trim(bank, row.stage());
            let [lo, mid, hi] = row.encode(t).unwrap();
            let [iq, x, y] = t.primary.unwrap_or([0, 256, 256]).map(u32::from);
            assert_eq!(
                (lo & 8191, (lo >> 31) | ((mid & 255) << 1), (lo >> 13) & 511),
                (iq, x, y)
            );
            assert_eq!([(mid >> 8) & 511, lo >> 22 & 511], t.dc.map(u32::from));
            assert_eq!(
                (mid >> 17 & 7) * 64 + (mid >> 20 & 127),
                u32::from(row.bb())
            );
            assert_eq!((hi >> 2) | 64, u32::from(row.rf()));
            assert_eq!((mid >> 29, hi & 3), (5, 3));
            assert_eq!(mid & (3 << 27), 0);
            assert!(
                row.encode(Trim {
                    stage: t.stage + 1,
                    ..t
                })
                .is_none()
            );
            assert!(row.encode(Trim { dc: [0, 512], ..t }).is_none());
            assert!(
                row.encode(trim(
                    if bank == Primary { Secondary } else { Primary },
                    t.stage
                ))
                .is_none()
            );
        }
    }
}
#[test]
fn reject_ambiguous_trim_or_unknown_codes() {
    let row = Primary.entry(50).unwrap();
    for primary in [
        None,
        Some([8192, 0, 0]),
        Some([0, 512, 0]),
        Some([0, 0, 512]),
    ] {
        assert!(
            row.encode(Trim {
                primary,
                ..trim(Primary, row.stage())
            })
            .is_none()
        );
    }
    assert!(
        Secondary
            .entry(80)
            .unwrap()
            .encode(Trim {
                primary: Some([0; 3]),
                ..trim(Secondary, 0)
            })
            .is_none()
    );
    assert_eq!(
        Primary.candidates(112).collect::<Vec<_>>(),
        [10, 16, 26, 32, 38, 44, 50, 58]
    );
    assert_eq!(Primary.candidates(254).collect::<Vec<_>>(), [78]);
    assert!(Primary.candidates(511).next().is_none());
    assert!(trial(0).is_none() && trial(3).is_none());
}
#[test]
fn selected_points_match_historical_listener_and_both_reads() {
    let old = include_str!("../../verification/v61/reference.txt");
    for (i, value) in [(1, 201328), (2, 201470)] {
        assert_eq!(expected(i), Some(value));
        let line = old
            .lines()
            .find(|s| s.starts_with(&format!("ANALOG {i} ")))
            .unwrap();
        assert_eq!(
            line.split_whitespace()
                .nth(4)
                .unwrap()
                .parse::<u32>()
                .unwrap(),
            value
        );
        let n = i * 5;
        let line = format!("ANALOG {n} 16384 12302 {value} 3195071 16384 12302 {value} 3195071");
        assert!(running(&line, n).is_some());
        assert!(running(&line.replacen(&value.to_string(), "0", 1), n).is_none());
    }
}

#[test]
fn rf_and_bb_jointly_identify_rows_but_not_calibration() {
    use slos_rt::c6_gain_plan::Route;
    for bank in [Primary, Secondary] {
        for index in bank.addresses() {
            let entry = bank.entry(index).unwrap();
            let mut route = Route {
                rf: [(u32::from(entry.rf()) << 9) | 123; 2],
                bb: (393 << 9) | u32::from(entry.bb()),
            };
            assert_eq!(route.candidate(bank), Some(index));
            route.rf[1] ^= 1;
            assert_eq!(route.candidate(bank), None);
        }
    }
    let mut analog = [0; 8];
    analog[2] = 201328;
    analog[6] = 201328;
    let good = "ROUTE 5 62976 201328 201328 62976";
    assert_eq!(
        Route::parse(good, 5, analog).unwrap().candidate(Primary),
        Some(50)
    );
    for changed in [
        good.replacen("62976", "262144", 1),
        good.replacen("201328", "201470", 1),
        good.replace("ROUTE 5", "ROUTE 6"),
    ] {
        assert!(Route::parse(&changed, 5, analog).is_none());
    }
}
