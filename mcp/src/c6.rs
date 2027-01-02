//! Verify counters independently of the serial transport. No device access.
mod direct;
mod radio;
mod station;
use crate::tools::Result;
use serde_json::{Value, json};
const ADC: &str = include_str!("../../verification/v20/c6-soak.txt");
const LAB: &str = include_str!("../../verification/v20/c6-lab.txt");
const STALL: &str = include_str!("../../verification/v20/c6-stall.txt");

fn telemetry(row: &str) -> Result<Value> {
    telemetry_count(row, 2048)
}
fn telemetry_count(row: &str, count: u64) -> Result<Value> {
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
    if n != count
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
const CLOCK: &str = include_str!("../../verification/v22/c6-clock.txt");

fn clock(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.22 clock 1000 rf=0") {
        return Err("wrong clock version");
    }
    let delta =
        slos_rt::c6_path::clock_controls(lines.by_ref().take(36)).ok_or("changed clock trials")?;
    let times = delta.map(|d| d.to_string()).join(",");
    if lines.next()
        != Some(format!("CLOCK windows=36 written=64512 nonzero=0 delta_us={times} rf=0").as_str())
    {
        return Err("wrong clock totals");
    }
    let (expiry, gap, adc) = timing(lines)?;
    Ok(
        json!({"source":"embedded verification/v22/c6-clock.txt","windows":36,"written":64512,"nonzero_words":0,
        "transfer_delta_us":delta,"adc_config":[99,150,3],"fragment_us":expiry,"max_host_gap_us":gap,"after_clock":adc,"rf_verified":false}),
    )
}

fn timing(lines: std::str::Lines<'_>) -> Result<(u64, u64, Value)> {
    timing_count(lines, 2048)
}
fn timing_count(mut lines: std::str::Lines<'_>, count: u64) -> Result<(u64, u64, Value)> {
    let expiry = lines
        .next()
        .and_then(|s| s.strip_prefix("FRAGMENT expired_us="))
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n >= 49000)
        .ok_or("bad expiration")?;
    let host = lines.next().ok_or("missing host timing")?;
    let mut f = host
        .strip_prefix("HOST ")
        .ok_or("host marker")?
        .split_ascii_whitespace();
    let mut num = |key: &str| f.next()?.strip_prefix(key)?.parse::<u64>().ok();
    if num("frames=") != Some(count) {
        return Err("bad frame count");
    }
    let gap = num("max_gap_us=").ok_or("host gap")?;
    let req = num("max_request_us=").ok_or("host latency")?;
    let late = num("gaps_gt48ms=").ok_or("gap count")?;
    let slow = num("requests_gt48ms=").ok_or("request count")?;
    if (gap > 48000) != (late > 0)
        || (req > 48000) != (slow > 0)
        || late >= count
        || slow > count
        || num("block_delta=") != Some(count)
    {
        return Err("host counts");
    }
    let se = num("span_error_us=").ok_or("missing span")?;
    let diff = num("clock_difference_us=").ok_or("missing diff")?;
    if num("failed=") != Some(0) || f.next().is_some() {
        return Err("host failure");
    }
    let adc = telemetry_count(lines.next().ok_or("missing ADC")?, count)?;
    let span = adc["span_us"].as_u64().ok_or("span")?;
    if lines.next().is_some()
        || span.abs_diff((count - 1) * 32000) != se
        || span.abs_diff(adc["host_us"].as_u64().ok_or("host timing")?) != diff
    {
        return Err("inconsistent time");
    }
    Ok((expiry, gap, adc))
}

const SENSE: &str = include_str!("../../verification/v23/c6-sense.txt");
const USB: &str = include_str!("../../verification/v23/c6-usb.txt");

