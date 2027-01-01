//! Read-only comparisons of separate runs. Compare all samples on both
//! sides and never treat a differing field as a required register write.
use super::{Result, Value, hold, json, replay};
use slos_rt::{c6_analog::Pair, c6_queue::reference61};

const LOG: &str = include_str!("../../../../verification/v61/c6-analog6.txt");
const REFERENCE: &str = include_str!("../../../../verification/v61/reference.txt");

pub(super) fn ranges(pairs: &[Pair]) -> Result<Value> {
    let mut lo = [u32::MAX; 10];
    let mut hi = [0; 10];
    if pairs.is_empty() {
        return Err("missing observations");
    }
    for r in pairs.iter().flat_map(|pair| pair.as_chunks::<4>().0) {
        let fields = [
            r[0] & 65535,
            r[0] >> 16,
            r[1] & 15,
            (r[1] >> 4) & 255,
            (r[1] >> 12) & 1,
            r[1] >> 13,
            r[2],
            r[3] & 255,
            (r[3] >> 8) & 255,
            r[3] >> 16,
        ];
        for (i, x) in fields.into_iter().enumerate() {
            lo[i] = lo[i].min(x);
            hi[i] = hi[i].max(x);
        }
    }
    let mut out = json!({});
    for (i, name) in [
        "frequency_config",
        "wait_bit",
        "rf_power",
        "fe_control",
        "adc_selection",
        "wifi_gate",
        "selector",
        "cca_byte",
        "fe_gain_field",
        "gain_index",
    ]
    .into_iter()
    .enumerate()
    {
        out[name] = json!([lo[i], hi[i]]);
    }
    Ok(out)
}

pub(in crate::c6) fn verify() -> Result<Value> {
    let (_, trial) = replay("analog6", "analog6", LOG, 61)?;
    let (rx, counts, reference) = reference61(REFERENCE).ok_or("analog reference")?;
    if rx.target[0] == 0
        || counts[3][0] <= counts[1][1]
        || rx.checks[2..4]
            .iter()
            .any(|c| c[1..3] != [124927, 0] || c[4] != u32::from_le_bytes(slos_rt::c6_bank::LIMITS))
    {
        return Err("missing positive reference or clock mismatch");
    }
    let witness = include_str!("../../../../verification/v61/host-ap.txt")
        .lines()
        .map(hold::witness)
        .collect::<Result<Vec<_>>>()?;
    let mut normal = include_str!("../../../../verification/v61/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../../verification/v61/s3-normal.txt").lines();
    if witness.len() != 2
        || include_str!("../../../../verification/v61/s3-ap.txt")
            .lines()
            .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.61 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.61 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("analog test receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    let matched = trial["matched_beacons"].as_u64().ok_or("target count")?;
    Ok(json!({
        "pure":trial,"target_beacon_verified":matched>0,"host":witness,"c6_normal":restored,
        "separate_reference":{"before_listener":ranges(&reference[..1])?,
            "active":ranges(&reference[1..])?,"callbacks":rx.target[0],
            "callback_bounds":counts.map(|r|[r[0],r[1]]),"raw_fcs":false,"vendor_library":true},
        "measured_lo_hz":Value::Null,"lock":"unknown","live_access":false
    }))
}

#[test]
fn ranges_include_both_reads() {
    assert!(ranges(&[]).is_err());
    let r = ranges(&[[0, 0, 3, 1, 65536, 0, 1, 191], [0, 0, 6, 0, 0, 0, 7, 127]]).unwrap();
    assert_eq!(r["wait_bit"], json!([0, 1]));
    assert_eq!(r["selector"], json!([1, 7]));
    assert_eq!(r["cca_byte"], json!([0, 191]));
}
