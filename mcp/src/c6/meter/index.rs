//! Offline replay of the 48/50 crossover. A selected register value is
//! independent from the selector response and the final frame audit.
use super::{Result, Value, hold, json, replay};
use slos_rt::{c6_index::secondary_offset, c6_queue::reference61};

const FORWARD: &str = include_str!("../../../../verification/v62/c6-index6.txt");
const REVERSE: &str = include_str!("../../../../verification/v62/c6-reverse6.txt");

pub(in crate::c6) fn verify() -> Result<Value> {
    let (_, a) = replay("index6", "index6", FORWARD, 62)?;
    let (_, b) = replay("reverse6", "reverse6", REVERSE, 62)?;
    for i in 0..2 {
        let f = &a["index_windows"][i];
        let r = &b["index_windows"][1 - i];
        if f["active"] != r["active"] || f["before"] != r["before"] || f["limits"] != r["limits"] {
            return Err("index crossover");
        }
    }
    let mut witnesses = Vec::new();
    for text in [
        include_str!("../../../../verification/v62/host-index6.txt"),
        include_str!("../../../../verification/v62/host-reverse6.txt"),
    ] {
        let mut lines = text.lines();
        let start = hold::witness(lines.next().ok_or("missing concurrent witness")?)?;
        let end = match lines.next().ok_or("missing follow-up")? {
            "WITNESS ERROR 170" => json!({"error":170,"observed":false}),
            row => hold::witness(row)?,
        };
        if lines.next().is_some() {
            return Err("ambiguous witness");
        }
        witnesses.push(json!({"concurrent":start,"follow_up":end}));
    }
    let verified_observations = 2 + witnesses
        .iter()
        .filter(|w| w["follow_up"]["rssi_dbm"].is_number())
        .count();
    let mut normal = include_str!("../../../../verification/v62/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../../verification/v62/s3-normal.txt").lines();
    if include_str!("../../../../verification/v62/s3-ap.txt")
        .lines()
        .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.62 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.62 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("index test receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    let (_, _, historical) =
        reference61(include_str!("../../../../verification/v61/reference.txt"))
            .ok_or("historical gain field")?;
    let bound = (historical[0][3] >> 8) as u8;
    if historical.iter().any(|p| (p[3] >> 8) as u8 != bound) {
        return Err("varying historical FE field");
    }
    let matched = a["matched_beacons"].as_u64().ok_or("first count")?
        + b["matched_beacons"].as_u64().ok_or("second count")?;
    Ok(
        json!({"index6":a,"reverse6":b,"host":witnesses,"verified_host_observations":verified_observations,"c6_normal":restored,
        "target_beacon_verified":matched>0,"c6_vendor_library":false,"live_access":false,
        "historical_secondary_boundary":bound,"historical_offset_from_80":secondary_offset(bound),
        "gain_table_written":false,"forced_latch":false,"calibrated_gain_db":Value::Null}),
    )
}

#[test]
fn reject_wrong_order_and_inconsistent_observations() {
    for (mode, log, other) in [
        ("index6", FORWARD, "reverse6"),
        ("reverse6", REVERSE, "index6"),
    ] {
        assert!(replay(other, other, &log.replace(mode, other), 62).is_err());
        for (from, to) in [
            ("49231 49231 250", "49231 49231 249"),
            ("3326143", "3195071"),
            ("843075582", "809521150"),
            ("MATCH 0 0", "MATCH 0 1"),
        ] {
            let altered = log.replacen(from, to, 1);
            assert_ne!(log, altered);
            assert!(replay(mode, mode, &altered, 62).is_err());
        }
    }
}