fn sense(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.23 sense 1000 rf=0") {
        return Err("sense header");
    }
    let us = slos_rt::c6_path::sense_controls(lines.by_ref().take(8))
        .ok_or("unexpected estimator evidence")?;
    if lines.next() != Some("SENSE timeouts=8 written=8192 nonzero=0 rf=0") {
        return Err("sense totals");
    }
    let (expiry, gap, adc) = timing(lines)?;
    Ok(
        json!({"source":"embedded verification/v23/c6-sense.txt","timeouts":8,"elapsed_us":us,"written":8192,"nonzero_words":0,"fragment_us":expiry,"max_host_gap_us":gap,"after_sense":adc,"rf_verified":false}),
    )
}
fn usb(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.23 usb 1000 rf=0") {
        return Err("usb header");
    }
    let mut keys = lines
        .next()
        .and_then(|s| s.strip_prefix("USB records=4096 bytes=786432 "))
        .and_then(|s| s.strip_suffix(" rf=0"))
        .ok_or("usb totals")?
        .split_ascii_whitespace();
    let mut num = |k: &str| {
        keys.next()
            .and_then(|s| s.strip_prefix(k))
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or("usb counter")
    };
    let held = num("held_us=")?;
    let us = num("blocked_us=")?;
    let ack = num("lp_acks=")?;
    let feeds = num("feeds=")?;
    let start = num("start=")?;
    let end = num("end=")?;
    if keys.next().is_some()
        || held < 2200000
        || !(1000000..=5000000).contains(&us)
        || ack.abs_diff(us / 1000) > 2
        || feeds > 200
        || ack.abs_diff(feeds * 32) > 33
        || end.checked_sub(start).is_none_or(|x| x < ack)
    {
        return Err("usb timing");
    }
    let (expiry, gap, adc) = timing(lines)?;
    Ok(
        json!({"source":"embedded verification/v23/c6-usb.txt","synthetic_bytes":786432,"held_us":held,"blocked_us":us,"lp_acks":ack,"feeds":feeds,"fragment_us":expiry,"max_host_gap_us":gap,"after_usb":adc,"rf_verified":false}),
    )
}
const GATE: &str = include_str!("../../verification/v24/c6-gate.txt");

fn gate(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.24 gate 1000 rf=0") {
        return Err("gate header");
    }
    let us = slos_rt::c6_path::gate_controls(lines.by_ref().take(26))
        .ok_or("unexpected clock/reset evidence")?;
    if lines.next()
        != Some(
            "GATE estimator_timeouts=26 dump_timeouts=15 written=11264 constant_nonzero=5120 changes=0 rf=0",
        )
    {
        return Err("gate totals");
    }
    let (expiry, gap, adc) = timing(lines)?;
    Ok(
        json!({"source":"embedded verification/v24/c6-gate.txt","estimator_timeouts":26,"elapsed_us":us,
       "dump_timeouts":15,"written":11264,"constant_nonzero":5120,"changes":0,
       "nonzero_after_clock_off":true,"zero_after_fe_reset":true,
       "fragment_us":expiry,"max_host_gap_us":gap,"after_gate":adc,"rf_verified":false}),
    )
}
const BUS: &str = include_str!("../../verification/v25/c6-bus.txt");
const REPEAT: &str = include_str!("../../verification/v25/c6-repeat.txt");

const MAPPED: &str = include_str!("../../verification/v26/c6-bus.txt");
const CYCLE: &str = include_str!("../../verification/v26/c6-cycle.txt");
const AGAIN: &str = include_str!("../../verification/v26/c6-repeat.txt");

fn cycle(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.26 cycle 1000 rf=0") {
        return Err("cycle header");
    }
    let r = slos_rt::c6_signal::verify(lines.by_ref().take(84)).ok_or("invalid ring evidence")?;
    let [a, b, c] = r.positions;
    let [x, y, z] = r.elapsed;
    let totals = format!(
        "CYCLE windows=84 varying=24 wraps=672 positions={a},{b},{c} elapsed_us={x},{y},{z} rf=0"
    );
    if lines.next() != Some(totals.as_str()) {
        return Err("cursor accounting");
    }
    let (expiry, gap, adc) = timing(lines)?;
    let mut comparisons = Vec::new();
    for rate in [16, 40, 80] {
        for mode in [79, 80] {
            let mut power = [0.; 4];
            let mut lag = [0.; 4];
            let mut cross = 0.0_f64;
            for v in r.active.iter().filter(|v| v.rate == rate && v.mode == mode) {
                let [i, q] = v.var.map(f64::from);
                power[v.phase as usize] = (i + q) / 4096.;
                cross = cross.max((f64::from(v.covariance) / (i * q).sqrt()).abs());
                for (s, d) in lag.iter_mut().zip(v.difference) {
                    *s += (1. - f64::from(d) / (2. * (i + q))) / 4.;
                }
            }
            let relative = (power[1] + power[2]) / (power[0] + power[3]) - 1.;
            comparisons.push(
                json!({"mode":mode,"nominal_mwords_s":rate,"abba_power_codes_squared":power,
                "external_relative_to_onboard":relative,"max_abs_iq_correlation":cross,
                "mean_real_autocorrelation_lags_1_2_4_16":lag}),
            );
        }
    }
    let rates: [f64; 3] =
        std::array::from_fn(|n| f64::from(r.positions[n]) / f64::from(r.elapsed[n]));
    Ok(
        json!({"windows":84,"wraps":672,"varying_windows":24,"retained_words":84*16384,
        "cursor_mwords_s":rates,"max_step":r.peak,"comparisons":comparisons,"fragment_us":expiry,
        "max_host_gap_us":gap,"after_cycle":adc,"rf_verified":false}),
    )
}

