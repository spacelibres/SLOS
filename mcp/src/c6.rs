//! Verify counters independently of the serial transport. No device access.
use crate::tools::Result;
use serde_json::{Value, json};
const ADC: &str = include_str!("../../verification/v20/c6-soak.txt");
const LAB: &str = include_str!("../../verification/v20/c6-lab.txt");
const STALL: &str = include_str!("../../verification/v20/c6-stall.txt");

fn telemetry(row: &str) -> Result<Value> {
    let mut tokens = row
        .strip_prefix("PASS C6 ")
        .ok_or("missing C6 pass")?
        .split_whitespace();
    let mut field = |name: &str| -> Result<u64> {
        let (k, v) = tokens
            .next()
            .and_then(|s| s.split_once('='))
            .ok_or("missing counter")?;
        if k != name {
            return Err("unexpected counter");
        }
        v.parse::<u32>()
            .map(u64::from)
            .map_err(|_| "invalid counter")
    };
    let n = field("adc_frames")?;
    let samples = field("samples")?;
    let replay = field("lp_recomputed")?;
    let first = field("first")?;
    let span = field("span_us")?;
    let host = field("host_us")?;
    let audited = field("audited")?;
    let peak = field("peak_us")?;
    let jitter = field("jitter_us")?;
    let pause = field("pause_progress")?;
    if n != 2048
        || n * 32 != samples
        || replay + 32 != samples
        || first % 32 != 1
        || first + samples - 1 > audited
        || span.abs_diff((n - 1) * 32000) > 500
        || span.abs_diff(host) > 100_000
        || !(1..1000).contains(&peak)
        || jitter >= 500
        || !(140..=350).contains(&pause)
        || field("denied")? != 3
        || field("gaps")? != 0
        || field("rf")? != 0
        || tokens.next().is_some()
    {
        return Err("inconsistent HP/LP telemetry");
    }
    Ok(
        json!({"samples":samples,"lp_recomputed":replay,"span_us":span,"host_us":host,"peak_us":peak,"jitter_us":jitter,"gaps":0}),
    )
}

fn check(adc: &str, lab: &str, stall: &str) -> Result<Value> {
    let body = |log: &str, mode: &str| -> Result<Vec<String>> {
        let mut lines = log.lines();
        if lines.next() != Some(format!("SLOS C6 0.0.20 {mode} 1000 rf=0").as_str()) {
            return Err("image mismatch");
        }
        Ok(lines.map(str::to_owned).collect())
    };
    let normal = body(adc, "normal")?;
    let stalled = body(stall, "stall")?;
    let rows = body(lab, "dump")?;
    if normal.len() != 1 || stalled.len() != 1 || rows.len() != 7 {
        return Err("unexpected record count");
    }
    let ms = stalled[0]
        .strip_prefix("PASS ROM watchdog reset after ")
        .and_then(|s| s.strip_suffix(" ms"))
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|v| (800..=1300).contains(v))
        .ok_or("watchdog reset")?;
    let mut total = 0;
    let mut times = Vec::new();
    // This release observed zero on both signed components. Reject any
    // disagreement with that observation instead of promoting it to RF.
    for (row, (length, divider, budget)) in rows.iter().zip([
        (1024, 3, 60..=72),
        (1024, 3, 60..=72),
        (1024, 1, 23..=34),
        (1024, 0, 11..=21),
        (4096, 3, 252..=266),
    ]) {
        let data = row
            .strip_prefix("C6D ")
            .and_then(|s| s.strip_suffix(" rf=0"))
            .ok_or("wrong mode")?;
        let v = data
            .split_whitespace()
            .map(str::parse::<u32>)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| "bad row")?;
        if v.len() != 11
            || v[..4] != [3, length | (divider << 15), 794688, 491520]
            || !budget.contains(&v[4])
            || v[5..] != [length, 0, 0, 0, 0, 0]
        {
            return Err("unexpected dump");
        }
        total += length;
        times.push(v[4]);
    }
    if rows[5] != format!("DIGITAL windows=5 written={total} changing_unclipped=0 outside=0 rf=0") {
        return Err("bad summary");
    }
    Ok(
        json!({"source":"embedded verification/v20 aggregates","board":"XIAO ESP32-C6","normal":telemetry(&normal[0])?,
        "after_dump":telemetry(&rows[6])?,"watchdog_ms":ms,"window_us":times,"written":total,
        "nonzero_iq":0,"rf_verified":false,"device_access":false}),
    )
}
fn paths(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.21 path 1000 rf=0") {
        return Err("wrong path version");
    }
    for i in 0..22 {
        slos_rt::c6_path::negative_control(lines.next().ok_or("missing path")?, i)
            .ok_or("changed path evidence")?;
    }
    if lines.next()
        != Some("PATH trials=22 completed=7 timeouts=15 written=7168 nonzero=0 outside=0 rf=0")
    {
        return Err("wrong path totals");
    }
    let adc = telemetry(lines.next().ok_or("missing path audit")?)?;
    if lines.next().is_some() {
        return Err("extra path data");
    }
    Ok(
        json!({"source":"embedded verification/v21/c6-path.txt","routes":16,"completed_route":15,
        "completed_windows":7,"timeouts":15,"written":7168,"nonzero_words":0,"after_path":adc,"rf_verified":false}),
    )
}
const PATHS: &str = include_str!("../../verification/v21/c6-path.txt");
pub fn verify() -> Result<Value> {
    let mut report = check(ADC, LAB, STALL)?;
    report["path_v21"] = paths(PATHS)?;
    Ok(report)
}

#[test]
fn reject_altered_c6_reports() {
    verify().unwrap();
    assert!(paths(&PATHS.replace("491520", "0")).is_err());
    assert!(paths(&PATHS.replace("timeouts=15", "timeouts=14")).is_err());
    assert!(paths(&format!("{PATHS}extra")).is_err());
    for (key, value) in [
        ("samples=65536", "samples=65535"),
        ("gaps=0", "gaps=1"),
        ("lp_recomputed=65504", "lp_recomputed=0"),
        ("rf=0", "rf=1"),
    ] {
        assert!(check(&ADC.replace(key, value), LAB, STALL).is_err());
    }
    assert!(check(ADC, &LAB.replace("1024 0 0 0 0 0", "1024 1 1 0 1 0"), STALL).is_err());
    assert!(check(ADC, LAB, &STALL.replace("watchdog", "other")).is_err());
}
