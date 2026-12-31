//! Offline qualification against a user-specified single CW reference.
//! The reference oscillator and the analog path require independent verification.
use super::{Result, continuous};
use slos_ipc::iq::Frame;
use std::f64::consts::TAU;

const N: usize = 4096;
const STEP: usize = 64;
type Z = (f64, f64);
fn rotate((i, q): Z, angle: f64) -> Z {
    let (s, c) = angle.sin_cos();
    (i * c - q * s, i * s + q * c)
}
fn measure(samples: &[Z; N], offset: f64, hz: f64) -> Result<(f64, f64)> {
    let (x, y) = samples
        .iter()
        .fold((0., 0.), |(a, b), (i, q)| (a + i, b + q));
    let mut base = [(0., 0.); N];
    let mut total = 0.;
    for (k, &(i, q)) in samples.iter().enumerate() {
        let (u, v) = rotate(
            (i - x / N as f64, q - y / N as f64),
            -TAU * offset * k as f64 / hz,
        );
        base[k] = (u, v);
        total += u * u + v * v
    }
    if total <= 0. {
        return Err("no AC energy".into());
    }
    // Coherent block sums reject aliases of the phase step.
    let blocks = base.as_chunks::<STEP>().0;
    let mut prev = None;
    let (mut re, mut im) = (0f64, 0f64);
    for block in blocks {
        let (a, b) = block.iter().fold((0., 0.), |(x, y), (i, q)| (x + i, y + q));
        if let Some((x, y)) = prev {
            re += x * a + y * b;
            im += x * b - y * a;
        }
        prev = Some((a, b))
    }
    let delta = im.atan2(re) * hz / (TAU * STEP as f64);
    let (i, q) = base.iter().enumerate().fold((0., 0.), |(a, b), (k, &z)| {
        let (u, v) = rotate(z, -TAU * delta * k as f64 / hz);
        (a + u, b + v)
    });
    let fraction = (i * i + q * q) / (N as f64 * total);
    if !fraction.is_finite() || fraction < 0.95 {
        return Err("single-tone energy below 95%".into());
    }
    Ok((delta, fraction))
}
pub fn check(data: &[u8], reference_hz: f64, tolerance: f64) -> Result<()> {
    let run = continuous::inspect(data)?;
    let hz = run.cfg.rate() as f64;
    let offset = reference_hz - run.cfg.mhz as f64 * 1_000_000.;
    if !(0.02..=0.45).contains(&(offset.abs() / hz))
        || !tolerance.is_finite()
        || tolerance <= 0.
        || tolerance > hz / (4 * STEP) as f64
    {
        return Err("invalid reference offset or tolerance".into());
    }
    if run.stats.rail_components != 0 {
        return Err("digital rail hit".into());
    }
    let mut samples = [(0., 0.); N];
    let mut filled = 0;
    let mut windows = 0u64;
    let mut sum = 0.;
    let mut worst = 0f64;
    let mut min = 1f64;
    let mut body = &data[data.iter().position(|b| *b == b'\n').ok_or("header")? + 1..];
    while body.starts_with(b"IQS1") {
        let size = Frame::size(body).map_err(|_| "frame size")?;
        let (raw, rest) = body.split_at_checked(size).ok_or("payload")?;
        let frame = Frame::decode(raw).map_err(|_| "frame")?;
        for (i, q) in frame.pairs() {
            samples[filled] = (i as f64, -(q as f64));
            filled += 1;
            if filled == N {
                let (delta, fraction) = measure(&samples, offset, hz)?;
                worst = worst.max(delta.abs());
                sum += delta;
                min = min.min(fraction);
                windows += 1;
                filled = 0;
            }
        }
        body = rest;
    }
    if windows == 0 || worst > tolerance {
        return Err(format!("reference mismatch: worst={worst:.4} Hz").into());
    }
    println!(
        "windows={windows} unused_tail={filled} mean_error_hz={:.4} worst_abs_hz={worst:.4} minimum_energy_fraction={min:.6}",
        sum / windows as f64
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_frequency_signs_with_bias() {
        let hz = 250000.;
        for offset in [-31250., 31250.] {
            let wave = std::array::from_fn(|k| {
                let (x, y) = rotate((45., 0.), TAU * (offset - 34.5) * k as f64 / hz);
                (x.round() + 9., y.round() - 12.)
            });
            let (freq, power) = measure(&wave, offset, hz).unwrap();
            assert!((freq + 34.5).abs() < 0.1 && power > 0.99);
            assert!(measure(&wave, -offset, hz).is_err());
        }
    }
    #[test]
    fn reject_constant_and_multiple_tones() {
        assert!(measure(&[(3., 2.); N], 31250., 250000.).is_err());
        let two = std::array::from_fn(|k| ((TAU * k as f64 / 8.).cos(), 0.));
        assert!(measure(&two, 31250., 250000.).is_err())
    }
}