#[test]
fn reject_altered_cycles() {
    for log in [CYCLE, AGAIN] {
        cycle(log).unwrap();
        for (row, col, token) in [
            (1, 1, "170"),
            (2, 3, "0"),
            (4, 4, "7"),
            (5, 5, "1"),
            (5, 6, "0"),
            (6, 7, "999"),
            (7, 8, "1"),
            (4, 9, "0"),
            (4, 11, "4294967295"),
            (5, 13, "2147483647"),
            (5, 14, "4294967295"),
            (84, 17, "1"),
        ] {
            let mut lines = log.lines().collect::<Vec<_>>();
            let mut fields = lines[row].split_ascii_whitespace().collect::<Vec<_>>();
            assert_ne!(fields[col], token);
            fields[col] = token;
            let line = fields.join(" ");
            lines[row] = &line;
            assert!(cycle(&lines.join("\n")).is_err());
        }
        for bad in [
            log.replace("wraps=672", "wraps=671"),
            log.replace("rf=0", "rf=1"),
            format!("{log}extra"),
        ] {
            assert!(cycle(&bad).is_err());
        }
    }
    assert!(bus(&MAPPED.replace(" 201472 ", " 0 "), true).is_err());
    assert!(bus(MAPPED, false).is_err());
}
fn bus(log: &str, mapped: bool) -> Result<Value> {
    let mut lines = log.lines();
    let header = if mapped {
        "SLOS C6 0.0.26 bus 1000 rf=0"
    } else {
        "SLOS C6 0.0.25 bus 1000 rf=0"
    };
    if lines.next() != Some(header) {
        return Err("bus header");
    }
    let rows = lines.by_ref().take(32);
    let r = if mapped {
        slos_rt::c6_path::mapped_controls(rows)
    } else {
        slos_rt::c6_path::bus_controls(rows)
    }
    .ok_or("RX bus controls")?;
    let readback = if mapped { [393, 256] } else { [0, 0] };
    let totals = format!(
        "BUS estimator_timeouts=32 written={} varying_windows=8 varying_words={} i_changes={} q_changes={} i_span={} q_span={} rf=0",
        r.written, r.varying_words, r.changes[0], r.changes[1], r.max_span[0], r.max_span[1]
    );
    if lines.next() != Some(totals.as_str()) {
        return Err("bus totals");
    }
    let (expiry, gap, adc) = timing(lines)?;
    Ok(
        json!({"written":r.written,"varying_windows":8,"varying_words":r.varying_words,
        "changes":r.changes,"max_span_codes_capped_255":r.max_span,
        "estimator_timeouts":32,"selector_readback":readback,"rom_slots":[0,0],"alternate_mapping_checked":mapped,"rf_verified":false,
        "fragment_us":expiry,"max_host_gap_us":gap,"after_bus":adc}),
    )
}

#[test]
fn reject_changed_bus_controls() {
    for log in [BUS, REPEAT] {
        bus(log, false).unwrap();
        for (from, to) in [
            ("70 16 ", "70 112 "),
            ("79 402653296", "79 402653808"),
            (" 83 402653296", " 80 402653296"),
            (" 85 16 ", " 70 16 "),
            ("varying_windows=8", "varying_windows=7"),
            ("rf=0", "rf=1"),
        ] {
            let bad = log.replacen(from, to, 1);
            assert_ne!(bad, log);
            assert!(bus(&bad, false).is_err());
        }
        for (row, col, val) in [
            (10, 7, "0"),
            (10, 8, "1024"),
            (10, 17, "32639"),
            (12, 15, "0"),
            (16, 10, "1024"),
            (26, 6, "1024"),
            (27, 16, "1"),
            (31, 7, "1"),
        ] {
            let mut lines = log.lines().collect::<Vec<_>>();
            let mut fields = lines[row].split_ascii_whitespace().collect::<Vec<_>>();
            assert_ne!(fields[col], val);
            fields[col] = val;
            let bad = fields.join(" ");
            lines[row] = &bad;
            assert!(bus(&lines.join("\n"), false).is_err());
        }
        assert!(bus(&format!("{log}extra"), false).is_err());
    }
}

