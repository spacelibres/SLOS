use slos_rt::dc::{CENTER, Response, Sweep};

fn ideal() -> Sweep {
    let mut sweep = [[[CENTER; 2]; 2]; 4];
    for (index, ends) in sweep.iter_mut().enumerate() {
        let axis = 1 - index % 2;
        ends[0][axis] -= 16 * 4096;
        ends[1][axis] += 16 * 4096;
    }
    sweep
}

#[test]
fn independently_correct_both_axes_in_iq_order() {
    let mut s = ideal();
    // Q moves half a code per step, I one code per step.
    s[0][0][1] += 8 * 4096;
    s[0][1][1] -= 8 * 4096;
    let model = Response::fit(s).unwrap();
    assert_eq!(
        model.step([256; 2], [CENTER + 5 * 4096, CENTER - 2 * 4096]),
        Some([251, 260])
    );
    assert_eq!(model.step([251, 260], [CENTER, CENTER]), Some([251, 260]));
}

#[test]
fn reject_nonphysical_or_coupled_runs() {
    for i in 0..4 {
        let axis = 1 - i % 2;
        let mut bad = ideal();
        bad[i].swap(0, 1);
        assert!(Response::fit(bad).is_none());
        let mut bad = ideal();
        bad[i][1][axis] = bad[i][0][axis] + 12 * 4096 - 1;
        assert!(Response::fit(bad).is_none());
        let mut bad = ideal();
        bad[i][1][axis] = bad[i][0][axis] + 48 * 4096 + 1;
        assert!(Response::fit(bad).is_none());
        let mut bad = ideal();
        bad[i][1][1 - axis] += 3 * 4096 + 1;
        assert!(Response::fit(bad).is_none());
        bad[i][1][1 - axis] = u32::MAX;
        assert!(Response::fit(bad).is_none());
    }
    for i in 0..2 {
        let mut s = ideal();
        s[i][0][1 - i] = CENTER;
        assert!(Response::fit(s).is_none());
    }
}

#[test]
fn reject_extrapolation_and_corrupt_sums() {
    let m = Response::fit(ideal()).unwrap();
    for value in [0, 239, 273, u32::MAX] {
        assert_eq!(m.step([256, value], [CENTER; 2]), None);
    }
    for sum in [0, 1023 * 4096, 1023 * 4096 + 1, u32::MAX] {
        assert_eq!(m.step([256; 2], [sum, CENTER]), None);
    }
    assert_eq!(m.step([240, 272], [CENTER + 2048, CENTER]), None);
    assert_eq!(m.step([240, 272], [CENTER, CENTER - 2048]), None);
}

#[test]
fn exhaustive_unit_slope_rounding_and_boundaries() {
    let model = Response::fit(ideal()).unwrap();
    for error in -17_i32 * 4096..=17 * 4096 {
        let expected = (f64::from(error) / 4096.).round() as i32;
        let sums = [
            CENTER.wrapping_add_signed(error),
            CENTER.wrapping_add_signed(-error),
        ];
        let codes = [(256 - expected) as u32, (256 + expected) as u32];
        assert_eq!(
            model.step([256; 2], sums),
            (expected.abs() <= 16).then_some(codes)
        );
    }
}

#[test]
fn all_allowed_spans_match_signed_nearest_code() {
    for span in 12 * 4096..=48 * 4096 {
        let mut s = ideal();
        let low = CENTER - span / 2;
        for (i, ends) in s.iter_mut().take(2).enumerate() {
            ends[0][1 - i] = low;
            ends[1][1 - i] = low + span;
        }
        let m = Response::fit(s).unwrap();
        for e in [1, span / 64, span / 64 + 1, span / 2] {
            let offset = (32. * f64::from(e) / f64::from(span)).round() as u32;
            assert_eq!(
                m.step([256; 2], [CENTER - e, CENTER + e]),
                Some([256 + offset, 256 - offset])
            );
        }
    }
}
