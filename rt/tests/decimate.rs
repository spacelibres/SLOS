use slos_rt::decimate::{FIRST, Filter, STEP};
use slos_rt::window::signed10;
const MARK: u32 = 0xd96a99c3;
fn pack(i: i32, q: i32) -> u32 {
    (i as u32 & 1023) | ((q as u32 & 1023) << 10)
}
fn stream(lengths: &[usize], source: impl Fn(usize) -> u32) -> Vec<[i16; 2]> {
    let mut bank = vec![MARK; 16384];
    let mut input = Vec::new();
    let mut out = Vec::new();
    let mut filter = Filter::default();
    for &n in lengths {
        let start = input.len();
        for k in start..start + n {
            let w = source(k);
            bank[k % 16384] = w;
            input.push(w);
        }
        let mut check = bank.clone();
        let end = (input.len() % 16384) as u32;
        let expected =
            slos_rt::ring::consume_arc(&mut check, (start % 16384) as u32, end, MARK).unwrap();
        let flags = filter.consume(&mut bank, (start % 16384) as u32, end, MARK, |at, w| {
            assert_eq!(at, FIRST + out.len() as u32 * STEP);
            let actual = [w as i16, (w >> 16) as i16];
            // Independent direct convolution in i64, no intermediate state.
            let mut reference = [0i64; 2];
            for (k, c) in [
                1, 4, 10, 20, 35, 56, 84, 120, 161, 204, 246, 284, 315, 336, 344, 336, 315, 284,
                246, 204, 161, 120, 84, 56, 35, 20, 10, 4, 1,
            ]
            .into_iter()
            .enumerate()
            {
                let stop = at as usize - 512 * k;
                for &v in input[stop - 512..stop]
                    .iter()
                    .chain(&input[stop - 640..stop - 128])
                    .chain(&input[stop - 768..stop - 256])
                    .chain(&input[stop - 896..stop - 384])
                {
                    reference[0] += i64::from(signed10(v)) * c;
                    reference[1] += i64::from(signed10(v >> 10)) * c;
                }
            }
            assert_eq!(
                actual,
                reference.map(|v| (v + 131072).div_euclid(262144) as i16)
            );
            out.push(actual);
        });
        assert_eq!(flags, Some(expected));
        assert_eq!(bank, check);
        assert_eq!(filter.consumed() as usize, input.len());
    }
    assert_eq!(out.len(), (input.len() / 4096).saturating_sub(3));
    out
}
#[test]
fn reference_wrap_and_repartition() {
    let source = |k: usize| (k as u32).wrapping_mul(0x79bb55d1).rotate_left(15);
    let mut sizes = [10240; 64];
    for (i, p) in sizes.chunks_mut(2).enumerate() {
        p[0] -= i * 17;
        p[1] += i * 17;
    }
    assert_eq!(stream(&sizes, source), stream(&[10240; 64], source));
}
#[test]
fn rails_and_ties() {
    for (i, q) in [(-512, 511), (511, -512), (0, 0)] {
        assert!(
            stream(&[9600, 11000, 10789], |_| pack(i, q))
                .iter()
                .all(|v| *v == [(32 * i) as i16, (32 * q) as i16])
        );
    }
    let ties = stream(&[10240; 4], |k| {
        if (16128..16384).contains(&k) {
            let x = if k == 16383 { 469 } else { 341 };
            pack(x, -x)
        } else {
            0
        }
    });
    assert_eq!(ties[0], [1, 0]);
}
#[test]
fn poison_on_hole_wrong_cursor_or_late_write() {
    for (bad, start) in [(0, 0), (10000, 0), (10700, 0), (11000, 1)] {
        let mut f = Filter::default();
        let mut bank = vec![MARK; 16384];
        bank[..10240].fill(0);
        bank[bad] ^= MARK;
        assert!(
            f.consume(&mut bank, start, 10240, MARK, |_, _| panic!())
                .is_none()
        );
        bank.fill(MARK);
        bank[..10240].fill(0);
        assert!(
            f.consume(&mut bank, 0, 10240, MARK, |_, _| panic!())
                .is_none()
        );
    }
}
#[test]
fn synthetic_complex_tones() {
    for ratio in [0.0625, 0.9375, 1.0, 1.125, 2.0, 4.0, 8.0] {
        let samples = stream(&[10240; 32], |k| {
            let (q, i) = (std::f64::consts::TAU * ratio * k as f64 / 4096.).sin_cos();
            pack((i * 480.).round() as i32, (q * 480.).round() as i32)
        });
        let gain = (samples
            .iter()
            .map(|[i, q]| f64::from(*i).powi(2) + f64::from(*q).powi(2))
            .sum::<f64>()
            / samples.len() as f64)
            .sqrt()
            / 15360.;
        println!("f/fout={ratio} amplitude={gain:.8}");
        assert!(if ratio < 0.1 {
            (0.97..1.).contains(&gain)
        } else {
            gain < 0.001
        });
    }
}