mod cold;
mod domain;
mod meter;
mod reference;
mod relay;
const HANDOFF: &str = include_str!("../../verification/v27/c6-handoff.txt");
const REPLAY: &str = include_str!("../../verification/v27/c6-repeat.txt");
fn handoff(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.27 handoff 1000 rf=0") {
        return Err("handoff image");
    }
    let rows = lines.by_ref().take(6);
    let [n, w, t, peak, margin] = slos_rt::handoff::verify(rows).ok_or("bank audit")?;
    let totals = format!(
        "HANDOFF segments={n} words={w} elapsed_us={t} peak_us={peak} margin_words={margin} rf=0"
    );
    if lines.next() != Some(totals.as_str()) {
        return Err("handoff totals");
    }
    let (expiry, gap, adc) = timing(lines)?;
    let mut phases = Vec::new();
    for line in log.lines().skip(1).take(6) {
        let fields: Vec<u32> = line
            .split_ascii_whitespace()
            .skip(1)
            .take(17)
            .map(|v| v.parse())
            .collect::<std::result::Result<_, _>>()
            .map_err(|_| "handoff row")?;
        phases.push(
            json!({"profile":fields[0],"segments":fields[2],"words":fields[3],
          "elapsed_us":fields[4],"wraps":fields[13],"blocks":fields[9]>>8,"tail":fields[3]%1024,
          "changed_sums":fields[10]>>8,"varying_segments":fields[11],
          "estimator_us":[fields[16]&65535,fields[16]>>16]}),
        );
    }
    Ok(
        json!({"segments":n,"words":w,"elapsed_us":t,"peak_us":peak,"margin_words":margin,
        "profiles":phases,"estimator_timeouts":12,"fragment_us":expiry,"max_host_gap_us":gap,
        "after_handoff":adc,"rf_verified":false}),
    )
}

#[test]
fn reject_bad_handoffs() {
    for log in [HANDOFF, REPLAY] {
        handoff(log).unwrap();
        for bad in [
            log.replace("rf=0", "rf=1"),
            log.replace("HANDOFF segments=2304", "HANDOFF segments=2303"),
            log.replace("C6H 80", "C6H 79"),
            format!("{log}extra"),
        ] {
            assert!(handoff(&bad).is_err());
        }
        for index in 1..=17 {
            let mut lines: Vec<_> = log.lines().map(str::to_string).collect();
            let mut row: Vec<_> = lines[3].split_ascii_whitespace().collect();
            row[index] = "4294967295";
            lines[3] = row.join(" ");
            assert!(handoff(&lines.join("\n")).is_err());
        }
    }
}

const MAC: &str = include_str!("../../verification/v32/c6-mac.txt");
fn mac_lab(log: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.32 mac 1000 rf=0") {
        return Err("invalid MAC header");
    }
    mac_summary(lines, "embedded verification/v32/c6-mac.txt")
}
fn mac_summary(mut lines: std::str::Lines<'_>, source: &str) -> Result<Value> {
    let lengths = [24u32, 32, 59, 60, 61, 124, 512, 1500];
    let total = lengths.iter().sum::<u32>() * 8;
    if lines.next()!=Some(format!("MAC link=usb rx=64 tx=64 raw_bytes_each={total} min=24 max=1500 refused=11 expired=1 wrap=1 rf=0").as_str()){
        return Err("invalid MAC fixture summary");
    }
    let (expiry, gap, adc) = timing(lines)?;
    Ok(
        json!({"source":source,"link":"usb","kind":"802.11 non-QoS data",
        "raw_lengths":lengths,"reported_rx":64,"reported_tx":64,"raw_bytes_each":total,"refused":11,
        "expired":1,"sequence_wrap":true,"after_mac":adc,"fragment_us":expiry,"max_host_gap_us":gap,
        "over_air":false,"he_verified":false,"rf_verified":false}),
    )
}
#[test]
fn mac_fixture_excludes_air_claims() {
    mac_lab(MAC).unwrap();
    for token in [
        "0.0.32",
        "link=usb",
        "rx=64",
        "tx=64",
        "18976",
        "refused=11",
        "wrap=1",
        "rf=0",
        "failed=0",
    ] {
        assert!(mac_lab(&MAC.replacen(token, "bad", 1)).is_err());
    }
    assert!(mac_lab(&format!("{MAC}extra")).is_err());
}

