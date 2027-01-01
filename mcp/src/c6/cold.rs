//! Replay of recorded zero-initial-clock runs. Power removal is operator evidence.
use crate::tools::Result;
use serde_json::{Value, json};
use slos_rt::{c6_cold, c6_synth};
const LOGS: [(&str, &str); 3] = [
    (
        "cold6",
        include_str!("../../../verification/v39/c6-cold6.txt"),
    ),
    (
        "clock6",
        include_str!("../../../verification/v39/c6-clock6.txt"),
    ),
    (
        "agc6",
        include_str!("../../../verification/v39/c6-agc6.txt"),
    ),
];
const DIRECT: &str = include_str!("../../../verification/v39/c6-direct.txt");
fn trial(mode: &str, name: &str, log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some(format!("SLOS C6 0.0.39 {mode} 1000 rf=0").as_str()) {
        return Err("cold header");
    }
    let paths = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let obs = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let syn: [&str; 4] = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let div = c6_synth::verify_reference(syn, lines.next().ok_or("NRX")?).ok_or("cold divider")?;
    if !syn[0].starts_with("SYN 0 99 ") || lines.next() != Some(div.to_string().as_str()) {
        return Err("cold clock");
    }
    let phy = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let a = c6_cold::verify(mode, paths, obs, phy).ok_or("cold path")?;
    if lines.next() != Some(a.front.to_string().as_str()) {
        return Err("cold summary");
    }
    let source = format!("embedded verification/v39/c6-{name}.txt");
    let usb = super::mac_summary(lines, &source)?;
    let windows=[0,1].map(|i|{
        let p=a.path[i+1];
        let s=a.trial.samples[i][0];
        json!({"profile":p[0],"checks":p[4],"forced":s.forced,"control":s.control,"limits":s.limits,
            "agc":s.agc,"nrx":s.nrx,"queue":s.queue,"steps":a.trial.steps[i],
            "cca_codes":[p[5] as i32-128,p[6] as i32-128],"selector_changes":p[7],"end_or":p[8],"stats_or":p[9],
            "next_changed_polls":p[10],"last_nonzero_polls":p[11]})
    });
    Ok(
        json!({"source":source,"mode":mode,"initial_clocks":[a.path[0][1],a.path[0][2]],"restored":div.restored,
    "windows":windows,"listen_us":a.front.listen_us,"returned":a.front.returned,"data_fcs":a.front.data,
    "beacon_fcs":a.front.beacons,"channel6":a.trial.channel6,"usb":usb}),
    )
}
pub(super) fn verify() -> Result<Value> {
    let trials = LOGS
        .iter()
        .map(|(mode, log)| trial(mode, mode, log))
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"trials":trials,"direct":trial("agc6","direct",DIRECT)?,"power_cycle":"operator_reported_twice","live_access":false,"lock":"unknown",
    "synchronization":"unverified","agc_tracking_verified":false,"vendor_loaded":false,"rf_verified":false}),
    )
}
#[test]
fn bound_to_boot() {
    for (mode, log) in LOGS {
        trial(mode, mode, log).unwrap();
        for key in [
            "SLOS C6", "PATH 2", "OBS 1", "STEP 2", "SYN 0", "NRX", "FRONT", "link=usb", "failed=0",
        ] {
            assert!(trial(mode, mode, &log.replacen(key, "invalid", 1)).is_err());
        }
    }
}
