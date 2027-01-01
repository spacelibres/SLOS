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
            "WITNESS MISS" if matches!(version, 70 | 72..=77) => Ok(json!({"observed":false})),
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

#[test]
fn refuse_reordered_windows_and_mismatched_control_reads() {
    for (mode, log, old, new) in [
        (
            "aux6",
            AUX,
            "PBUS 10 32768 201328 512",
            "PBUS 10 32768 201328 0",
        ),
        ("aux6", AUX, "ROUTE 5 32768", "ROUTE 5 32959"),
        ("cfg6", CFG, "PBUS 10 32959", "PBUS 10 32768"),
        ("cfg6", CFG, "ROUTE 11 32959", "ROUTE 11 32768"),
        ("cfg6", CFG, "PBUS 15 0 0 0", "PBUS 15 0 0 512"),
    ] {
        assert!(replay(mode, mode, &log.replacen(old, new, 1), 71).is_err());
    }
    verify71().unwrap();
}
const EDGE: &str = include_str!("../../../../verification/v77/c6-edge6.txt");
const FLIP: &str = include_str!("../../../../verification/v77/c6-flip6.txt");
pub(in crate::c6) fn verify77() -> Result<Value> {
    let late = check(
        "edge6",
        77,
        EDGE,
        include_str!("../../../../verification/v77/host-edge6.txt"),
        include_str!("../../../../verification/v77/edge6-normal.txt"),
    )?;
    let early = check(
        "flip6",
        77,
        FLIP,
        include_str!("../../../../verification/v77/host-flip6.txt"),
        include_str!("../../../../verification/v77/flip6-normal.txt"),
    )?;
    let mut by_pulse = [Vec::new(), Vec::new()];
    for t in [&late, &early] {
        let r = &t["pure_rust"];
        for i in 1..=2 {
            let f = &r["flow"][i];
            let e = &r["adc_edges"][i - 1];
            let pulse = e["pulse"].as_bool().ok_or("missing ADC switch")?;
            by_pulse[usize::from(pulse)].push(
                json!({"mode":r["mode"],"window":i,"changes":f["changes"],
                "constant_signed10":f["constant_signed10"],"mismatches_64":f["upper_mismatches"][3],
                "writes":e["writes"],"drift":e["drift"]}),
            );
        }
    }
    let matched = late["target_beacon_verified"] == true || early["target_beacon_verified"] == true;
    Ok(
        json!({"late":late,"early":early,"baseline":by_pulse[0],"pulsed":by_pulse[1],
        "target_beacon_verified":matched,"rf_iq_verified":false,"sample_rate_hz":Value::Null}),
    )
}
#[test]
fn reject_wrong_edge_order() {
    for (mode, log) in [("edge6", EDGE), ("flip6", FLIP)] {
        assert!(replay(mode, mode, &log.replacen("EDGE 1 ", "EDGE 2 ", 1), 77).is_err());
        let other = if mode == "edge6" { "flip6" } else { "edge6" };
        assert!(replay(other, other, &log.replace(mode, other), 77).is_err());
    }
    verify77().unwrap();
}
const MANUAL: &str = include_str!("../../../../verification/v76/c6-pace6.txt");
const AUTOMATIC: &str = include_str!("../../../../verification/v76/c6-speed6.txt");
pub(in crate::c6) fn verify76() -> Result<Value> {
    let auto = check(
        "speed6",
        76,
        AUTOMATIC,
        include_str!("../../../../verification/v76/host-speed6.txt"),
        include_str!("../../../../verification/v76/speed6-normal.txt"),
    )?;
    let manual = check(
        "pace6",
        76,
        MANUAL,
        include_str!("../../../../verification/v76/host-pace6.txt"),
        include_str!("../../../../verification/v76/pace6-normal.txt"),
    )?;
    let mut states = Vec::new();
    for (kind, trial) in [("automatic", &auto), ("manual", &manual)] {
        let r = &trial["pure_rust"];
        for i in 1..=2 {
            let adc = &r["adc_windows"][i - 1]["armed"];
            let flow = &r["flow"][i];
            states.push(json!({"reception":kind,"divider":adc["adc_div_code"],
                "select":adc["digital_selection"],"constant_signed10":flow["constant_signed10"],
                "changed_mask":flow["upper_changed_mask"],"upper_changes":flow["upper_changes"],
                "mismatches_64":flow["upper_mismatches"][3]}));
        }
    }
    let fixed = states[0]["constant_signed10"].is_array()
        && states
            .iter()
            .all(|v| v["constant_signed10"] == states[0]["constant_signed10"]);
    let matched =
        auto["target_beacon_verified"] == true || manual["target_beacon_verified"] == true;
    Ok(
        json!({"automatic":auto,"manual":manual,"active_windows":states,"same_constant":fixed,
        "target_beacon_verified":matched,"upper_lags_words":slos_rt::c6_stream::LAGS,
        "sample_rate_hz":Value::Null,"rf_iq_verified":false}),
    )
}