const WIFI: &str = include_str!("../../verification/v33/c6-wifi.txt");
const REPEAT_WIFI: &str = include_str!("../../verification/v33/c6-repeat.txt");

fn wifi_lab(log: &str, source: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.33 wifi 1000 rf=0") {
        return Err("invalid Wi-Fi lab header");
    }
    let a = slos_rt::c6_wifi::verify([
        lines.next().ok_or("missing first bank")?,
        lines.next().ok_or("missing second bank")?,
    ])
    .ok_or("invalid RX queue evidence")?;
    if lines.next() != Some(a.to_string().as_str()) || a.completions != 0 {
        return Err("inconsistent digital-only run");
    }
    let usb = mac_summary(lines, source)?;
    Ok(
        json!({"source":source,"queues":2,"ready_us":a.ready_us,"listen_us":a.listen_us,
    "returned":a.completions,"data_fcs":a.data_fcs,"usb":usb}),
    )
}
#[test]
fn wifi_summary_requires_both_banks_and_usb_audit() {
    for log in [WIFI, REPEAT_WIFI] {
        wifi_lab(log, "test").unwrap();
        for token in [
            "0.0.33",
            "WIFI 1",
            "131328",
            "returned=0",
            "data_fcs=0",
            "phy=0",
            "link=usb",
            "failed=0",
        ] {
            assert!(wifi_lab(&log.replacen(token, "bad", 1), "test").is_err());
        }
        assert!(wifi_lab(&format!("{log}extra"), "test").is_err());
    }
}

const FRONT: &str = include_str!("../../verification/v34/c6-phy.txt");
const FRONT_AGAIN: &str = include_str!("../../verification/v34/c6-repeat.txt");
fn front_lab(log: &str, source: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.34 phy 1000 rf=0") {
        return Err("invalid PHY lab header");
    }
    front_summary(lines, source, false)
}
fn front_summary(mut lines: std::str::Lines<'_>, source: &str, auto: bool) -> Result<Value> {
    let check = if auto {
        slos_rt::c6_wifi::verify_auto
    } else {
        slos_rt::c6_wifi::verify_front
    };
    let audit = check(core::array::from_fn(|_| lines.next().unwrap_or_default()))
        .ok_or("invalid C6 front end controls")?;
    if lines.next() != Some(audit.to_string().as_str()) || audit.returned != [0, 0] {
        return Err("inconsistent RX observations");
    }
    let usb = mac_summary(lines, source)?;
    Ok(
        json!({"source":source,"states":["off","on"],"checks":1000,"listen_us":audit.listen_us,
    "returned":audit.returned,"data_fcs":audit.data,"beacon_fcs":audit.beacons,"usb":usb}),
    )
}
#[test]
fn front_replay() {
    for log in [FRONT, FRONT_AGAIN] {
        front_lab(log, "test").unwrap();
        for token in [
            "0.0.34",
            "PHY 0",
            "103153853",
            "250 WIFI",
            "FRONT",
            "beacons=0,0",
            "checks=1000",
            "link=usb",
            "failed=0",
        ] {
            assert!(front_lab(&log.replacen(token, "bad", 1), "test").is_err());
        }
        assert!(front_lab(&format!("{log}extra"), "test").is_err());
    }
}
const SYNTH: &str = include_str!("../../verification/v35/c6-synth.txt");
const SYNTH_AGAIN: &str = include_str!("../../verification/v35/c6-repeat.txt");

