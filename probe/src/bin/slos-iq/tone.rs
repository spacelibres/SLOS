//! Offline qualification against a user-specified single CW reference.
//! The reference oscillator and the analog path require independent verification.
mod calibration;
pub(crate) mod lo;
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
pub fn check(data: &[u8], reference_hz: f64, tolerance: f64, calibrate: bool) -> Result<()> {
    let mode = if calibrate {
        Mode::Calibration(tolerance)
    } else {
        Mode::Tone(tolerance)
    };
    let reading = analyze(data, reference_hz, mode)?;
    println!(
        "windows={} unused_tail={} mean_error_hz={:.4} worst_abs_hz={:.4} minimum_energy_fraction={:.6}",
        reading.windows, reading.tail, reading.mean, reading.worst, reading.energy
    );
    Ok(())
}

struct Reading {
    cfg: continuous::Setup,
    gain: Option<u8>,
    offset: f64,
    windows: u64,
    tail: usize,
    mean: f64,
    min_delta: f64,
    max_delta: f64,
    worst: f64,
    energy: f64,
}

enum Mode {
    Tone(f64),
    Calibration(f64),
    Bracket,
}

fn analyze(data: &[u8], reference_hz: f64, mode: Mode) -> Result<Reading> {
    let mut check = matches!(mode, Mode::Calibration(_)).then(calibration::Check::default);
    let fixed_gain = !matches!(mode, Mode::Tone(_));
    let run = continuous::inspect(data)?;
    let hz = run.cfg.rate() as f64;
    let tolerance = match mode {
        Mode::Tone(t) | Mode::Calibration(t) => t,
        Mode::Bracket => hz / (4 * STEP) as f64,
    };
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
    let mut gain = None;
    let mut sum = 0.;
    let mut min_delta = f64::INFINITY;
    let mut max_delta = f64::NEG_INFINITY;
    let mut worst = 0f64;
    let mut min = 1f64;
    let mut body = &data[data.iter().position(|b| *b == b'\n').ok_or("header")? + 1..];
    while body.starts_with(b"IQS1") {
        let size = Frame::size(body).map_err(|_| "frame size")?;
        let (raw, rest) = body.split_at_checked(size).ok_or("payload")?;
        let frame = Frame::decode(raw).map_err(|_| "frame")?;
        if fixed_gain && *gain.get_or_insert(frame.gain) != frame.gain {
            return Err("gain changed during calibration".into());
        }
        for (i, q) in frame.pairs() {
            samples[filled] = (i as f64, -(q as f64));
            filled += 1;
            if filled == N {
                let (delta, fraction) = measure(&samples, offset, hz)?;
                if let Some(c) = &mut check {
                    c.push(&samples, (offset + delta) / hz)?;
                }
                min_delta = min_delta.min(delta);
                max_delta = max_delta.max(delta);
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
    if let Some(c) = check {
        c.report()?;
    }
    Ok(Reading {
        cfg: run.cfg,
        gain,
        offset,
        windows,
        tail: filled,
        mean: sum / windows as f64,
        min_delta,
        max_delta,
        worst,
        energy: min,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_iqs1_calibration_with_inverted_q_and_gain_change() {
        let mut data = b"IQS 16000000 256 8 7 0 2437\n".to_vec();
        let mut last = 0;
        for seq in 0u32..128 {
            last = data.len();
            data.extend(b"IQS1");
            data.extend(seq.to_le_bytes());
            data.extend((u64::from(seq) * 512).to_le_bytes());
            data.extend([0, 2, 8, 0, 0, 1, 9, 7]);
            for i in 0..512 {
                let (s, c) = (TAU * (seq * 512 + i) as f64 / 8.).sin_cos();
                data.push((83. * c + 2. * s + 5.).round() as i8 as u8);
                data.push(-(77. * s + 2. * c - 4.).round() as i8 as u8);
            }
            data.extend(crate::fsb::crc(&data[last..]).to_le_bytes());
        }
        let crc = data.len() - 4;
        data.extend(b"IQSEND 0 0 1301 16777216 1048576 6 0 128 0 0 0 0\n");
        let test = |bytes: &[u8]| check(bytes, 2_437_007_812.5, 1., true);
        test(&data).unwrap();
        assert!(check(&data, 2_437_007_822.5, 1., true).is_err());
        data[last + 22] += 1;
        assert!(test(&data).is_err());
        let fixed = crate::fsb::crc(&data[last..crc]).to_le_bytes();
        data[crc..crc + 4].copy_from_slice(&fixed);
        assert_eq!(
            test(&data).unwrap_err().to_string(),
            "gain changed during calibration"
        )
    }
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
