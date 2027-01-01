//! Same addresses, different receivers. Callback data can never count as SLOS RX.
use super::{Result, Value, bbseq, hold, json, replay};
use slos_rt::{
    c6_digital::{Row, stable_difference, summarize},
    c6_queue::reference66,
    c6_rx_iq::Correction,
};

const PURE: &str = include_str!("../../../../verification/v66/c6-bbread6.txt");
const REF: &str = include_str!("../../../../verification/v66/reference.txt");

fn compare(pure: &str, reference: &str) -> Result<Value> {
    let (_, trial) = replay("bbread6", "bbread6", pure, 66)?;
    let rows: [Row; 20] =
        serde_json::from_value(trial["live_inputs"].clone()).map_err(|_| "digital rows")?;
    let active = &rows[5..15];
    let (rx, counts, _, capture) = reference66(reference).ok_or("REF66 samples")?;
    let calls = capture.calls();
    if calls.is_empty()
        || counts[3][0] <= counts[1][1]
        || rx.checks[2..4].iter().any(|r| r[1..3] != [124927, 0])
    {
        return Err("no positive clock-matched reference");
    }
    let mut positive = capture.inputs[1..].to_vec();
    positive.extend_from_slice(calls);
    let diff = stable_difference(active, &positive).ok_or("live differences")?;
    let (a, var_a) = summarize(active).ok_or("active samples")?;
    let (b, var_b) = summarize(&positive).ok_or("reference samples")?;
    let mut masks = [0; 9];
    let mut targets = [0; 9];
    masks[0] = slos_rt::c6_bbseq::OBSERVED;
    targets[0] = masks[0];
    for (i, (mask, target)) in bbseq::FIELDS.into_iter().enumerate() {
        masks[i + 1] = mask;
        targets[i + 1] = target;
    }
    let residual: Row = core::array::from_fn(|i| diff[i] & !masks[i]);
    let disagrees: Row = core::array::from_fn(|i| ((b[i] ^ targets[i]) | var_b[i]) & masks[i]);
    let codes = |row: Row, variable: Row| {
        if variable[3] & slos_rt::c6_rx_iq::FIELDS == 0 {
            Correction::decode(row[3]).map(Correction::codes)
        } else {
            None
        }
    };
    let intervals: Vec<_> = counts
        .windows(2)
        .map(|pair| [pair[1][0] - pair[0][1], pair[1][1] - pair[0][0]])
        .collect();
    let matched = trial["matched_beacons"]
        .as_u64()
        .ok_or("pure match count")?;
    Ok(json!({
        "pure":trial,"target_beacon_verified":matched>0,"live_access":false,
        "addresses":["600A981C","600A0414","600A044C","600A0450","600A0468","600A046C","600A08F8","600A7400","600A7428"],
        "stable_difference":diff,"outside_v65_masks":residual,"reference_init_disagreement":disagrees,
        "pure_variable":var_a,"reference_variable":var_b,
        "rx_iq_codes":{"pure":codes(a,var_a),"reference":codes(b,var_b),"copied_to_board":false},
        "separate_reference":{"vendor_library":true,"raw_fcs":false,"callbacks":rx.target[0],
            "callback_bounds":counts.map(|r|[r[0],r[1]]),"interval_bounds":intervals,
            "before_listener":capture.inputs[0],"listening":&capture.inputs[1..],"callback_rows":calls,
            "saved":calls.len(),"callback_vs_listening":stable_difference(calls,&capture.inputs[1..])},
        "rf_lock":"unknown"
    }))
}
pub(in crate::c6) fn verify() -> Result<Value> {
    let mut report = compare(PURE, REF)?;
    let mut normal = include_str!("../../../../verification/v66/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../../verification/v66/s3-normal.txt").lines();
    let witness = include_str!("../../../../verification/v66/host-ap.txt")
        .lines()
        .map(hold::witness)
        .collect::<Result<Vec<_>>>()?;
    if witness.len() != 2
        || include_str!("../../../../verification/v66/s3-ap.txt")
            .lines()
            .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.66 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.66 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("live input receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    report["c6_normal"] = json!(restored);
    report["host"] = json!(witness);
    Ok(report)
}

#[test]
fn a_single_disagreeing_callback_cannot_be_used_as_a_fixed_code() {
    let bad = REF.replacen(
        "CALL 0 268437506 819207 236077640 4261404674",
        "CALL 0 268437506 819207 236077640 0",
        1,
    );
    let result = compare(PURE, &bad).unwrap();
    assert!(result["rx_iq_codes"]["reference"].is_null());
    assert_eq!(result["stable_difference"][3], 0);
    assert_eq!(result["reference_init_disagreement"][3], 0xe000_e000u32);
    assert_eq!(result["target_beacon_verified"], false);
}

#[test]
fn reject_inconsistent_receipts() {
    for (old, new) in [
        ("INPUT 5 2 ", "INPUT 5 0 "),
        ("INPUT 14 ", "INPUT 15 "),
        ("MATCH 0 0", "MATCH 0 1"),
    ] {
        let altered = PURE.replacen(old, new, 1);
        assert_ne!(altered, PURE);
        assert!(compare(&altered, REF).is_err());
    }
    assert!(compare(PURE, &REF.replacen("CALL 14 ", "CALL 15 ", 1)).is_err());
}
