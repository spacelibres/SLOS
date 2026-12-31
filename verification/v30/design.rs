//! Reproduce the design, independently of timing and hardware. Run with rustc -O.
//! Fit the group response against the continuous boxcar approximation, then
//! verify the quantized coefficients against the discrete response in the tests.
use std::f64::consts::PI;
const N: usize = 24;
type Row = [f64; N];
fn solve(mut matrix: [[f64; N + 1]; N]) -> Row {
    // Fixed normal equations, no data-dependent inputs.
    for i in 0..N {
        let diag = matrix[i][i];
        assert!(diag.abs() > 1e-10);
        for e in &mut matrix[i][i..] {
            *e /= diag;
        }
        let pivot = matrix[i];
        for (j, row) in matrix.iter_mut().enumerate() {
            if j == i {
                continue;
            }
            let factor = row[i];
            for (v, x) in row[i..].iter_mut().zip(&pivot[i..]) {
                *v -= factor * x;
            }
        }
    }
    matrix.map(|r| r[N])
}
fn main() {
    let mut rows = Vec::new();
    for grid in 0..=4096 {
        let f = grid as f64 / 1024.;
        if f > 0.2 && f < 0.8 {
            continue;
        }
        let pass = f <= 0.2;
        let angle = PI * f / 8.;
        let gain = if grid == 0 { 1. } else { angle.sin() / angle };
        // Eliminate the center coefficient to preserve exactly unit DC gain.
        let basis: Row =
            std::array::from_fn(|j| 2. * ((2. * (j + 1) as f64 * angle).cos() - 1.) * gain);
        rows.push((
            if pass { 1. - gain } else { -gain },
            basis,
            if pass { 1. } else { 2. },
            1.,
        ));
    }
    let mut taps = [0.; N];
    for _ in 0..10 {
        let mut matrix = [[0.; N + 1]; N];
        for (target, x, w, extra) in &rows {
            for (i, row) in matrix.iter_mut().enumerate() {
                for (v, col) in row.iter_mut().zip(x.iter().chain([target])) {
                    *v += w * w * extra * x[i] * col;
                }
            }
        }
        taps = solve(matrix);
        let mut peak = 0f64;
        for (target, x, w, v) in &mut rows {
            let error = taps
                .iter()
                .zip(x)
                .fold(-*target, |s, (a, b)| s + a * *b)
                .abs()
                * *w;
            *v *= error.max(1e-8).sqrt();
            peak = peak.max(*v);
        }
        for row in &mut rows {
            row.3 /= peak;
        }
    }
    let outer = taps.map(|v| (v * 16384.).round() as i32);
    let center = 16384 - 2 * outer.iter().sum::<i32>();
    println!("center={center} outer={outer:?}");
    assert_eq!(center, 1994);
    assert_eq!(
        outer,
        [
            1937, 1777, 1529, 1223, 892, 567, 277, 45, -120, -217, -252, -238, -194, -135, -74,
            -23, 14, 35, 42, 40, 31, 21, 12, 6
        ]
    );
}
