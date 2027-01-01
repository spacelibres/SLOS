use super::{Result, Value, hold, json, replay};
use slos_rt::{
    c6_gain_plan::Bank,
    c6_pbus::{RX_AUX, Sample, Selectors, ranges},
};

const LOG: &str = include_str!("../../../../verification/v69/c6-pbus6.txt");

pub(super) fn describe(s: Sample) -> Value {
    let fields = |v: Selectors| [v.rf, v.bb, v.aux];
    json!({"before":fields(s.before),"after":fields(s.after),"stable":s.stable().is_some(),
 "aux_matches_rx":s.stable().map(|v|v.aux==RX_AUX),"range_words":s.bounds,"lengths":slos_rt::c6_pbus::layout(s.bounds),
 "range_match_mask":s.bound_matches(),"primary_candidate":s.candidate(Bank::Primary),
 "secondary_candidate":s.candidate(Bank::Secondary)})
}

pub(in crate::c6) fn verify() -> Result<Value> {
    let (_, trial) = replay("pbus6", "pbus6", LOG, 69)?;
    let host = include_str!("../../../../verification/v69/host-pbus6.txt")
        .lines()
        .map(hold::witness)
        .collect::<Result<Vec<_>>>()?;
    let mut normal = include_str!("../../../../verification/v69/c6-normal.txt").lines();
    if host.len() != 2 || normal.next() != Some("SLOS C6 0.0.69 normal 1000 rf=0") {
        return Err("PBUS receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    let matched = trial["matched_beacons"]
        .as_u64()
        .ok_or("PBUS beacon count")?;
    Ok(
        json!({"pure_rust":trial,"host":host,"c6_normal":restored,"expected_ranges":ranges(),
 "expected_aux":RX_AUX,"target_beacon_verified":matched>0,"sequencer_contents_verified":false,
 "live_access":false,"tx_tested":false,"c6_vendor_library":false,"rf_lock":"unknown"}),
    )
}
#[test]
fn reject_damaged_pbus_telemetry() {
    for (a, b) in [
        ("PBUS 0 ", "PBUS 1 "),
        ("PBUS 5 0 201328", "PBUS 5 0 201470"),
        ("PBUS 19 0", "PBUS 19 262144"),
    ] {
        assert!(replay("pbus6", "pbus6", &LOG.replacen(a, b, 1), 69).is_err());
    }
    verify().unwrap();
}
