//! Average 1024-point complex periodograms without joining disjoint bursts.
use super::{Result, fsb};
use std::{f64::consts::TAU, fmt::Write};
const N: usize = 1024;
type Pair = (f64, f64);
fn fft(x: &mut [Pair; N]) {
    for i in 0..N {
        let j = i.reverse_bits() >> (usize::BITS - N.ilog2());
        if j > i {
            x.swap(i, j)
        }
    }
    let mut len = 2;
    while len <= N {
        let half = len / 2;
        for k in 0..half {
            let (sin, cos) = (-TAU * k as f64 / len as f64).sin_cos();
            for block in x.chunks_exact_mut(len) {
                let (a, b) = block[k];
                let (i, q) = block[k + half];
                let (c, d) = (i * cos - q * sin, q * cos + i * sin);
                block[k] = (a + c, b + d);
                block[k + half] = (a - c, b - d);
            }
        }
        len *= 2
    }
}
pub fn csv(file: &[u8]) -> Result<String> {
    let r = fsb::inspect(file)?;
    let width = usize::from(r.bits) / 4;
    let window: [f64; N] = std::array::from_fn(|i| 0.5 - 0.5 * (TAU * i as f64 / N as f64).cos());
    let mut power = [0.; N];
    for rec in file.chunks_exact(file.len() / r.snapshots) {
        let raw = &rec[13..];
        let scale = f64::from(1u32 << raw[38]);
        for samples in raw[52..raw.len() - 4].chunks_exact(N * width) {
            let mut x = std::array::from_fn(|k| {
                let (i, q) = fsb::unpack(&samples[k * width..(k + 1) * width]);
                (f64::from(i), f64::from(q))
            });
            let mean = x.iter().fold((0., 0.), |(a, b), (i, q)| (a + i, b + q));
            for (v, w) in x.iter_mut().zip(window) {
                v.0 = (v.0 - mean.0 / N as f64) * w * scale;
                v.1 = (v.1 - mean.1 / N as f64) * w * scale;
            }
            fft(&mut x);
            for (bin, (a, b)) in power.iter_mut().zip(x) {
                *bin += a * a + b * b
            }
        }
    }
    let peak = power.iter().copied().fold(0., f64::max);
    if peak <= 0. {
        return Err("no AC power in complete windows".into());
    }
    let mut table = "nominal_hz,offset_hz,db_relative_to_peak\n".to_owned();
    for i in 0..N {
        let offset = (i as i64 - N as i64 / 2) * 15625;
        let hz = i64::from(r.mhz) * 1_000_000 + offset;
        let relative = power[(i + N / 2) % N] / peak;
        writeln!(&mut table, "{hz},{offset},{:.6}", 10. * relative.log10())?;
    }
    Ok(table)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_complex_tone_and_energy() {
        for bin in [-115i32, 83] {
            let mut x = std::array::from_fn(|n| {
                let (q, i) = (TAU * bin as f64 * n as f64 / N as f64).sin_cos();
                (i, q)
            });
            fft(&mut x);
            let energy = x.map(|(i, q)| i * i + q * q);
            let expected = (N * N) as f64;
            assert!((energy.iter().sum::<f64>() - expected).abs() < 1e-6);
            assert!((energy[bin.rem_euclid(N as i32) as usize] - expected).abs() < 1e-6);
        }
    }
    #[test]
    fn calibrated_axis_only_in_nominal_units() {
        let mut data = vec![];
        fsb::wrap(&mut fsb::fixture(0), 1., &mut data).unwrap();
        let csv = csv(&data).unwrap();
        assert_eq!(csv.lines().count(), 1025);
        assert!(csv.lines().nth(513).unwrap().starts_with("2437000000,0,"));
    }
}
