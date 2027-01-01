//! Compare separate runs. Analog readings bracket the RX gate, whereas
//! digital selections have live evidence. Neither measures a frequency.
use super::{Result, Value, hold, json, replay};
use slos_rt::{
    c6_bbadc::{INPUT_SHORT, LOCK, SELECT, Snapshot},
    c6_queue::reference61,
    c6_synth,
};

const BASE: &str = include_str!("../../../../verification/v63/c6-bbadc6.txt");
const RATE: &str = include_str!("../../../../verification/v63/c6-rate6.txt");

pub(super) fn describe([a, b, d]: Snapshot) -> Value {
    json!({"reg4":a&255,"adc_div_code":(a>>2)&3,"reset_b":a&1,
        "status":[(a>>8)&255,(b>>8)&255],"bbpll_lock":[a&LOCK!=0,b&LOCK!=0],
        "reg9":(a>>16)&255,"reg10":a>>24,"input_short":a&INPUT_SHORT!=0,
        "digital":d,"digital_selection":u32::from(d&SELECT!=0)})
}

fn history() -> Result<Value> {
    // The older analog byte was read *after* the reference had stopped.
    for text in [
        include_str!("../../../../verification/v38/c6-ref6.txt"),
        include_str!("../../../../verification/v38/c6-repeat.txt"),
    ] {
        let mut rows = text.lines().filter(|v| v.starts_with("SYN "));
        let syn = core::array::from_fn(|_| rows.next().unwrap_or_default());
        let nrx = text
            .lines()
            .find(|v| v.starts_with("NRX "))
            .ok_or("legacy NRX")?;
        if !syn[0].starts_with("SYN 0 107 ")
            || rows.next().is_some()
            || c6_synth::verify_reference(syn, nrx).is_none()
        {
            return Err("post-reference divider");
        }
    }
    let (rx, _, paired) = reference61(include_str!("../../../../verification/v61/reference.txt"))
        .ok_or("digital reference")?;
    if rx.target[0] == 0 || paired.iter().any(|v| v[1] & 4096 != 0 || v[5] & 4096 != 0) {
        return Err("digital reference selection");
    }
    Ok(json!({"post_reference_v38_reg4":107,"passive_v61_selection":0,"simultaneous":false}))
}

pub(in crate::c6) fn verify() -> Result<Value> {
    let (_, a) = replay("bbadc6", "bbadc6", BASE, 63)?;
    let (_, b) = replay("rate6", "rate6", RATE, 63)?;
    let mut observed = Vec::new();
    for text in [
        include_str!("../../../../verification/v63/host-bbadc6.txt"),
        include_str!("../../../../verification/v63/host-rate6.txt"),
    ] {
        let readings = text
            .lines()
            .map(hold::witness)
            .collect::<Result<Vec<_>>>()?;
        if readings.len() != 2 {
            return Err("ADC host evidence");
        }
        observed.push(readings);
    }
    let mut normal = include_str!("../../../../verification/v63/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../../verification/v63/s3-normal.txt").lines();
    if include_str!("../../../../verification/v63/s3-ap.txt")
        .lines()
        .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.63 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.63 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("ADC test receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    let matched = a["matched_beacons"].as_u64().ok_or("first count")?
        + b["matched_beacons"].as_u64().ok_or("second count")?;
    Ok(
        json!({"bbadc6":a,"rate6":b,"host":observed,"c6_normal":restored,"history":history()?,
        "target_beacon_verified":matched>0,"c6_vendor_library":false,"live_access":false,
        "measured_adc_hz":Value::Null,"rf_lock":"unknown"}),
    )
}

#[test]
fn never_substitute_a_control_for_the_rate_trial() {
    let swapped = BASE.replace("bbadc6", "rate6");
    assert!(replay("rate6", "rate6", &swapped, 63).is_err());
    for (from, to) in [
        ("BBADC 2", "BBADC 1"),
        (" 250\n", " 249\n"),
        (" 8206 ", " 12302 "),
        ("MATCH 0 0", "MATCH 0 1"),
    ] {
        let bad = RATE.replace("\r\n", "\n").replacen(from, to, 1);
        assert_ne!(bad, RATE.replace("\r\n", "\n"));
        assert!(replay("rate6", "rate6", &bad, 63).is_err());
    }
}