#[test]
fn require_both_rate_and_selector_evidence() {
    for (before, after) in [
        ("BBADC 2 ", "BBADC 1 "),
        ("60211819 60211819", "60211811 60211811"),
        ("ANALOG 10 16384 8206 201328", "ANALOG 10 16384 8206 0"),
        (
            "INPUT 10 2 819203 72499784 0 256 370148880",
            "INPUT 10 2 819203 72499784 0 256 907019792",
        ),
        ("FLOW 2 4 ", "FLOW 2 2 "),
        ("FLOW 1 2 ", "FLOW 1 4 "),
    ] {
        assert!(MANUAL.contains(before));
        assert!(replay("pace6", "pace6", &MANUAL.replacen(before, after, 1), 76).is_err());
    }
    assert!(
        replay(
            "speed6",
            "speed6",
            &AUTOMATIC.replace("FLOW 1 2 ", "FLOW 1 4 "),
            76
        )
        .is_err()
    );
    verify76().unwrap();
}
const FLOW: &str = include_str!("../../../../verification/v75/c6-stream6.txt");
pub(in crate::c6) fn verify75() -> Result<Value> {
    let mut out = check(
        "stream6",
        75,
        FLOW,
        include_str!("../../../../verification/v75/host-stream6.txt"),
        include_str!("../../../../verification/v75/stream6-normal.txt"),
    )?;
    let routes = &out["pure_rust"]["routes"];
    let same = (5..10).all(|i| routes[i]["pbus"] == routes[i + 5]["pbus"]);
    out["same_active_routes"] = json!(same);
    out["upper_lags_words"] = json!(slos_rt::c6_stream::LAGS);
    out["sample_rate_hz"] = Value::Null;
    out["rf_iq_verified"] = json!(false);
    Ok(out)
}
#[test]
fn reject_corrupt_stream() {
    for (a, b) in [
        ("FLOW 0 4 ", "FLOW 0 2 "),
        (" 3 1 0 0 16384 ", " 3 1 1 0 16384 "),
        (" 985025 1880033217 ", " 985024 1880033217 "),
        (" 2044 0 0 0", " 2044 0 0 16384"),
    ] {
        assert!(FLOW.contains(a));
        assert!(replay("stream6", "stream6", &FLOW.replacen(a, b, 1), 75).is_err());
    }
    verify75().unwrap();
}
const NOISE: &str = include_str!("../../../../verification/v74/c6-noise6.txt");
pub(in crate::c6) fn verify74() -> Result<Value> {
    let mut out = check(
        "noise6",
        74,
        NOISE,
        include_str!("../../../../verification/v74/host-noise6.txt"),
        include_str!("../../../../verification/v74/noise6-normal.txt"),
    )?;
    let trial = &out["pure_rust"];
    let rows = &trial["noise"];
    let changed = rows[1]["controls"][2] != rows[2]["controls"][2];
    let r = &trial["routes"];
    let same = (5..10).all(|i| r[i]["pbus"] == r[i + 5]["pbus"]);
    out["same_active_routes"] = json!(same);
    out["different_active_controls"] = json!(changed);
    out["calibrated_dbm"] = Value::Null;
    Ok(out)
}

#[test]
fn refuse_altered_noise_trace() {
    for (before, after) in [
        ("NOISE 1 ", "NOISE 2 "),
        ("NOISE 2 1356943372", "NOISE 2 1356943373"),
        ("7500 2560 2560", "7500 2559 2560"),
        ("AGCW 2 7500", "AGCW 2 7499"),
    ] {
        assert!(NOISE.contains(before));
        assert!(replay("noise6", "noise6", &NOISE.replacen(before, after, 1), 74).is_err());
    }
    verify74().unwrap();
}