#[test]
fn every_rotation_disjoint_and_complete() {
    use slos_rt::decimate::Layout;
    for a in 0..16384u32 {
        for n in [9600, 10240, 11000] {
            let ranges = Layout::new(a, (a + n) % 16384).unwrap().ranges();
            let mut cursor = a as usize;
            let mut count = 0;
            for (j, r) in ranges.iter().enumerate() {
                assert_eq!(r.start, cursor);
                assert!(r.end <= 16384);
                if j == 2 || j == 3 {
                    assert_eq!(r.len() % 512, 0);
                }
                cursor = r.end % 16384;
                count += r.len();
                if j == 5 {
                    assert_eq!(count, n as usize);
                }
            }
            assert_eq!(count, 16384);
            assert_eq!(cursor, a as usize);
        }
    }
}
#[test]
fn invalid_or_absent_peer_latches_failure() {
    for result in [None, Some([u32::MAX; slos_rt::decimate::SUMMARY])] {
        let mut filter = Filter::default();
        let mut a = vec![0; 3584];
        let mut b = vec![0; 1024];
        let mut guard = vec![MARK; 6144];
        let parts = [
            [&mut a[..], &mut [][..]],
            [&mut b[..], &mut [][..]],
            [&mut guard[..], &mut [][..]],
        ];
        let layout = slos_rt::decimate::Layout::new(0, 10240).unwrap();
        assert!(
            filter
                .join(layout, parts, MARK, || result, |_, _| panic!())
                .is_none()
        );
        let mut bank = vec![MARK; 16384];
        bank[..10240].fill(0);
        assert!(
            filter
                .consume(&mut bank, 0, 10240, MARK, |_, _| panic!())
                .is_none()
        );
    }
}

#[test]
fn higher_folding_neighborhoods() {
    // Test both sides. At multiples of 8 the rolling sums have unity
    // response, so also check the extra quarter-block zeros.
    for harmonic in [5, 6, 7, 8, 9, 12, 16, 24, 32, 64] {
        let mut peak = 0.0f64;
        for offset in -2..=2 {
            let ratio = f64::from(harmonic) + f64::from(offset) / 16.;
            let samples = stream(&[10240; 16], |k| {
                let (q, i) = (std::f64::consts::TAU * ratio * k as f64 / 4096.).sin_cos();
                pack((i * 480.).round() as i32, (q * 480.).round() as i32)
            });
            let energy: f64 = samples
                .iter()
                .map(|[i, q]| f64::from(*i).powi(2) + f64::from(*q).powi(2))
                .sum();
            let gain = (energy / samples.len() as f64).sqrt() / 15360.;
            let x = std::f64::consts::PI * ratio;
            let comb = if harmonic % 8 == 0 && offset == 0 {
                1.
            } else {
                (x.sin() / (8. * (x / 8.).sin())).powi(4)
            };
            let ideal = ((x / 8.).sin() / (512. * (x / 4096.).sin())
                * comb
                * (x / 16.).cos()
                * (x / 32.).cos())
            .abs();
            assert!((gain - ideal).abs() < 0.001);
            peak = peak.max(gain);
        }
        println!("FOLD harmonic={harmonic} peak={peak:.8}");
        if matches!(harmonic, 8 | 16 | 24) {
            assert!(peak < 0.001);
        }
    }
}
