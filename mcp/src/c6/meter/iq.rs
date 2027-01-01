//! Distinguish an RX control readback, a unit coefficient and a real frame.
use super::{Result, Value, hold, json, replay};
use slos_rt::{
    c6_digital::{Row, stable_difference, summarize},
    c6_iq_trial::Audit,
    c6_rx_iq::Correction,
};

const CTRL: &str = include_str!("../../../../verification/v67/c6-iqctrl6.txt");
const STEP: &str = include_str!("../../../../verification/v67/c6-iqstep6.txt");

pub(super) fn describe(a: &Audit) -> Value {
    let [before, controls, armed, stopped, unstepped, restored] = a.stages;
    json!({"before":before,"controls":controls,"armed":armed,"stopped":stopped,
        "unstepped":unstepped,"restored":restored,"polls":a.polls,
        "codes":Correction::decode(armed[1]).map(Correction::codes)})
}

fn windows(log: &str, mode: &str) -> Result<(Value, [Row; 20])> {
    let (_, trial) = replay(mode, mode, log, 67)?;
    let rows = serde_json::from_value(trial["live_inputs"].clone()).map_err(|_| "IQ live rows")?;
    Ok((trial, rows))
}

fn witness(log: &str) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for line in log.lines() {
        out.push(match line {
            "WITNESS ERROR 170" => json!({"error":170,"observed":false}),
            _ => hold::witness(line)?,
        });
    }
    if out.len() != 2 {
        return Err("host witness count");
    }
    Ok(out)
}

pub(in crate::c6) fn verify() -> Result<Value> {
    let (ctrl, x) = windows(CTRL, "iqctrl6")?;
    let (step, y) = windows(STEP, "iqstep6")?;
    let groups = [&x[5..10], &x[10..15], &y[5..10], &y[10..15]];
    let deltas = groups
        .windows(2)
        .map(|w| stable_difference(w[0], w[1]))
        .collect::<Vec<_>>();
    let drift = groups.map(|g| summarize(g).map(|(_, v)| v));
    let (_, _, _, old) =
        slos_rt::c6_queue::reference66(include_str!("../../../../verification/v66/reference.txt"))
            .ok_or("prior callbacks")?;
    let historical = groups.map(|g| stable_difference(g, old.calls()));
    let matched = ctrl["matched_beacons"].as_u64().ok_or("IQ control count")?
        + step["matched_beacons"].as_u64().ok_or("IQ unit count")?;
    let host = [
        witness(include_str!(
            "../../../../verification/v67/host-iqctrl6.txt"
        ))?,
        witness(include_str!(
            "../../../../verification/v67/host-iqstep6.txt"
        ))?,
    ];
    let mut normal = include_str!("../../../../verification/v67/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../../verification/v67/s3-normal.txt").lines();
    if include_str!("../../../../verification/v67/s3-ap.txt")
        .lines()
        .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.67 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.67 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("RX IQ receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    Ok(
        json!({"iqctrl6":ctrl,"iqstep6":step,"adjacent_stable_xor":deltas,
        "variable_bits":drift,"historical_v66_callback_xor":historical,
        "host":host,"c6_normal":restored,"target_beacon_verified":matched>0,
        "rf_lock":"unknown","live_access":false,"c6_vendor_library":false,
        "calibrated":false,"tx_tested":false}),
    )
}

#[test]
fn reject_changed_control_missing_restore_or_live_mismatch() {
    for (old, new) in [
        ("RXIQ 1 2 0", "RXIQ 1 2050 0"),
        ("2 0 639896578 250", "2 65536 639896578 250"),
        ("INPUT 10 2 ", "INPUT 10 268435458 "),
        ("1610678272", "1610612736"),
        ("MATCH 0 0", "MATCH 0 1"),
    ] {
        let altered = STEP.replacen(old, new, 1);
        assert_ne!(altered, STEP);
        assert!(windows(&altered, "iqstep6").is_err(), "{old}");
    }
    assert!(witness("WITNESS 6 -25 1").is_err());
    assert!(witness("WITNESS 6 -25 2\nWITNESS 6 -20 6001").is_err());
}