fn synth_lab(log: &str, source: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.35 synth 1000 rf=0") {
        return Err("invalid synth header");
    }
    synth_summary(lines, source, false)
}
fn synth_summary(mut lines: std::str::Lines<'_>, source: &str, auto: bool) -> Result<Value> {
    use slos_rt::c6_synth::{CHANNEL6, NRX6, nominal_hz, verify};
    let records = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let nrx = lines.next().ok_or("missing NRX")?;
    let audit = verify(records, nrx).ok_or("inconsistent frequency registers")?;
    if lines.next() != Some(audit.to_string().as_str()) {
        return Err("inconsistent divider summary");
    }
    let front = front_summary(lines, source, auto)?;
    Ok(
        json!({"source":source,"divider":CHANNEL6,"nominal_hz":nominal_hz(CHANNEL6),"nrx":NRX6,"restored":audit.restored,
        "status_62_12":audit.status,"front":front}),
    )
}
#[test]
fn synth_replay() {
    for log in [SYNTH, SYNTH_AGAIN] {
        synth_lab(log, "test").unwrap();
        for token in [
            "0.0.35",
            "SYN 2",
            "144563719",
            "148757767",
            "NRX",
            "386151342",
            "lock=unknown",
            "restored=2",
            "FRONT",
            "link=usb",
            "failed=0",
        ] {
            assert!(synth_lab(&log.replacen(token, "bad", 1), "test").is_err());
        }
        assert!(synth_lab(&format!("{log}extra"), "test").is_err());
    }
}
const GAIN: &str = include_str!("../../verification/v36/c6-gain6.txt");
const GAIN_AGAIN: &str = include_str!("../../verification/v36/c6-repeat.txt");
fn gain_lab(log: &str, source: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.36 gain6 1000 rf=0") {
        return Err("invalid gain header");
    }
    gain_summary(lines, source)
}
fn gain_summary(mut lines: std::str::Lines<'_>, source: &str) -> Result<Value> {
    let samples = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let row = lines.next().ok_or("missing gain summary")?;
    let map = slos_rt::c6_gain::replay(row).ok_or("invalid gain classes")?;
    let mut phy = lines.clone().skip(6);
    let audit = slos_rt::c6_gain::verify(
        &map,
        samples,
        core::array::from_fn(|_| phy.next().unwrap_or_default()),
        true,
    )
    .ok_or("gain control mismatch")?;
    if map.distinct != 73 || audit.comparator != [0, 20, 0, 0] || audit.channel6 != 0 {
        return Err("unexpected gain observations");
    }
    let synth = synth_summary(lines, source, true)?;
    Ok(
        json!({"source":source,"slots":79,"distinct":map.distinct,"endpoint_codes":[map.first,map.last],"reference_code":map.first,"comparator":audit.comparator,"beacon_channel6":audit.channel6,"synth":synth}),
    )
}
#[test]
fn gain_replay() {
    for log in [GAIN, GAIN_AGAIN] {
        gain_lab(log, "test").unwrap();
        for tag in [
            "gain6", "GAIN 1", "TRACK 2", " 48 1 ", "MAP 79", " 73 ", " 10 ", "NRX", "PHY 1",
            "rf=0", "failed=0",
        ] {
            assert!(gain_lab(&log.replacen(tag, "bad", 1), "test").is_err());
        }
        assert!(gain_lab(&format!("{log}extra"), "test").is_err());
    }
}
const BANK: &str = include_str!("../../verification/v37/c6-table6.txt");
const REPEAT_BANK: &str = include_str!("../../verification/v37/c6-repeat.txt");
fn bank_lab(log: &str, source: &str) -> Result<Value> {
    let mut lines = log.lines();
    if lines.next() != Some("SLOS C6 0.0.37 table6 1000 rf=0") {
        return Err("invalid bank header");
    }
    let audit =
        slos_rt::c6_bank::verify(core::array::from_fn(|_| lines.next().unwrap_or_default()))
            .ok_or("invalid staging, limits or recovery")?;
    let gain = gain_summary(lines, source)?;
    if audit.at_50 != 201309 || gain["reference_code"] != 201367 {
        return Err("unexpected index response");
    }
    Ok(
        json!({"source":source,"applied":audit.applied,"restored":audit.restored,"index50":audit.at_50,"staging_verified":true,"gain":gain}),
    )
}

