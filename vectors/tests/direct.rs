use slos_rt::window::signed10;
use slos_vectors::{OUTPUTS, TONES, energy, run, word};

#[test]
fn independent_integer_convolution_and_gain() {
    let mut bank = [0; 16384];
    let mut worst = 0.0_f64;
    for tick in 1..=TONES {
        let trace = run(tick, &mut bank);
        for (n, &pair) in trace.iter().enumerate() {
            let stop = (n + 4) * 4096;
            let mut total = [0i64; 2];
            for (block, c) in [
                1, 4, 10, 20, 35, 56, 84, 120, 161, 204, 246, 284, 315, 336, 344, 336, 315, 284,
                246, 204, 161, 120, 84, 56, 35, 20, 10, 4, 1,
            ]
            .into_iter()
            .enumerate()
            {
                for i in 0..512 {
                    let w = word(tick, stop - block * 512 - i - 1);
                    for (k, v) in total.iter_mut().enumerate() {
                        *v += i64::from(signed10(w >> (k * 10))) * c;
                    }
                }
            }
            let expected = total.map(|s| (s + 32768).div_euclid(65536) as i16);
            assert_eq!([pair as i16, (pair >> 16) as i16], expected, "{tick} {n}");
        }
        let gain = (energy(&trace) as f64 / OUTPUTS as f64).sqrt() / 15360.0;
        let x = std::f64::consts::PI * tick as f64 / 16.;
        let boxcar = (x / 8.).sin() / (512. * (x / 4096.).sin());
        let comb = x.sin() / (8. * (x / 8.).sin());
        let ideal = (boxcar * comb.powi(4)).abs();
        assert!((gain - ideal).abs() < 0.001, "{tick}: {gain} vs {ideal}");
        if tick <= 2 {
            assert!(gain >= 0.90);
        }
        if tick >= 14 && tick % 16 <= 2 || tick % 16 >= 14 {
            worst = worst.max(gain);
        }
        println!("TONE tick={tick} measured={gain:.8} ideal={ideal:.8}");
    }
    println!("folding maximum={worst:.8}");
    assert!(worst < 0.001);
}

#[test]
fn exact_phase_and_quadrature() {
    for (k, i, q) in [
        (0, 480, 0),
        (16384, 0, 480),
        (32768, -480, 0),
        (49152, 0, -480),
        (65536, 480, 0),
    ] {
        let w = word(1, k);
        assert_eq!([signed10(w), signed10(w >> 10)], [i, q]);
    }
}
