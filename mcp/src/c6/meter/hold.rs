//! Replay the S3 trial without attributing aggregate activity to one AP.
use super::{Result, Value, json, replay};
use slos_rt::{c6_queue::reference58, c6_sync::NAMES};

const HOLD: &str = include_str!("../../../../verification/v58/c6-hold6.txt");
const REFERENCE: &str = include_str!("../../../../verification/v58/reference.txt");

pub(super) fn witness(line: &str) -> Result<Value> {
    let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
    let ["WITNESS", "6", level, age] = fields.as_slice() else {
        return Err("witness record");
    };
    let dbm = level.parse::<i32>().map_err(|_| "signal")?;
    let ms = age.parse::<u32>().map_err(|_| "age")?;
    if !(-127..0).contains(&dbm) || ms > 6000 {
        return Err("stale or invalid witness");
    }
    Ok(json!({"channel":6,"rssi_dbm":dbm,"age_ms":ms}))
}

fn reference(log: &str) -> Result<Value> {
    let (record, samples) = reference58(log).ok_or("passive counter record")?;
    let mut intervals = Vec::new();
    // Compare only live endpoints. The first snapshot predates listener enable.
    for pair in samples[1..].windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let mut changed = Vec::new();
        let mut ambiguous = Vec::new();
        for (i, name) in NAMES.iter().enumerate() {
            let (x, y) = (a[6 + i], b[6 + i]);
            if a[2] != b[2] || x >> 16 != x & 65535 || y >> 16 != y & 65535 {
                ambiguous.push(name);
            } else if x != y {
                changed.push(name);
            }
        }
        intervals.push(json!({"callback_bounds":[b[0]-a[1],b[1]-a[0]],"changed":changed,"ambiguous":ambiguous}));
    }
    Ok(
        json!({"vendor_library":true,"matched_callbacks":record.target[0],"interface_masks":record.buckets,
        "fcs_available":false,"counter_names":NAMES,"intervals":intervals,
        "snapshots":samples.map(|s|json!({"callbacks":&s[..2],"control":s[2],"power":s[3],
            "queue":s[4],"selector":s[5],"paired_reads":s[6..].iter().map(|v| [v&65535,v>>16]).collect::<Vec<_>>()})),
        "counters_target_specific":false}),
    )
}

pub(in crate::c6) fn verify58() -> Result<Value> {
    let trial = replay("hold6", "hold6", HOLD, 58)?.1;
    let matched = trial["matched_beacons"].as_u64().ok_or("beacon count")?;
    let host = include_str!("../../../../verification/v58/host-ap.txt")
        .lines()
        .map(witness)
        .collect::<Result<Vec<_>>>()?;
    let mut normal = include_str!("../../../../verification/v58/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../../verification/v58/s3-normal.txt").lines();
    if host.len() != 2
        || include_str!("../../../../verification/v58/s3-ap.txt")
            .lines()
            .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.58 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.58 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("board receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    Ok(json!({"pure_rust":trial,"target_beacon_verified":matched>0,
        "s3_vendor_ap_started":true,"host":host,"vendor_reference":reference(REFERENCE)?,
        "c6_normal":restored,"s3_normal_receipt":true,"live_access":false,
        "simultaneous_measurements_verified":false}))
}

#[test]
fn reject_mixed_controls() {
    for (a, b) in [
        ("10 14 14 10", "10 10 10 10"),
        ("97791 100", "97791 72"),
        ("13 201472 1028", "13 201471 1028"),
        ("201472 0 7500", "201472 1 7500"),
        ("201472 0 7500", "201472 0 7499"),
        ("34691 201472", "34691 0"),
        ("141 0 0 141 1 0 201472", "141 112 0 141 1 0 201472"),
        ("MATCH 1 0", "MATCH 1 1"),
    ] {
        let corrupt = HOLD.replacen(a, b, 1);
        assert_ne!(corrupt, HOLD);
        assert!(replay("hold6", "hold6", &corrupt, 58).is_err(), "{a}");
    }
}
#[test]
fn separate_evidence() {
    for (a, b) in [
        ("COUNT 2 3 3", "COUNT 2 4 3"),
        ("COUNT 2 3 3", "COUNT 2 0 3"),
        ("COUNT 3 15 15", "COUNT 3 16 16"),
        ("COUNT 1 1 1 2 15 29", "COUNT 1 1 1 2 15 0"),
        ("TARGET 6 15", "TARGET 6 16"),
        ("END REF58", "END REF50"),
    ] {
        assert!(reference(&REFERENCE.replacen(a, b, 1)).is_err(), "{a}");
    }
    let result = reference(&REFERENCE.replace("3538998", "3538999")).unwrap();
    assert_eq!(result["intervals"][0]["ambiguous"], json!(["mpdu"]));
    for invalid in [
        "WITNESS MISS",
        "WITNESS 6 -20 6001",
        "WITNESS 6 0 3",
        "WITNESS 5 -30 12",
    ] {
        assert!(witness(invalid).is_err());
    }
}
