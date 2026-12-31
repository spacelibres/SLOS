use slos_rt::c6_signal::moments;

fn word(i: i32, q: i32) -> u32 {
    (i as u32 & 1023) | ((q as u32 & 1023) << 10)
}

#[test]
fn dc_quadrature_and_marker_independence() {
    let mut b = [word(-511, 490); 16384];
    assert_eq!(moments(&b), [0; 7]);
    for (n, w) in b.iter_mut().enumerate() {
        let (i, q) = [(4, 0), (0, 4), (-4, 0), (0, -4)][n % 4];
        *w = word(i - 31, q + 42);
    }
    let expected = [8 * 4096, 8 * 4096, 0, 32 * 4096, 64 * 4096, 0, 0];
    assert_eq!(moments(&b), expected);
    b.rotate_left(317);
    assert_eq!(moments(&b), expected);
}
#[test]
fn signed_covariance_and_saturation() {
    let mut b = [0; 16384];
    for (n, w) in b.iter_mut().enumerate() {
        *w = if n % 2 == 0 {
            word(511, -512)
        } else {
            word(-512, 511)
        };
    }
    let v = 1023 * 1023 * 1024;
    assert_eq!(moments(&b), [v, v, 0u32.wrapping_sub(v), u32::MAX, 0, 0, 0]);
}

#[test]
fn independent_centered_reference() {
    let samples: Vec<_> = (0..16384)
        .map(|n| [(17 * n % 113) - 57, (n * n % 51) - 27])
        .collect();
    let bank = core::array::from_fn(|k| word(samples[k][0], samples[k][1]));
    let stats = moments(&bank);
    let mean = |lane: usize| samples.iter().map(|v| f64::from(v[lane])).sum::<f64>() / 16384.;
    for (index, (a, b)) in [(0, 0), (1, 1), (0, 1)].into_iter().enumerate() {
        let (ma, mb) = (mean(a), mean(b));
        let reference = samples
            .iter()
            .map(|v| (f64::from(v[a]) - ma) * (f64::from(v[b]) - mb))
            .sum::<f64>()
            / 4.;
        assert_eq!(stats[index] as i32, reference as i32);
    }
    for (k, lag) in [1, 2, 4, 16].into_iter().enumerate() {
        let total: i64 = samples
            .iter()
            .zip(samples.iter().cycle().skip(lag))
            .map(|(a, b)| i64::from((a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2)))
            .sum();
        assert_eq!(i64::from(stats[3 + k]), total / 4);
    }
}