#[test]
fn bank_replay() {
    for log in [BANK, REPEAT_BANK] {
        bank_lab(log, "test").unwrap();
        for tag in [
            "table6",
            "BANK 1",
            "BANK 2",
            "1330531919",
            "201309",
            "TRACK 1",
            "SYN 2",
            "PHY 1",
            "FRONT",
            "failed=0",
        ] {
            assert!(bank_lab(&log.replacen(tag, "bad", 1), "test").is_err());
        }
        assert!(bank_lab(&format!("{log}extra"), "test").is_err());
    }
}
pub fn verify() -> Result<Value> {
    let mut report = check(ADC, LAB, STALL)?;
    if BANK.lines().take(8).ne(REPEAT_BANK.lines().take(8)) {
        return Err("bank trial mismatch");
    }
    report["reference_v38"] = reference::verify()?;
    report["cold_v39"] = cold::verify()?;
    report["meter_v40"] = meter::verify()?;
    report["rx_v41"] = meter::verify41()?;
    report["rx_v42"] = meter::verify42()?;
    report["rx_v43"] = meter::verify43()?;
    report["rx_v44"] = meter::verify44()?;
    report["rx_v45"] = meter::verify45()?;
    report["rx_v46"] = meter::verify46()?;
    report["rx_v50"] = meter::verify50()?;
    report["rx_v51"] = meter::verify51()?;
    report["pair_v56"] = meter::verify56()?;
    report["ckgen_v57"] = meter::verify57()?;
    report["hold_v58"] = meter::hold::verify58()?;
    report["live_v59"] = meter::verify59()?;
    report["clock_v60"] = meter::verify60()?;
    report["analog_v61"] = meter::analog::verify()?;
    report["index_v62"] = meter::index::verify()?;
    report["bbadc_v63"] = meter::bbadc::verify()?;
    report["rfpath_v64"] = meter::rfpath::verify()?;
    report["direct_v80"] = direct::verify()?;
    report["station_v79"] = station::verify()?;
    report["wifi_v78"] = radio::verify()?;
    report["adc_edge_v77"] = meter::pbus::verify77()?;
    report["adc_flow_v76"] = meter::pbus::verify76()?;
    report["stream_v75"] = meter::pbus::verify75()?;
    report["noise_v74"] = meter::pbus::verify74()?;

    report["sdm_v73"] = meter::pbus::verify73()?;

    report["agc_watch_v72"] = meter::pbus::verify72()?;

    report["rx_switch_v71"] = meter::pbus::verify71()?;

    report["rf_select_v70"] = meter::pbus::verify70()?;
    report["pbus_v69"] = meter::pbus::verify()?;
    report["gain_plan_v68"] = meter::gain_plan::verify()?;
    report["rx_iq_v67"] = meter::iq::verify()?;
    report["digital_v66"] = meter::digital::verify()?;
    report["bbseq_v65"] = meter::bbseq::verify()?;
    let mut link = slos_rt::dsss::link::lab::Trial::begin();
    for _ in 0..slos_rt::dsss::link::lab::CASES {
        link.step().ok_or("host DSSS link failure")?;
    }
    let (pairs, chips) = link.totals();
    report["digital_link_v54"] = json!({
        "source":"host synthetic", "pairs":pairs, "chips":chips,
        "modulation":"DSSS DBPSK 1 Mbit/s", "chip_aligned":true,
        "device_access":false, "rf_verified":false, "over_air":false, "he_verified":false
    });
    report["rx_v49"] = meter::verify49()?;
    report["rx_v48"] = meter::verify48()?;
    report["rx_v47"] = meter::verify47()?;
    report["bank_v37"] = json!({"trials":[bank_lab(BANK,"embedded verification/v37/c6-table6.txt")?,bank_lab(REPEAT_BANK,"embedded verification/v37/c6-repeat.txt")?],
        "vendor_reference":"build_only","vendor_ap_count":null,"table_committed":false,"table_readback_verified":false,
        "agc_tracking_verified":false,"lock":"unknown","controlled_ap":false,"rf_verified":false,"over_air":false});
    if GAIN.lines().take(6).ne(GAIN_AGAIN.lines().take(6)) {
        return Err("gain trial mismatch");
    }
    report["gain_v36"] = json!({"trials":[gain_lab(GAIN,"embedded verification/v36/c6-gain6.txt")?,gain_lab(GAIN_AGAIN,"embedded verification/v36/c6-repeat.txt")?],
    "raw_table_embedded":false,"calibrated":false,"agc_verified":false,"lock":"unknown","rf_verified":false,"over_air":false,"controlled_ap":false});
    report["synth_v35"] = json!({"trials":[synth_lab(SYNTH,"embedded verification/v35/c6-synth.txt")?,synth_lab(SYNTH_AGAIN,"embedded verification/v35/c6-repeat.txt")?],
        "divider_verified":true,"lock":"unknown","measured_hz":null,"rf_verified":false,"over_air":false,"gain_calibrated":false});
    report["front_v34"] = json!({"trials":[front_lab(FRONT,"embedded verification/v34/c6-phy.txt")?,front_lab(FRONT_AGAIN,"embedded verification/v34/c6-repeat.txt")?],
    "front_controls_verified":true,"phy_verified":false,"rf_verified":false,"over_air":false,"controlled_ap":false});
    report["wifi_v33"] = json!({"trials":[wifi_lab(WIFI,"embedded verification/v33/c6-wifi.txt")?,wifi_lab(REPEAT_WIFI,"embedded verification/v33/c6-repeat.txt")?],"digital_mac_ready":true,"phy_verified":false,"rf_verified":false,"over_air":false});
    report["mac_v32"] = mac_lab(MAC)?;
    report["domain_v31"] = domain::verify()?;
    report["windows_v30"] = relay::windows()?;
    report["fir_v29"] = relay::fir()?;
    report["relay_v28"] = relay::verify()?;
    report["handoff_v27"] = json!({"source":"embedded verification/v27 c6-handoff and c6-repeat","trials":[handoff(HANDOFF)?,handoff(REPLAY)?],"filter_length":1024,"rf_verified":false});
    report["rx_v26"] = json!({"source":"embedded verification/v26 c6-bus, c6-cycle and c6-repeat",
        "bus":bus(MAPPED,true)?,"selector_profile_80":[393,256],"trials":[cycle(CYCLE)?,cycle(AGAIN)?],
        "rf_verified":false});
    report["bus_v25"] = json!({"source":"embedded verification/v25/c6-bus.txt and c6-repeat.txt","trials":[bus(BUS,false)?,bus(REPEAT,false)?],"rf_verified":false});
    report["gate_v24"] = gate(GATE)?;
    report["usb_v23"] = usb(USB)?;
    report["sense_v23"] = sense(SENSE)?;
    report["clock_v22"] = clock(CLOCK)?;
    report["path_v21"] = paths(PATHS)?;
    Ok(report)
}

