const LIVE: &str = include_str!("../../../verification/v28/c6-handoff.txt");
const AGAIN: &str = include_str!("../../../verification/v28/c6-repeat.txt");
use crate::tools::Result;
use serde_json::{Value, json};
use slos_rt::relay::{self, TONES, reference};

fn audit(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.28 handoff 1000 rf=0") {
        return Err("relay header");
    }
    let a = relay::verify(lines.by_ref().take(relay::ROWS)).ok_or("invalid LP relay evidence")?;
    let [n, w, t, peak, margin] = a.capture;
    let totals = format!(
        "RELAY segments={n} words={w} elapsed_us={t} peak_us={peak} margin_words={margin} generated={} received={} dropped={} offer_us={} synthetic={} rf=0",
        a.generated, a.received, a.dropped, a.peak_us, a.synthetic
    );
    if lines.next() != Some(totals.as_str()) {
        return Err("relay totals");
    }
    let (expiry, gap, adc) = super::timing(lines)?;
    Ok(
        json!({"segments":n,"words":w,"elapsed_us":t,"peak_us":peak,"margin_words":margin,
        "generated":a.generated,"received":a.received,"dropped":a.dropped,"offer_us":a.peak_us,
        "gaps_first_resume":a.gaps,"synthetic":a.synthetic,"estimator_timeouts":40,
        "fragment_us":expiry,"max_host_gap_us":gap,"after_relay":adc,"rf_verified":false}),
    )
}
pub(super) fn verify() -> Result<Value> {
    let tones = TONES.map(|bin| {
        let [x, y] = reference(bin, 0).map(f64::from);
        json!({"cycles_per_output":f64::from(bin)/4.,"first_block_amplitude":x.hypot(y)/409600.})
    });
    Ok(
        json!({"source":"embedded verification/v28 c6-handoff and c6-repeat",
       "trials":[audit(LIVE)?,audit(AGAIN)?],"capacity_batches":4,"synthetic_response":tones,
       "rf_verified":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_malformed_and_inconsistent() {
        for log in [LIVE, AGAIN] {
            audit(log).unwrap();
            for bad in [
                log.replace("rf=0", "rf=1"),
                log.replace("RELAY segments=4352", "RELAY segments=4351"),
                log.replace("block_delta=2048", "block_delta=2049"),
                format!("{log}extra"),
            ] {
                assert_ne!(bad, log);
                assert!(audit(&bad).is_err());
            }
            for line in [3, 15, 19, 26] {
                for i in 1..=17 {
                    let mut lines: Vec<_> = log.lines().map(str::to_string).collect();
                    let mut fields: Vec<_> = lines[line].split_ascii_whitespace().collect();
                    fields[i] = "4294967295";
                    lines[line] = fields.join(" ");
                    assert!(audit(&lines.join("\n")).is_err(), "{line} {i}");
                }
            }
            // Both reported digests agree, yet the independent tone oracle rejects them.
            for line in [9, 25, 26, 27, 28, 29, 30] {
                let mut lines: Vec<_> = log.lines().map(str::to_string).collect();
                let mut fields: Vec<_> = lines[line].split_ascii_whitespace().collect();
                fields[11] = "1";
                fields[12] = "1";
                lines[line] = fields.join(" ");
                assert!(audit(&lines.join("\n")).is_err());
            }
        }
    }
}