const SDM: &str = include_str!("../../../../verification/v73/c6-sdm6.txt");
pub(in crate::c6) fn verify73() -> Result<Value> {
    let mut out = check(
        "sdm6",
        73,
        SDM,
        include_str!("../../../../verification/v73/host-sdm6.txt"),
        include_str!("../../../../verification/v73/sdm6-normal.txt"),
    )?;
    let r = &out["pure_rust"]["routes"];
    let same = (5..10).all(|i| r[i]["pbus"] == r[i + 5]["pbus"]);
    let traces = &out["pure_rust"]["sdm"];
    let early = traces[1][1][1] == traces[1][0][1] && traces[1][1][3] != traces[1][0][3];
    let endpoints = [0, 3, 4, 7]
        .into_iter()
        .all(|i| traces[0][i] == traces[1][i]);
    out["same_active_routes"] = json!(same);
    out["same_endpoints"] = json!(endpoints);
    out["status_changed_before_fraction"] = json!(early);
    Ok(out)
}

#[test]
fn reject_broken_sdm_evidence() {
    for (before, after) in [
        ("SDM 1 ", "SDM 2 "),
        ("1406993156", "1541210880"),
        ("1402798852", "1537016580"),
        (
            "AGCW 1 7500 127 127 127 127 0 0 0",
            "AGCW 1 7500 127 127 127 127 0 0 7500",
        ),
        ("PHY 1 177 177", "PHY 1 241 241"),
    ] {
        assert!(SDM.contains(before));
        assert!(replay("sdm6", "sdm6", &SDM.replacen(before, after, 1), 73).is_err());
    }
    verify73().unwrap();
}

const TRACK: &str = include_str!("../../../../verification/v72/c6-track6.txt");
pub(in crate::c6) fn verify72() -> Result<Value> {
    let mut out = check(
        "track6",
        72,
        TRACK,
        include_str!("../../../../verification/v72/host-track6.txt"),
        include_str!("../../../../verification/v72/track6-normal.txt"),
    )?;
    let r = &out["pure_rust"]["routes"];
    let same = (5..10).all(|i| r[i]["pbus"] == r[i + 5]["pbus"]);
    out["same_active_routes"] = json!(same);
    Ok(out)
}

#[test]
fn reject_damaged_agc_watch() {
    for (a, b) in [
        ("AGCW 1 7500", "AGCW 1 7499"),
        ("AGCW 2 7500 127", "AGCW 2 7500 126"),
        ("0 0 7500\nAGCW 2", "0 0 0\nAGCW 2"),
        ("PBUS 5 32959", "PBUS 5 32768"),
        ("PHY 1 177 177", "PHY 1 241 241"),
    ] {
        let log = TRACK.replace("\r\n", "\n");
        assert!(log.contains(a));
        assert!(replay("track6", "track6", &log.replacen(a, b, 1), 72).is_err());
    }
}

const AUX: &str = include_str!("../../../../verification/v71/c6-aux6.txt");
const CFG: &str = include_str!("../../../../verification/v71/c6-cfg6.txt");
pub(in crate::c6) fn verify71() -> Result<Value> {
    let aux = check(
        "aux6",
        71,
        AUX,
        include_str!("../../../../verification/v71/host-aux6.txt"),
        include_str!("../../../../verification/v71/aux6-normal.txt"),
    )?;
    let cfg = check(
        "cfg6",
        71,
        CFG,
        include_str!("../../../../verification/v71/host-cfg6.txt"),
        include_str!("../../../../verification/v71/cfg6-normal.txt"),
    )?;
    let rows = |v: &Value| {
        v["pure_rust"]["routes"]
            .as_array()
            .cloned()
            .filter(|r| r.len() == 20)
            .ok_or("RX switch rows")
    };
    let repeated = rows(&aux)?[10..15] == rows(&cfg)?[5..10];
    Ok(
        json!({"aux6":aux,"cfg6":cfg,"same_intermediate_routes":repeated,
 "target_beacon_verified":aux["target_beacon_verified"]==true || cfg["target_beacon_verified"]==true,
 "parameter_source":"static image byte","calibrated":false,"tx_tested":false,"live_access":false}),
    )
}
