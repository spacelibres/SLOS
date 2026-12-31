//! Independent host checks on acquisition order, trim calculation and
//! held-out windows. Values here are code counts, never volts or dB.
use super::{Read, Result, Write, fields, moments};

pub(crate) const KEYS: [&str; 16] = [
    "RXDAL",
    "RXDAH",
    "RXDBL",
    "RXDBH",
    "RXDCL",
    "RXDCH",
    "RXDDL",
    "RXDDH",
    "RXDREF",
    "RXDSTEP",
    "RXDFIT",
    "RXDTEST",
    "RXDRETURN",
    "RXDSET",
    "RXDELAY",
    "RXREBOOT",
];
type Rows = [[u32; 11]; 16];
type Stats = [(f64, f64); 2];

fn summary([n, a, b, c, d, e, f, g, h, i, q]: [u32; 11]) -> Result<Stats> {
    if n != 4096 || !(4..=4092).contains(&i) || !(4..=4092).contains(&q) {
        return Err("DC sample or transition count".into());
    }
    Ok([moments([a, b, c, d])?, moments([e, f, g, h])?])
}

struct Observation {
    baseline: Stats,
    held: Stats,
    returned: Stats,
    headroom: u32,
    codes: [u32; 2],
}

fn verify(rows: &Rows) -> Result<Observation> {
    let [version, low, high, fi, fq, ti, tq, ci, cq, wait, done] = rows[13];
    if [version, low, high, ci, cq, wait, done] != [1, 240, 272, 256, 256, 20000, 1]
        || !matches!(
            rows[14],
            [2, 463, 65536, 1, 62..=74, 1024, 0, 0, 0, 1, 1024]
        )
        || !matches!(rows[15], [2, 463, 65536, 1, 62..=74, 1024, 0, 0, 0, 1, 0])
    {
        return Err("DC settings or recovery".into());
    }

    let mut slopes = [0.; 2];
    for (index, ends) in rows[..8].as_chunks::<2>().0.iter().enumerate() {
        let left = summary(ends[0])?;
        let right = summary(ends[1])?;
        let axis = 1 - index % 2;
        let delta = right[axis].0 - left[axis].0;
        if !(12.0..=48.0).contains(&delta) || (right[1 - axis].0 - left[1 - axis].0).abs() > 3.0 {
            return Err("DC weak or coupled controls".into());
        }
        if index < 2 {
            if left[axis].0 >= 0. || right[axis].0 <= 0. {
                return Err("DC zero outside sweep".into());
            }
            slopes[axis] = delta / 32.;
        }
    }
    let baseline = summary(rows[8])?;
    let step = summary(rows[9])?;
    let fit = summary(rows[10])?;
    let held = summary(rows[11])?;
    let returned = summary(rows[12])?;
    let mut codes = [256; 2];
    // Exactly represented dyadic means. Round the movement before adding
    // to the previous code to preserve the signed half-step rule.
    for (stats, target) in [(baseline, [fi, fq]), (step, [ti, tq])] {
        for axis in 0..2 {
            let predicted = codes[axis] as f64 - (stats[axis].0 / slopes[axis]).round();
            if !(240..=272).contains(&target[axis]) || predicted != f64::from(target[axis]) {
                return Err("DC correction differs from measured response".into());
            }
        }
        codes = target;
    }
    for axis in 0..2 {
        if fit[axis].0.abs() > 2.0
            || held[axis].0.abs() > 2.0
            || (returned[axis].0 - baseline[axis].0).abs() > 2.0
        {
            return Err("DC residual or return drift exceeds two codes".into());
        }
    }
    let peak = |s: Stats| s[0].0.abs().max(s[1].0.abs());
    if peak(held) >= peak(baseline) || peak(held) >= peak(returned) {
        return Err("DC peak did not decrease vs both controls".into());
    }
    let r = rows[11];
    let headroom = r[1].min(1023 - r[2]).min(r[5]).min(1023 - r[6]);
    Ok(Observation {
        baseline,
        held,
        returned,
        headroom,
        codes,
    })
}

