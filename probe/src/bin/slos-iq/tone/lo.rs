//! Offline, passive three-reference check. Infer the center error and
//! sample-rate scale from two sweeps, then test a distinct interior tone.
use super::{Mode, Reading, Result, analyze};

struct Estimate {
    center_hz: f64,
    clock_ppm: f64,
    worst_hz: f64,
}

fn fit([low, high, held]: [Reading; 3], tolerance: f64) -> Result<Estimate> {
    let hz = low.cfg.rate() as f64;
    if !(0. < tolerance && tolerance <= hz / 1024.)
        || low.offset > -0.10 * hz
        || high.offset < 0.10 * hz
        || held.offset - low.offset < 0.05 * hz
        || high.offset - held.offset < 0.05 * hz
    {
        return Err("need separated bracketing references and positive bounded tolerance".into());
    }
    for r in [&low, &high, &held] {
        if r.cfg != low.cfg
            || r.gain != low.gain
            || r.gain.is_none()
            || r.windows < 2
            || r.tail != 0
        {
            return Err("LO check requires matching settings and complete windows".into());
        }
    }
    // If x is the source offset from nominal center, and y is measured
    // in nominal sample-clock units, x = center_error + rate_scale*y.
    let a = low.offset + low.mean;
    let b = high.offset + high.mean;
    if b <= a {
        return Err("non-increasing offsets".into());
    }
    let scale = (high.offset - low.offset) / (b - a);
    let center_hz = low.offset - scale * a;
    let mut worst = 0.0_f64;
    for r in [&low, &high, &held] {
        for delta in [r.min_delta, r.max_delta] {
            let residual = r.offset - center_hz - scale * (r.offset + delta);
            if !residual.is_finite() || residual.abs() > tolerance {
                return Err("LO model inconsistent across windows".into());
            }
            worst = worst.max(residual.abs());
        }
    }
    Ok(Estimate {
        center_hz,
        clock_ppm: (scale - 1.) * 1e6,
        worst_hz: worst,
    })
}

fn read((path, reference): (&str, f64)) -> Result<Reading> {
    let data = crate::session(path)?;
    analyze(&data, reference, Mode::Bracket)
}

pub(crate) fn check([low, high, held]: [(&str, f64); 3], tolerance: f64) -> Result<()> {
    let runs = [read(low)?, read(high)?, read(held)?];
    let counts = runs.each_ref().map(|r| r.windows);
    let Estimate {
        center_hz,
        clock_ppm,
        worst_hz,
    } = fit(runs, tolerance)?;
    println!(
        "offline_model windows={counts:?} center_error_hz={center_hz:.5} sample_clock_ppm={clock_ppm:.4} worst_residual_hz={worst_hz:.5} rf=0"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    // IQS1 with independent center shift and sample-clock scaling.
    fn session(offset: f64, center: f64, ppm: f64) -> Vec<u8> {
        let mut data = b"IQS 16000000 256 8 7 0 2437\n".to_vec();
        let observed = (offset - center) / (1. + ppm / 1e6);
        for seq in 0u32..128 {
            let start = data.len();
            data.extend(b"IQS1");
            data.extend(seq.to_le_bytes());
            data.extend((u64::from(seq) * 512).to_le_bytes());
            data.extend([0, 2, 8, 0, 0, 1, 9, 7]);
            for k in 0..512 {
                let (s, c) = (TAU * f64::from(seq * 512 + k) * observed / 62500.).sin_cos();
                data.extend([
                    (90. * c + 2.).round() as i8 as u8,
                    (-90. * s - 3.).round() as i8 as u8,
                ]);
            }
            data.extend(crate::fsb::crc(&data[start..]).to_le_bytes());
        }
        data.extend(b"IQSEND 0 0 1301 16777216 1048576 6 0 128 0 0 0 0\n");
        data
    }
    fn readings(center: f64, ppm: f64) -> [Reading; 3] {
        [-16000., 20000., -4500.]
            .map(|x| analyze(&session(x, center, ppm), 2437000000. + x, Mode::Bracket).unwrap())
    }
    #[test]
    fn recover_signed_shifts_and_independent_clock_scale() {
        for (center, ppm) in [(34., 25.), (-60., -48.), (0., 0.)] {
            let result = fit(readings(center, ppm), 0.1).unwrap();
            assert!((result.center_hz - center).abs() < 0.02);
            assert!((result.clock_ppm - ppm).abs() < 0.5);
            assert!(result.worst_hz < 0.1);
        }
    }
    #[test]
    fn held_tone_cannot_change_fit_or_hide_drift() {
        let mut r = readings(30., 25.);
        r[2] = analyze(&session(-4500., 32., 25.), 2436995500., Mode::Bracket).unwrap();
        assert!(fit(r, 0.5).is_err());
        let mut r = readings(30., 25.);
        r[0].max_delta += 3.;
        assert!(fit(r, 0.5).is_err());
    }
    #[test]
    fn reject_degenerate_and_mixed_runs() {
        let mut r = readings(10., 0.);
        r[2].offset = r[0].offset;
        assert!(fit(r, 1.).is_err());
        let mut r = readings(10., 0.);
        r[1].gain = Some(8);
        assert!(fit(r, 1.).is_err());
        let mut r = readings(10., 0.);
        r[2].cfg.mhz += 1;
        assert!(fit(r, 1.).is_err());
        assert!(fit(readings(10., 0.), f64::NAN).is_err());
    }
}