#[test]
fn reject_altered_gate_trials() {
    for (key, bad) in [
        ("46 112", "46 16"),
        ("48 16", "48 112"),
        ("0 0 0 50 16", "1024 0 0 50 16"),
        ("0 0 0 68 16", "1024 0 0 68 16"),
        ("C6G 2", "C6G 3"),
        ("1024 0 0 0 1024", "1024 1 0 0 1024"),
        ("changes=0", "changes=1"),
        ("rf=0", "rf=1"),
    ] {
        let log = GATE.replace(key, bad);
        assert_ne!(log, GATE);
        assert!(gate(&log).is_err());
    }
    assert!(gate(&format!("{GATE}extra")).is_err());
}
#[test]
fn reject_altered_c6_reports() {
    verify().unwrap();
    for (key, bad) in [
        ("16 200", "24 200"),
        ("32639", "0"),
        ("12 16", "13 16"),
        ("timeouts=8", "timeouts=0"),
        ("rf=0", "rf=1"),
    ] {
        assert_ne!(SENSE.replace(key, bad), SENSE);
        assert!(sense(&SENSE.replace(key, bad)).is_err());
    }
    for key in [
        "bytes=786432",
        "held_us=",
        "blocked_us=",
        "lp_acks=",
        "feeds=",
        "end=",
        "failed=0",
    ] {
        assert!(usb(&USB.replace(key, "omitted")).is_err());
    }
    assert!(usb(&USB.replace("lp_acks=2160", "lp_acks=0")).is_err());
    for (src, bad) in [
        ("50566755", "50566754"),
        ("2147483648", "2149580800"),
        ("written=64512", "written=1"),
        ("failed=0", "failed=1"),
        ("block_delta=2048", "block_delta=2049"),
        ("C6C 3", "C6C 2"),
    ] {
        assert_ne!(CLOCK.replace(src, bad), CLOCK);
        assert!(clock(&CLOCK.replace(src, bad)).is_err());
    }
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
