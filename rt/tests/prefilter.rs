use slos_rt::{
    handoff::{Filter, MARK, live, retire},
    prefilter::{GROUP, LIMIT, STRIDE, TAPS, WINDOW},
};
use std::f64::consts::PI;

#[test]
fn gain_delay_and_alias_budget() {
    let weight = |k: usize| TAPS[k.abs_diff(12)];
    let dc: i32 = (0..25).map(weight).sum();
    let l1: i32 = (0..25).map(|k| weight(k).abs()).sum();
    assert_eq!((dc, l1), (8192, 10692));
    assert_eq!(LIMIT, l1 * 64);
    let delay = f64::from(WINDOW - 1) / 2.;
    // Evaluate the exact-coefficient linear response at 1/2000 output-rate spacing.
    let mut peak = [0f64; 3];
    let mut worst = [0f64; 3];
    let mut phase = 0f64;
    for grid in 0..=512 * 2000 {
        let f = f64::from(grid) / 2000.;
        let region = if f <= 0.2 {
            0
        } else if f < 0.8 {
            continue;
        } else if f <= 3.2 {
            1
        } else {
            2
        };
        let w = 2. * PI * f / f64::from(STRIDE);
        let boxcar = if grid == 0 {
            1.
        } else {
            (w * f64::from(GROUP) / 2.).sin() / (f64::from(GROUP) * (w / 2.).sin())
        };
        let amp = TAPS
            .iter()
            .enumerate()
            .map(|(k, &c)| {
                f64::from(c)
                    * if k == 0 {
                        1.
                    } else {
                        2. * (w * f64::from(GROUP) * k as f64).cos()
                    }
            })
            .sum::<f64>()
            * boxcar
            / f64::from(dc);
        if region == 0 {
            let mut re = 0.;
            let mut im = 0.;
            for j in 0..25 {
                let angle = w * ((j * 256) as f64 + 127.5 - delay);
                re += f64::from(weight(j)) * angle.cos();
                im += f64::from(weight(j)) * angle.sin();
            }
            phase = phase.max(im.atan2(re).abs());
            assert!((amp - boxcar * re / f64::from(dc)).abs() < 1e-11);
        }
        let err = if region == 0 {
            (amp - 1.).abs()
        } else {
            amp.abs()
        };
        if err > peak[region] {
            peak[region] = err;
            worst[region] = f;
        }
    }
    // Linear interpolation error <= sup |H''| h²/8 for the centered real response.
    let remainder = (2. * PI * delay / f64::from(STRIDE)).powi(2) * f64::from(l1)
        / f64::from(dc)
        / 8.
        / 2000f64.powi(2);
    println!("peak={peak:?} frequency={worst:?} remainder={remainder} phase={phase}");
    assert!(phase < 1e-9);
    for (p, bound) in peak.into_iter().zip([0.0015, 0.001, 0.10]) {
        assert!(p + remainder < bound);
    }
}

#[test]
fn live_and_full_scan_agree() {
    let (mut fast, mut full) = (Filter::default(), Filter::default());
    let mut start = 16381;
    let mut seed = 731u32;
    for visit in 0..60 {
        let mut a = [MARK; 16384];
        let len = 13312 + visit * 13 % 129;
        let end = (start + len) & 16383;
        for n in 0..len {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            a[((start + n) & 16383) as usize] = match visit % 6 {
                0 => 0,
                1 => 0x80200,
                2 => 0x7fdff,
                3 => seed & 1023,
                4 => seed & 0xffc00,
                _ => seed & 0xfffff,
            };
        }
        let mut b = a;
        let mut x = Vec::new();
        let mut y = Vec::new();
        let u = live(
            &mut fast,
            &mut |pair| x.push(pair),
            &mut a,
            start,
            end,
            visit % 6 < 3,
        )
        .unwrap();
        let v = retire(&mut full, &mut |pair| y.push(pair), &mut b, start, end).unwrap();
        assert_eq!(x, y);
        assert_eq!(a, b);
        assert_eq!(u[..3], v[..3]);
        assert!(x.iter().flatten().all(|z| z.abs() <= LIMIT));
        for mask in [1023, 0xffc00] {
            assert_eq!(u[3] & mask != 0, v[3] & mask != 0);
        }
        start = end;
    }
}

#[test]
fn shortcuts_never_hide_an_error() {
    for fixed in [false, true] {
        let mut filter = Filter::default();
        let mut bank = [MARK; 16384];
        for (n, x) in bank[..13312].iter_mut().enumerate() {
            *x = if fixed {
                0
            } else {
                (n as u32 * 1025) & 0xfffff
            };
        }
        bank[13107] = if fixed { 1 } else { 1 << 20 };
        assert!(live(&mut filter, &mut |_| panic!(), &mut bank, 0, 13312, fixed).is_none());
        assert_eq!(filter.pending(), 0);
    }
}

#[test]
fn receipt_is_bound_to_payload_order_and_summary() {
    use slos_rt::{
        prefilter::{LIMIT, reference},
        relay::{receipt, step},
    };
    let mut line = String::from("C6F 91");
    let mut digest = 91;
    for i in 96..104 {
        let [a, b] = reference(6, i);
        line.push_str(&format!(" {} {}", a + LIMIT, b + LIMIT));
        digest = step(digest, i + 1, [a, b]);
    }
    line.push_str(" rf=0");
    let summary = format!("C6V 6 0 104 104 0 8 8 1 0 0 {digest} {digest} 0 0 10 0 0 rf=0");
    assert_eq!(receipt(12, &summary, &line), Some(()));
    for j in 1..=17 {
        let mut words: Vec<_> = line.split_ascii_whitespace().collect();
        words[j] = "4294967295";
        assert_eq!(receipt(12, &summary, &words.join(" ")), None);
    }
    assert!(receipt(11, &summary, &line).is_none());
    assert!(receipt(12, &summary.replace("10 0 0", "10 1 0"), &line).is_none());
    assert!(receipt(12, &summary, &format!("{line} extra")).is_none());
}
