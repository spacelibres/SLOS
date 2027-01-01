//! Compare actual CCA timing and FE response projections across complete boots.
use crate::tools::Result;
use serde_json::{Value, json};
use slos_rt::{c6_cold, c6_meter, c6_synth};

const LOGS: [(&str, &str, &str); 3] = [
    (
        "meter6",
        "meter6",
        include_str!("../../../verification/v40/c6-meter6.txt"),
    ),
    (
        "span6",
        "span6",
        include_str!("../../../verification/v40/c6-span6.txt"),
    ),
    (
        "meter6",
        "repeat",
        include_str!("../../../verification/v40/c6-repeat.txt"),
    ),
];

fn trial(mode: &str, name: &str, log: &str) -> Result<(c6_meter::Audit, Value)> {
    replay(mode, name, log, 40)
}

fn replay(mode: &str, name: &str, log: &str, version: u8) -> Result<(c6_meter::Audit, Value)> {
    let mut lines = log.lines();
    if lines.next() != Some(format!("SLOS C6 0.0.{version} {mode} 1000 rf=0").as_str()) {
        return Err("meter header");
    }
    let ends = if version == 41 {
        Some(c6_meter::ends(lines.next().ok_or("missing ends")?).ok_or("end metadata")?)
    } else {
        None
    };
    let rows = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let paths = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let obs = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let syn: [&str; 4] = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let div = c6_synth::verify_reference(syn, lines.next().ok_or("NRX")?).ok_or("meter divider")?;
    if !syn[0].starts_with("SYN 0 99 ") || lines.next() != Some(div.to_string().as_str()) {
        return Err("meter clock");
    }
    let phy = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let cold = c6_cold::verify(mode, paths, obs, phy).ok_or("meter path")?;
    let a = c6_meter::verify(mode, rows, &cold).ok_or("meter sweep")?;
    if lines.next() != Some(cold.front.to_string().as_str()) {
        return Err("meter summary");
    }
    let source = format!("embedded verification/v{version}/c6-{name}.txt");
    let usb = super::mac_summary(lines, &source)?;
    let mut result = json!({
        "source":source, "mode":mode, "duration_us":a.duration_us, "counts":a.counts,
        "policy_masks":a.policy,"rx_info":a.rx_info,"distinct":a.distinct(),
        "steps":cold.trial.steps[0],"listen_us":cold.front.listen_us,
        "returned":cold.front.returned,"data_fcs":cold.front.data,
        "beacon_fcs":cold.front.beacons,"channel6":cold.trial.channel6,
        "restored":div.restored,"usb":usb
    });
    if let Some(e) = ends {
        result["ends"] = json!(e)
    }
    Ok((a, result))
}

pub(super) fn verify() -> Result<Value> {
    let mut trials = Vec::new();
    let mut audits = Vec::new();
    for (mode, name, log) in LOGS {
        let (audit, report) = trial(mode, name, log)?;
        trials.push(report);
        audits.push(audit);
    }
    let (changed, mask) = audits[0].changes(&audits[2]);
    let (reloaded, reload_mask) = audits[0].changes(&audits[1]);
    let completions: usize = audits
        .iter()
        .map(|a| a.duration_us.iter().flatten().filter(|&&t| t > 0).count())
        .sum();
    Ok(json!({
        "trials":trials, "changed_indices":changed, "changed_bits":mask,
        "reload_changed_indices":reloaded,"reload_changed_bits":reload_mask,
        "timer_completions":completions,"gain_table_readback":false,"controlled_ap":false,
        "sync_verified":false,"rf_verified":false,"live_access":false
    }))
}

#[test]
fn rejects_wrong_clock_and_partial_evidence() {
    for (mode, name, log) in LOGS {
        trial(mode, name, log).unwrap();
        for token in [
            "SLOS C6", "METER 1", "CCA 4", "INDEX 16", "PATH 3", "OBS 2", "SYN 0", "FRONT",
            "failed=0",
        ] {
            assert!(trial(mode, name, &log.replacen(token, "invalid", 1)).is_err());
        }
        assert!(trial(mode, name, &format!("{log}extra")).is_err());
    }
}

const FIRST: &str = include_str!("../../../verification/v41/c6-meter6.txt");
const SECOND: &str = include_str!("../../../verification/v41/c6-repeat.txt");
const DIGITAL: &str = include_str!("../../../verification/v41/c6-dsss.txt");

fn digital(log: &str) -> Result<Value> {
    use slos_rt::dsss::fixture::*;
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.41 dsss 1000 rf=0") {
        return Err("DSSS header");
    }
    let us = verify(lines.next().ok_or("missing DSSS")?).ok_or("digital result")?;
    let mut buf = [[0; 2]; SIZE];
    if !(0..CASE_COUNT).all(|i| check(&mut buf, i)) {
        return Err("DSSS replay");
    }
    let usb = super::mac_summary(lines, "embedded verification/v41/c6-dsss.txt")?;
    Ok(json!({"source":"synthetic","cases":CASE_COUNT,"elapsed_us":us,"usb":usb,"over_air":false}))
}

pub(super) fn verify41() -> Result<Value> {
    let (a, x) = replay("meter6", "meter6", FIRST, 41)?;
    let (b, y) = replay("meter6", "repeat", SECOND, 41)?;
    let (c, reload) = replay(
        "meter6",
        "reload",
        include_str!("../../../verification/v41/c6-reload.txt"),
        41,
    )?;
    let (reloaded, reload_mask) = b.changes(&c);
    let hashes = include_str!("../../../verification/v41/images.txt");
    let mut lines = hashes.lines();
    let id = lines
        .next()
        .and_then(|s| s.strip_suffix("  c6-meter6"))
        .ok_or("meter hash")?;
    if id.len() != 64
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || lines.next() != Some(format!("{id}  c6-repeat").as_str())
    {
        return Err("different images");
    }
    let (n, mask) = a.changes(&b);
    let indices: Vec<_> = (0..79).filter(|&i| a.gain[i] != b.gain[i]).collect();
    Ok(
        json!({"trials":[x,y],"operator_reported_power_cycles":2,"image_sha256":id,
 "reload":reload,"reload_changed_indices":reloaded,"reload_changed_bits":reload_mask,
 "digital":digital(DIGITAL)?,"changed_indices":n,"changed_bits":mask,"indices":indices,
 "gain_table_readback":false,"controlled_ap":false,"sync_verified":false,
 "rf_verified":false,"live_access":false}),
    )
}

#[test]
fn rejects_mixed_trials() {
    for token in ["ENDS 0", "7500", "METER 0", "INDEX 21", "failed=0"] {
        assert!(replay("meter6", "meter6", &FIRST.replacen(token, "-", 1), 41).is_err());
    }
    for token in ["synthetic", "4194303", "failed=0"] {
        assert!(digital(&DIGITAL.replacen(token, "-", 1)).is_err());
    }
    assert!(replay("meter6", "meter6", LOGS[0].2, 41).is_err());
    assert!(digital(FIRST).is_err());
}
