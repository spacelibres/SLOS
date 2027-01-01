//! Cross-check the startup and stopped-bus reads against the corresponding
//! synthesizer evidence. A post-reset value cannot stand in for a live one.
use super::{Result, Value, hold, json, replay};
use slos_rt::{
    c6_queue::reference61,
    c6_rfpath::{self, Sample},
};

const PURE: &str = include_str!("../../../../verification/v64/c6-rfpath6.txt");
const REF: &str = include_str!("../../../../verification/v64/reference.txt");
const PRE: &str = include_str!("../../../../verification/v64/before.txt");
const CONTROL: &str = include_str!("../../../../verification/v64/after-pure.txt");
const POST: &str = include_str!("../../../../verification/v64/after-ref.txt");

pub(super) fn describe(s: Sample) -> Value {
    json!({"controls":s.controls,"selected":s.selected(),"coarse":s.coarse,
           "table3":s.table3,"bbpll4":s.bbpll4,"status":s.status})
}

pub(super) fn capture(lines: &mut std::str::Lines<'_>, log: &str) -> Result<[Sample; 5]> {
    let mut records = Vec::new();
    for i in 0..5 {
        let s = c6_rfpath::verify(lines.next().ok_or("missing RF row")?, i)
            .ok_or("unstable control bytes")?;
        records.push(s);
    }
    let records: [Sample; 5] = records.try_into().map_err(|_| "RF rows")?;
    if !c6_rfpath::check(records) {
        return Err("changed controls");
    }
    // SYN and COARSE have their own full checks in replay. Match the overlapping
    // stable control fields, not the analog comparator sampled at a different time.
    for (n, s) in records[1..].iter().enumerate() {
        let win = n / 2 + 1;
        let syn = log
            .lines()
            .find(|l| l.starts_with(&format!("SYN {win} ")))
            .ok_or("no SYN")?;
        let mut fields = syn.split_ascii_whitespace().skip(2 + 5 * (n % 2 + 1));
        let a = fields
            .next()
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or("SYN head")?;
        let b = fields
            .nth(3)
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or("SYN config")?;
        let pair = u32::from(u16::from_le_bytes(s.coarse));
        let word = pair | (pair << 16);
        let coarse = format!("COARSE {win} {word} {word} {word} {word}");
        if a as u8 != s.bbpll4
            || (a >> 16) as u8 != s.controls[0]
            || (b >> 8) as u8 != s.controls[3]
            || (b >> 16) as u8 != s.controls[4]
            || !log.lines().any(|r| r == coarse)
        {
            return Err("SYN cross-check");
        }
    }
    Ok(records)
}

fn retained(log: &str) -> Result<Sample> {
    let mut rows = log.lines();
    if rows.next() != Some("SLOS C6 0.0.64 retained rf=0") {
        return Err("retained version");
    }
    let s = c6_rfpath::verify(rows.next().ok_or("retained row")?, 0).ok_or("retained controls")?;
    if rows.next().is_some() {
        return Err("unexpected retained row");
    }
    Ok(s)
}

/// Conditional inverse of the first filter coefficient for the REF61
/// initialization parameters only. No access to the actual RC measurement.
fn compatible_rc(pair: [u8; 2]) -> Vec<u8> {
    (0..64u8)
        .filter(|&raw| {
            let numerator = 820 * (u32::from(raw.min(40)) + 56);
            let code = (numerator / 3744).saturating_sub(8).min(30);
            pair == [code as u8; 2]
        })
        .collect()
}

#[test]
fn filter_bounds_and_non_unique_readback() {
    assert_eq!(compatible_rc([10; 2]), vec![27, 28, 29, 30]);
    assert!(compatible_rc([10, 11]).is_empty());
    assert!(compatible_rc([30; 2]).is_empty());
    let all: Vec<_> = (0..=30).flat_map(|v| compatible_rc([v; 2])).collect();
    assert_eq!(all, (0..64).collect::<Vec<u8>>());
    assert_eq!(compatible_rc([13; 2]).last(), Some(&63));
}

pub(in crate::c6) fn verify() -> Result<Value> {
    let (_, trial) = replay("rfpath6", "rfpath6", PURE, 64)?;
    let (r, counts, _) = reference61(REF).ok_or("invalid independent reference")?;
    let pre = retained(PRE)?;
    let control = retained(CONTROL)?;
    let post = retained(POST)?;
    if pre != control
        || describe(pre) != trial["rf_path"][0]
        || r.target[0] == 0
        || counts[3][0] <= counts[1][1]
    {
        return Err("missing matched startup or positive reference");
    }
    let mut normal = include_str!("../../../../verification/v64/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../../verification/v64/s3-normal.txt").lines();
    let host = include_str!("../../../../verification/v64/host-ap.txt")
        .lines()
        .map(hold::witness)
        .collect::<Result<Vec<_>>>()?;
    if host.len() != 2
        || include_str!("../../../../verification/v64/s3-ap.txt")
            .lines()
            .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.64 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.64 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("RF trial receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    let matched = trial["matched_beacons"].as_u64().ok_or("beacon total")?;
    let changed: [u8; 8] = core::array::from_fn(|i| post.controls[i] ^ pre.controls[i]);
    Ok(
        json!({"pure":trial,"host":host,"c6_normal":restored,"target_beacon_verified":matched>0,
    "order":["62.0","62.3","62.16","63.1","63.2","67.2","67.24","67.25"],
    "before":describe(pre),"after_pure":describe(control),"after_reference":describe(post),
    "xor":changed,"simultaneous":false,"reference_live_analog":false,
    "filter_model":{"compatible_rc_if_fresh":compatible_rc([post.controls[6],post.controls[7]]),
        "measured_rc":Value::Null,"fresh_calibration_proven":false},
    "bb_gate_bit28_observed":false,
    "separate_reference":{"callbacks":r.target[0],"vendor_library":true,"raw_fcs":false},
    "rf_lock":"unknown","live_access":false}),
    )
}

#[test]
fn reject_other_phase_and_consistent_but_wrong_coarse_pair() {
    let bad = PURE
        .replace("4093646848", "4093646849")
        .replace("4093908992", "4093908993");
    assert_ne!(bad, PURE);
    assert!(replay("rfpath6", "rfpath6", &bad, 64).is_err());
    assert!(
        replay(
            "rfpath6",
            "rfpath6",
            &PURE.replace("RFPATH 3", "RFPATH 4"),
            64
        )
        .is_err()
    );
    assert!(retained(PURE).is_err());
    assert!(retained(&format!("{POST}\n{PRE}")).is_err());
}