pub(super) fn check(link: &mut (impl Read + Write)) -> Result<()> {
    let mut rows = [[0; 11]; 16];
    for (key, row) in KEYS.into_iter().zip(&mut rows) {
        *row = fields(link, key)?;
    }
    for (key, row) in KEYS.into_iter().zip(rows) {
        if fields::<11>(link, key)? != row {
            return Err("DC cache changed".into());
        }
    }
    let Observation {
        baseline,
        held,
        returned,
        headroom,
        codes,
    } = verify(&rows)?;
    println!(
        "DC codes_iq={},{} before={:.4},{:.4} held={:.4},{:.4} sd={:.4},{:.4} return={:.4},{:.4} rail_margin={} rf=0",
        codes[0],
        codes[1],
        baseline[0].0,
        baseline[1].0,
        held[0].0,
        held[1].0,
        held[0].1,
        held[1].1,
        returned[0].0,
        returned[1].0,
        headroom
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const RUNS: [&str; 6] = [
        include_str!("../../../verification/v12/rx.txt"),
        include_str!("../../../verification/v12/rx2.txt"),
        include_str!("../../../verification/v12/rx3.txt"),
        include_str!("../../../verification/v12/rx4.txt"),
        include_str!("../../../verification/v12/rx5.txt"),
        include_str!("../../../verification/v12/rx6.txt"),
    ];

    fn load(log: &str) -> Rows {
        let mut rows = [[0; 11]; 16];
        for (key, row) in KEYS.into_iter().zip(&mut rows) {
            let mut lines = log
                .lines()
                .filter_map(|line| line.strip_prefix(key)?.strip_prefix(' '));
            let line = lines.next().unwrap();
            assert_eq!(lines.next(), Some(line));
            assert_eq!(lines.next(), None);
            *row = line
                .split_whitespace()
                .map(|v| v.parse::<u32>().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
        }
        rows
    }

    #[test]
    fn reproduce_board_trim_and_held_out_error() {
        let mut worst = [0.0_f64; 2];
        for log in RUNS {
            let rows = load(log);
            let obs = verify(&rows).unwrap();
            let sweep = core::array::from_fn(|i| {
                core::array::from_fn(|j| {
                    let r = rows[2 * i + j];
                    [r[3], r[7]]
                })
            });
            let model = slos_rt::dc::Response::fit(sweep).unwrap();
            let mut codes = [256; 2];
            for r in [rows[8], rows[9]] {
                codes = model.step(codes, [r[3], r[7]]).unwrap();
            }
            assert_eq!(codes, obs.codes);
            for (max, (mean, _)) in worst.iter_mut().zip(obs.held) {
                *max = max.max(mean.abs());
            }
            let deltas: [(f64, f64); 4] = core::array::from_fn(|i| {
                let l = summary(rows[2 * i]).unwrap();
                let h = summary(rows[2 * i + 1]).unwrap();
                (h[0].0 - l[0].0, h[1].0 - l[1].0)
            });
            println!("endpoint changes [I,Q] {deltas:.4?}");
        }
        println!("largest held absolute means {worst:.6?}");
    }

    #[test]
    fn reject_changed_codes_windows_and_incomplete_recovery() {
        let original = load(RUNS[0]);
        for (r, c, v) in [
            (0, 0, 4095),
            (1, 9, 4093),
            (2, 10, 3),
            (4, 1, 0),
            (7, 4, u32::MAX),
            (13, 3, 249),
            (13, 6, 257),
            (13, 9, 0),
            (13, 10, 0),
            (14, 10, 0),
            (15, 10, 1024),
            (15, 9, 0),
        ] {
            let mut bad = original;
            bad[r][c] = v;
            assert!(verify(&bad).is_err(), "{r} {c}");
        }
        for (target, source) in [(11, 8), (10, 8), (12, 10), (0, 1), (2, 0)] {
            let mut bad = original;
            bad[target] = bad[source];
            assert!(verify(&bad).is_err(), "{target} {source}");
        }
    }
}
