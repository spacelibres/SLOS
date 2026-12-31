const LIVE: &str = include_str!("../../../verification/v28/c6-handoff.txt");
const AGAIN: &str = include_str!("../../../verification/v28/c6-repeat.txt");
use crate::tools::Result;
use serde_json::{Value, json};
use slos_rt::relay::{self, TONES, reference};

const FIR: &str = include_str!("../../../verification/v29/c6-handoff.txt");
const FIR_AGAIN: &str = include_str!("../../../verification/v29/c6-repeat.txt");
fn audit(log: &str) -> Result<Value> {
    check(log, 28)
}
fn check(log: &str, version: u8) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next()
        != Some(if version == 31 {
            "SLOS C6 0.0.31 handoff 1000 rf=0"
        } else if version == 30 {
            "SLOS C6 0.0.30 handoff 1000 rf=0"
        } else if version == 29 {
            "SLOS C6 0.0.29 handoff 1000 rf=0"
        } else {
            "SLOS C6 0.0.28 handoff 1000 rf=0"
        })
    {
        return Err("relay header");
    }
    let mut windows = Value::Null;
    let a = if version >= 30 {
        let rows: Vec<_> = lines.by_ref().take(relay::ROWS + 18).collect();
        let report = if version == 31 {
            relay::online(rows.iter().copied())
        } else {
            relay::multi(rows.iter().copied())
        }
        .ok_or("invalid four-batch evidence")?;
        // These counts are bounded. Only recovery counts can be inferred exactly
        // from the public checkpoints. No live payload is included in MCP.
        let recovered: u32 = rows[46..48]
            .iter()
            .map(|line| {
                line.split_ascii_whitespace()
                    .skip(3)
                    .step_by(4)
                    .take(4)
                    .filter_map(|v| v.parse::<u32>().ok())
                    .sum::<u32>()
            })
            .sum();
        let line = lines.next().ok_or("missing window receipt")?;
        let live = line
            .strip_prefix("WINDOW batches=64 live=")
            .and_then(|r| r.split_once(' '))
            .and_then(|(x, _)| x.parse::<u32>().ok())
            .ok_or("missing live count")?;
        if !(416..=424).contains(&live)
            || line
                != format!(
                    "WINDOW batches=64 live={live} synthetic=312 recovery={recovered} replay=denied rf=0"
                )
        {
            return Err("inconsistent batch receipt");
        }
        windows = json!({"reported_batches":64,"reported_live":live,"reported_synthetic":312,
          "recovery_pairs":recovered,"replay_denied":true,"private_receipts_embedded":false,
          "latch_trials":8,"forced_rx_latches":6,"observed_latch_completions":if version==31 {8}else{0}});
        report
    } else if version == 29 {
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
    let mut trial = json!({"segments":n,"words":w,"elapsed_us":t,"peak_us":peak,"margin_words":margin,
        "generated":a.generated,"received":a.received,"dropped":a.dropped,"offer_us":a.peak_us,
        "gaps_first_resume":a.gaps,"synthetic":a.synthetic,"estimator_timeouts":40,
        "fragment_us":expiry,"max_host_gap_us":gap,"after_relay":adc,"rf_verified":false});
    if version >= 30 {
        trial["windows"] = windows;
    }
    Ok(trial)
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
            "filtered":amplitude(slos_rt::prefilter::reference_v29(bin,96))})
    });
    Ok(
        json!({"source":"embedded verification/v29 c6-handoff and c6-repeat",
       "trials":[check(FIR,29)?,check(FIR_AGAIN,29)?],"additional_overlap_trials_per_boot":8,
       "observed_overlap_completions":0,"reported_local_pairs_per_boot":112,
       "private_receipts_embedded":false,"synthetic_response":response,"output_index":96,
       "delay_input_positions":3199.5,"rf_verified":false}),
    )
}
const NEW: &str = include_str!("../../../verification/v30/c6-handoff.txt");
const REPEAT: &str = include_str!("../../../verification/v30/c6-repeat.txt");
pub(super) fn windows() -> Result<Value> {
    let response = TONES.map(|bin| {
        let amplitude = |x: [i32; 2]| f64::from(x[0]).hypot(f64::from(x[1])) / 409600.;
        json!({"cycles_per_output":f64::from(bin)/4.,"v29":amplitude(slos_rt::prefilter::reference_v29(bin,96)),
              "v30":amplitude(slos_rt::prefilter::reference(bin,96))})
    });
    Ok(
        json!({"source":"embedded verification/v30 c6-handoff and c6-repeat",
        "trials":[check(NEW,30)?,check(REPEAT,30)?],"group":slos_rt::prefilter::GROUP,
        "length":slos_rt::prefilter::WINDOW,"delay_input_positions":3135.5,"output_index":96,
        "synthetic_response":response,"rf_verified":false}),
    )
}
pub(super) fn concurrent(log: &str) -> Result<Value> {
    check(log, 31)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_evidence_is_versioned() {
        for log in [NEW, REPEAT] {
            check(log, 30).unwrap();
            assert!(check(log, 29).is_err());
            for (from, to) in [
                ("C6P 14", "C6P 15"),
                ("C6T 70", "C6T 71"),
                ("synthetic=312", "synthetic=313"),
                ("batches=64", "batches=63"),
                ("replay=denied", "replay=allowed"),
                ("recovery=", "recovery=1"),
            ] {
                let bad = log.replace(from, to);
                assert_ne!(bad, log);
                assert!(check(&bad, 30).is_err());
            }
            for n in [39, 40, 47, 48] {
                for i in 1..=17 {
                    let mut lines: Vec<_> = log.lines().map(str::to_string).collect();
                    let mut fields: Vec<_> = lines[n].split_ascii_whitespace().collect();
                    // The first and final checkpoint states are unanchored in a public report.
                    if n >= 47 && matches!(i, 4 | 17) {
                        continue;
                    }
                    fields[i] = "4294967295";
                    lines[n] = fields.join(" ");
                    assert!(check(&lines.join("\n"), 30).is_err(), "{n} {i}");
                }
            }
        }
    }
    #[test]
    fn new_filter_is_required() {
        for log in [FIR, FIR_AGAIN] {
            check(log, 29).unwrap();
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
                assert!(check(&bad, 29).is_err());
            }
            assert!(check(&format!("{log}extra"), 29).is_err());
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
