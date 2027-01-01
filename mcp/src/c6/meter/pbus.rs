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
    check(
        "pbus6",
        69,
        LOG,
        include_str!("../../../../verification/v69/host-pbus6.txt"),
        include_str!("../../../../verification/v69/c6-normal.txt"),
    )
}
const RF: &str = include_str!("../../../../verification/v70/c6-rfsel6.txt");
pub(in crate::c6) fn verify70() -> Result<Value> {
    let mut result = check(
        "rfsel6",
        70,
        RF,
        include_str!("../../../../verification/v70/host-rfsel6.txt"),
        include_str!("../../../../verification/v70/c6-normal.txt"),
    )?;
    let mut previous = Vec::new();
    macro_rules! earlier{
        ($prefix:literal)=>{{
        let checked=check("rfsel6",70,
            include_str!(concat!("../../../../verification/v70/",$prefix,"-c6-rfsel6.txt")),
            include_str!(concat!("../../../../verification/v70/",$prefix,"-host-rfsel6.txt")),
            include_str!(concat!("../../../../verification/v70/",$prefix,"-c6-normal.txt")))?;
        let rows=&checked["pure_rust"]["routes"];
        previous.push(json!({"build":$prefix,"target_beacon_verified":checked["target_beacon_verified"],
            "host":checked["host"],"returned":checked["pure_rust"]["returned"],
            "same_routes_as_final":rows==&result["pure_rust"]["routes"]}));
        }}
    }
    earlier!("initial");
    earlier!("repeat");
    result["earlier_builds"] = json!(previous);
    Ok(result)
}
fn check(mode: &str, version: u8, log: &str, host: &str, normal: &str) -> Result<Value> {
    let (_, trial) = replay(mode, mode, log, version)?;
    let host = host
        .lines()
        .map(|v| match v {
            "WITNESS MISS" if version == 70 => Ok(json!({"observed":false})),
            _ => hold::witness(v),
        })
        .collect::<Result<Vec<_>>>()?;
    let mut normal = normal.lines();
    if host.len() != 2
        || normal.next() != Some(format!("SLOS C6 0.0.{version} normal 1000 rf=0").as_str())
    {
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
#[test]
fn reject_inconsistent_rf_edges() {
    for (a, b) in [
        ("ROUTE 10 32768", "ROUTE 10 0"),
        ("PBUS 10 32768", "PBUS 10 0"),
        ("PBUS 11 32768 201328 0", "PBUS 11 32768 201328 512"),
        ("PBUS 15 0", "PBUS 15 32768"),
        ("ROUTE 5 0", "ROUTE 5 32768"),
        ("PBUS 10 32768 201328", "PBUS 10 32768 201470"),
    ] {
        assert!(replay("rfsel6", "rfsel6", &RF.replacen(a, b, 1), 70).is_err());
    }
    verify70().unwrap();
}
