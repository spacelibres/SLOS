//! Direct time-domain reference in input-code units, before Q5 rounding.
//! Separate the floating filter response, input quantization, table error
//! and final rounding. RMS differences are correlated and do not add.
use slos_rt::window::signed10;
use slos_vectors::{OUTPUTS, run, word};

#[test]
fn separate_input_and_output_errors() {
    // Expand one 512-tap mean, four 8-way means and 16 shifted copies.
    let mut taps = vec![1u32; 512];
    for (step, n) in [(512, 8), (512, 8), (512, 8), (512, 8), (32, 16)] {
        let mut next = vec![0; taps.len() + step * (n - 1)];
        for (k, &v) in taps.iter().enumerate() {
            for j in 0..n {
                next[k + j * step] += v;
            }
        }
        taps = next;
    }
    assert_eq!(taps.len(), 15328);
    assert_eq!(taps.iter().sum::<u32>(), 1 << 25);
    let mut bank = [0; 16384];
    let mut peak = [0.0_f64; 2];
    for case in 88..=92 {
        let tick = case + 934;
        let traces = [run(case, &mut bank), run(case + 5, &mut bank)];
        let mut ss = [0.0; 9];
        for out in 0..OUTPUTS {
            let mut acc = [[0.0; 4]; 2];
            for (offset, &weight) in taps.iter().enumerate() {
                let index = (out + 4) * 4096 - offset - 1;
                let theta =
                    std::f64::consts::TAU * ((index * tick as usize) % 65536) as f64 / 65536.;
                let (q, i) = theta.sin_cos();
                let a = word(case, index);
                let b = word(case + 5, index);
                for (lane, v) in [480. * i, 480. * q].into_iter().enumerate() {
                    let c = f64::from(signed10(a >> (lane * 10)));
                    let d = f64::from(signed10(b >> (lane * 10)));
                    assert!((d - v).abs() <= 1.01);
                    for (s, x) in acc[lane].iter_mut().zip([v, v.round(), c, d]) {
                        *s += x * f64::from(weight);
                    }
                }
            }
            for (lane, raw) in acc.iter().enumerate() {
                let [ideal, quant, coarse, fine] = raw.map(|v| v / 33554432.);
                let [a, b] = traces
                    .each_ref()
                    .map(|t| f64::from((t[out] >> (lane * 16)) as i16) / 32.);
                let round = |x: f64| (x * 32. + 0.5).floor() / 32.;
                assert_eq!([a, b], [round(coarse), round(fine)]);
                for (s, x) in ss.iter_mut().zip([
                    ideal,
                    quant - ideal,
                    coarse - quant,
                    fine - quant,
                    a - coarse,
                    b - fine,
                    a,
                    b,
                    round(quant),
                ]) {
                    *s += x * x;
                }
            }
        }
        let [ideal, input, table, lerp, q5a, q5b, a, b, reference] =
            ss.map(|s| (s / OUTPUTS as f64).sqrt() / 480.);
        println!(
            "ERRORS tick={tick} ideal={ideal:.12} input={input:.12} table={table:.12} interp={lerp:.12} q5_table={q5a:.12} q5_interp={q5b:.12} out_table={a:.12} out_interp={b:.12} out_reference={reference:.12}"
        );
        assert_eq!(reference, 0.);
        peak = [peak[0].max(a), peak[1].max(b)];
    }
    assert!(peak[0] > 0.00095 && peak[1] < peak[0]);
}
