const LIVE: &str = include_str!("../../../verification/v28/c6-handoff.txt");
const AGAIN: &str = include_str!("../../../verification/v28/c6-repeat.txt");
use crate::tools::Result;
use serde_json::{Value, json};
use slos_rt::relay::{self, TONES, reference};

const FIR: &str = include_str!("../../../verification/v29/c6-handoff.txt");
const FIR_AGAIN: &str = include_str!("../../../verification/v29/c6-repeat.txt");
fn audit(log: &str) -> Result<Value> {
    check(log, false)
}
fn check(log: &str, filtered: bool) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next()
        != Some(if filtered {
            "SLOS C6 0.0.29 handoff 1000 rf=0"
        } else {
            "SLOS C6 0.0.28 handoff 1000 rf=0"
        })
    {
        return Err("relay header");
    }
    let a = if filtered {
        let audit = relay::filtered(lines.by_ref().take(relay::ROWS + 8))
            .ok_or("invalid FIR relay evidence")?;
        if lines.next() != Some("TAIL verified=112 live=64 synthetic=48 replay=denied rf=0") {
            return Err("missing local receipt audit");
        }
        audit
    } else {
        relay::verify(lines.by_ref().take(relay::ROWS)).ok_or("invalid LP relay evidence")?
    };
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
pub(super) fn fir() -> Result<Value> {
    let response = TONES.map(|bin| {
        let amplitude = |x: [i32; 2]| f64::from(x[0]).hypot(f64::from(x[1])) / 409600.;
        json!({"cycles_per_output":f64::from(bin)/4.,"old":amplitude(reference(bin,96)),
            "filtered":amplitude(slos_rt::prefilter::reference(bin,96))})
    });
    Ok(
        json!({"source":"embedded verification/v29 c6-handoff and c6-repeat",
       "trials":[check(FIR,true)?,check(FIR_AGAIN,true)?],"additional_overlap_trials_per_boot":8,
       "observed_overlap_completions":0,"reported_local_pairs_per_boot":112,
       "private_receipts_embedded":false,"synthetic_response":response,"output_index":96,
       "delay_input_positions":3199.5,"rf_verified":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_filter_is_required() {
        for log in [FIR, FIR_AGAIN] {
            check(log, true).unwrap();
            assert!(audit(log).is_err());
            for (key, replacement) in [
                ("replay=denied", "replay=allowed"),
                ("verified=112", "verified=111"),
                ("C6K 70", "C6K 71"),
                ("15 15 268435455", "15 14 268435455"),
                ("C6V 4", "C6V 3"),
                ("rf=0", "rf=1"),
            ] {
                let bad = log.replace(key, replacement);
                assert_ne!(log, bad);
                assert!(check(&bad, true).is_err());
            }
            assert!(check(&format!("{log}extra"), true).is_err());
        }
    }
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
