use crate::tools::Result;
use serde_json::{Value, json};
use slos_rt::c6_domain::{self, PHASES, RECORDS, WORDS};

const BOOTS: [&str; 2] = [
    include_str!("../../../verification/v31/c6-domain.txt"),
    include_str!("../../../verification/v31/c6-domain2.txt"),
];
const LIVE: [&str; 2] = [
    include_str!("../../../verification/v31/c6-handoff.txt"),
    include_str!("../../../verification/v31/c6-repeat.txt"),
];

fn audit(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.31 domain 1000 rf=0") {
        return Err("domain header");
    }
    let a = c6_domain::verify(lines.by_ref().take(3 * PHASES * RECORDS))
        .ok_or("invalid clock controls or aggregates")?;
    if lines.next() != Some(a.summary().to_string().as_str()) {
        return Err("domain totals");
    }
    let (expiry, gap, adc) = super::timing(lines)?;
    let variances = a
        .by_phase
        .map(|pair| pair.map(|sum| f64::from(sum) / 49152.0));
    Ok(
        json!({"windows":RECORDS*PHASES,"words":WORDS*PHASES*RECORDS,
    "completions":a.completions,"short_long_us":a.elapsed,"varying_completed":a.varying,
    "exact_windows":a.exact,"both_sums_windows":a.matched_sums,
    "worst_mean_q12":a.worst_mean_q12,"worst_energy_q12":a.worst_energy_q12,
    "variance_fe_anchor_by_phase":variances,"fragment_us":expiry,"max_host_gap_us":gap,
    "after_domain":adc,"rf_verified":false}),
    )
}
pub(super) fn verify() -> Result<Value> {
    Ok(
        json!({"source":"embedded verification/v31 domain and handoff",
    "clock_order":["off","enable","force","both"],"antenna_order":["board","external","external","board"],
    "trials":[audit(BOOTS[0])?,audit(BOOTS[1])?],
    "handoffs":[super::relay::concurrent(LIVE[0])?,super::relay::concurrent(LIVE[1])?],
    "sample_identity_verified":false,"rf_verified":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_mixed_epochs_and_false_readiness() {
        for log in BOOTS {
            audit(log).unwrap();
            for key in [
                "SLOS C6 0.0.31",
                "done=0,48,48,48",
                "C6A ",
                "FRAGMENT ",
                "rf=0",
            ] {
                let bad = log.replacen(key, "invalid", 1);
                assert_ne!(bad, log);
                assert!(audit(&bad).is_err());
            }
            assert!(audit(&format!("{log}extra")).is_err());
        }
        for log in LIVE {
            super::super::relay::concurrent(log).unwrap();
            for k in [4, 11, 13, 16, 17] {
                let mut rows: Vec<_> = log.lines().map(String::from).collect();
                let row = rows.iter_mut().find(|r| r.starts_with("C6K 79 ")).unwrap();
                let mut x: Vec<_> = row.split_ascii_whitespace().collect();
                assert_ne!(x[k], "0");
                x[k] = "0";
                *row = x.join(" ");
                assert!(super::super::relay::concurrent(&rows.join("\n")).is_err());
            }
        }
    }
}
