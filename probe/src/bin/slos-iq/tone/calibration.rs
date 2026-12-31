//! IQ imbalance on a controlled, isolated single tone. The first window
//! trains a frozen correction. Every subsequent window is held out.
use super::{N, Result, TAU, Z};
fn mul((a, b): Z, (x, y): Z) -> Z {
    (a * x - b * y, b * x + a * y)
}
fn sub(a: Z, b: Z) -> Z {
    (a.0 - b.0, a.1 - b.1)
}
fn norm(z: Z) -> f64 {
    z.0.hypot(z.1)
}

struct Model {
    dc: Z,
    k: Z,
    amplitude: f64,
}
impl Model {
    fn fit(samples: &[Z; N], cycles: f64) -> Result<Self> {
        // Two regressions against [1, cos, sin]. Center both regressors
        // before solving to avoid mixing DC into a non-bin-centred tone.
        let n = N as f64;
        let basis = |i: usize| {
            let (s, c) = (TAU * cycles * i as f64).sin_cos();
            (c, s)
        };
        let (mut mx, mut my, mut mc, mut ms) = (0., 0., 0., 0.);
        for (i, &(x, y)) in samples.iter().enumerate() {
            let (c, s) = basis(i);
            mx += x;
            my += y;
            mc += c;
            ms += s;
        }
        let (mx, my, mc, ms) = (mx / n, my / n, mc / n, ms / n);
        let (mut cc, mut ss, mut cs) = (0., 0., 0.);
        let (mut xc, mut xs, mut yc, mut ys) = (0., 0., 0., 0.);
        for (i, &(x, y)) in samples.iter().enumerate() {
            let (c, s) = sub(basis(i), (mc, ms));
            cc += c * c;
            ss += s * s;
            cs += c * s;
            xc += (x - mx) * c;
            xs += (x - mx) * s;
            yc += (y - my) * c;
            ys += (y - my) * s;
        }
        let det = cc * ss - cs * cs;
        if !det.is_finite() || det < n * n / 8. {
            return Err("ill-conditioned reference".into());
        }
        let solve = |c, s| ((c * ss - s * cs) / det, (s * cc - c * cs) / det);
        let (a, b) = solve(xc, xs);
        let (d, e) = solve(yc, ys);
        let dc = (mx - a * mc - b * ms, my - d * mc - e * ms);
        // z = dc + u exp(jt) + v exp(-jt). k = v / conj(u).
        let u = ((a + e) / 2., (d - b) / 2.);
        let v = ((a - e) / 2., (d + b) / 2.);
        let amplitude = norm(u);
        if !amplitude.is_finite() || amplitude < 4. || norm(v) > 0.2 * amplitude {
            return Err("weak or imbalanced reference".into());
        }
        let power = amplitude * amplitude;
        let k = mul(v, (u.0 / power, u.1 / power));
        Ok(Self { dc, k, amplitude })
    }
    fn apply(&self, z: Z) -> Z {
        let (x, y) = sub(z, self.dc);
        let (a, b) = sub((x, y), mul(self.k, (x, -y)));
        let scale = 1. - (self.k.0 * self.k.0 + self.k.1 * self.k.1);
        (a / scale, b / scale)
    }
}

#[derive(Default)]
pub(super) struct Check {
    fit: Option<Model>,
    held: u64,
    worst_dc: f64,
    worst_image: f64,
}
impl Check {
    pub(super) fn push(&mut self, samples: &[Z; N], cycles: f64) -> Result<()> {
        let Some(fit) = &self.fit else {
            self.fit = Some(Model::fit(samples, cycles)?);
            return Ok(());
        };
        let corrected = std::array::from_fn(|i| fit.apply(samples[i]));
        let residual = Model::fit(&corrected, cycles)?;
        let dc = norm(residual.dc) / residual.amplitude;
        let image = norm(residual.k);
        if !dc.is_finite() || !image.is_finite() || dc > 0.02 || image > 0.02 {
            return Err("held-out DC or image above 2%".into());
        }
        self.worst_dc = self.worst_dc.max(dc);
        self.worst_image = self.worst_image.max(image);
        self.held += 1;
        Ok(())
    }
    pub(super) fn report(&self) -> Result<()> {
        if self.held == 0 {
            return Err("missing independent validation window".into());
        }
        let m = self.fit.as_ref().ok_or("missing fit")?;
        println!(
            "digital_only dc_i={:.6} dc_q={:.6} k_re={:.8} k_im={:.8} held_out={} worst_dc_ratio={:.6} worst_image_ratio={:.6}",
            m.dc.0, m.dc.1, m.k.0, m.k.1, self.held, self.worst_dc, self.worst_image
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const F: f64 = 0.12345;
    fn wave(f: f64, phase: f64, k: Z, dc: Z) -> [Z; N] {
        std::array::from_fn(|i| {
            let (s, c) = (TAU * f * i as f64 + phase).sin_cos();
            let (x, y) = mul(k, (c, -s));
            (
                (dc.0 + 80. * (c + x)).round(),
                (dc.1 + 80. * (s + y)).round(),
            )
        })
    }
    #[test]
    fn estimated_frequency_and_frozen_correction_on_both_sides() {
        for f in [-F, F] {
            let mut check = Check::default();
            let k = (0.08, -0.05);
            for phase in [0., 1.23, 4.7] {
                let samples = wave(f, phase, k, (8., -6.));
                let nominal = f * 250000. - 34.5;
                let (delta, _) = super::super::measure(&samples, nominal, 250000.).unwrap();
                check.push(&samples, (nominal + delta) / 250000.).unwrap()
            }
            check.report().unwrap();
            let model = check.fit.unwrap();
            assert!(norm(sub(model.k, k)) < 0.001);
            assert!(norm(sub(model.dc, (8., -6.))) < 0.05);
            assert!(check.worst_image < 0.001 && check.worst_dc < 0.001)
        }
    }
    #[test]
    fn training_alone_or_reference_change_cannot_pass() {
        for (dc, k) in [((5., 0.), (0., 0.)), ((0., 0.), (0., 0.1))] {
            let mut check = Check::default();
            check.push(&wave(F, 0., (0., 0.), (0., 0.)), F).unwrap();
            assert!(check.report().is_err());
            assert!(check.push(&wave(F, 2., k, dc), F).is_err())
        }
    }
    #[test]
    fn refuse_singular_weak_or_large_images() {
        assert!(Model::fit(&[(2., 0.); N], F).is_err());
        let bad = wave(F, 0., (0.25, 0.), (0., 0.));
        assert!(Model::fit(&bad, 0.).is_err());
        assert!(Model::fit(&bad, F).is_err())
    }
}
