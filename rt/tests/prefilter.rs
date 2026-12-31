use slos_rt::{
    handoff::{Filter, MARK, live, retire},
    prefilter::{GROUP, LIMIT, STRIDE, TAPS, WINDOW},
};
use std::f64::consts::PI;

#[test]
fn gain_delay_and_alias_budget() {
    let weight = |k: usize| TAPS[k.abs_diff(24)];
    let dc: i32 = (0..49).map(weight).sum();
    let l1: i32 = (0..49).map(|k| weight(k).abs()).sum();
    assert_eq!((dc, l1), (16384, 21396));
    assert_eq!(LIMIT, l1 * 32);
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
            for j in 0..49 {
                let angle = w * ((j * 128) as f64 + 63.5 - delay);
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
    for (p, bound) in peak.into_iter().zip([0.0015, 0.001, 0.042]) {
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

use slos_rt::relay::{check_window, step};
/// Reconstruct a complete sequence of public checkpoints and private rows.
/// Use nonzero offsets and inconsistent inputs; no physical samples needed.
fn packet(index: usize, lengths: [usize; 4]) -> (String, Option<String>, Vec<String>) {
    let base = 32768;
    let mut digest = 4117;
    let mut lines = Vec::new();
    let mut checkpoint = vec![index as u32];
    let gap = index == 14;
    let mut seq = base + if gap { 3359 } else { 53 };
    for (j, len) in lengths.into_iter().enumerate() {
        if gap && j == 2 {
            seq += 104;
        }
        let mut row = [0u32; 34];
        row[..5].copy_from_slice(&[index as u32, j as u32, seq, len as u32, digest]);
        for k in 0..len {
            let xy = if gap {
                [-684672, 684672]
            } else {
                slos_rt::prefilter::reference(6, seq - base - 1)
            };
            digest = step(digest, seq, xy);
            seq += 1;
            row[6 + 2 * k] = (xy[0] + LIMIT) as u32;
            row[7 + 2 * k] = (xy[1] + LIMIT) as u32;
        }
        row[5] = digest;
        checkpoint.extend(&row[2..6]);
        for part in row.as_chunks::<17>().0 {
            lines.push(format!("C6F {} rf=0", numbers(part)));
        }
    }
    if gap {
        (
            format!(
                "C6L 79 1 13328 13224 104 1016 1016 4 3385 3489 123 123 1 104 12 {base} 0 rf=0"
            ),
            Some(format!("C6P {} rf=0", numbers(&checkpoint))),
            lines,
        )
    } else {
        (
            format!("C6V 6 0 104 104 0 8 8 1 0 0 {digest} {digest} 0 0 10 {base} 0 rf=0"),
            None,
            lines,
        )
    }
}
fn numbers(v: &[u32]) -> String {
    v.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
}
#[test]
fn private_batch_replay() {
    for i in [12, 14] {
        let (s, p, lines) = packet(i, [13; 4]);
        let check = |v: &[String]| check_window(i, &s, p.as_deref(), v.iter().map(String::as_str));
        assert_eq!(check(&lines), Some(52));
        for j in 0..8 {
            let mut bad = lines.clone();
            bad.swap(j, (j + 1) % 8);
            assert_eq!(check(&bad), None);
            assert_eq!(check(&lines[..j]), None);
            for k in 1..=17 {
                let mut row: Vec<_> = lines[j].split_whitespace().collect();
                row[k] = "4294967295";
                bad.clone_from(&lines);
                bad[j] = row.join(" ");
                assert_eq!(check(&bad), None, "row={j} field={k}");
            }
        }
        assert_eq!(check(&[lines.clone(), lines].concat()), None);
    }
}
#[test]
fn recovered_batches_must_straddle_the_reported_gap() {
    let (s, p, v) = packet(14, [13, 13, 14, 13]);
    let p = p.unwrap();
    let check = |s: &str, p: Option<&str>| check_window(14, s, p, v.iter().map(String::as_str));
    assert_eq!(check(&s, Some(&p)), Some(53));
    assert_eq!(check(&s, None), None);
    for bad in [
        s.replace("3385", "3386"),
        s.replace("3489", "3490"),
        s.replace("32768", "4294967295"),
    ] {
        assert_eq!(check(&bad, Some(&p)), None);
    }
    for j in 1..=17 {
        let mut words: Vec<_> = p.split_whitespace().collect();
        words[j] = "4294967295";
        assert_eq!(check(&s, Some(&words.join(" "))), None);
    }
}
