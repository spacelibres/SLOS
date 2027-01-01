//! A static, masked comparison is not a live observation of the vendor path.
//! These masks never reach firmware and are not a register write interface.
use super::{Result, Value, hold, json, replay};
use slos_rt::c6_bbseq::{Audit, INPUTS, OBSERVED};

const FORWARD: &str = include_str!("../../../../verification/v65/c6-bbseq6.txt");
const REVERSE: &str = include_str!("../../../../verification/v65/c6-bbrev6.txt");
// At 600A0450, keep the ROM iq_corr_enable observations separate from
// reg_set_new. Calibration also touches the former. No live vendor sample.
const IQ_CORR: u32 = 0x6000_6000;
const REG_SET: u32 = 0x8000_8000;
const BOTH: u32 = IQ_CORR | REG_SET;
// Fields touched by fe_reg_init, reg_set_new, bb_reg_init_new, in BBIN order.
pub(super) const FIELDS: [(u32, u32); INPUTS] = [
    (4, 4),
    (0x0a40_0000, 0x0a00_0000),
    (BOTH, BOTH),
    (0x900, 0),
    (1 << 29, 0),
    (255, 4),
    (0x6000, 0x6000),
    (0x3f00, 0x1500),
];

fn delta(input: [u32; INPUTS]) -> [u32; INPUTS] {
    core::array::from_fn(|i| {
        let (mask, expected) = FIELDS[i];
        (input[i] ^ expected) & mask
    })
}

pub(super) fn describe(r: &Audit) -> Value {
    let g = &r.gate;
    let diff = [!r.before[2], !r.stopped[2]];
    json!({"edge":r.edge,"before_reset":g[0],"after_reset":g[1],"after_fe":g[2],
    "before":g[3],"middle":g[4],"armed":g[5],"live":&g[6..11],"stopped":g[11],
    "restored":g[12],"polls":g[13],"inputs":r.before,"tail_inputs":r.stopped,
    "armed_cfg_xor":(g[5]^OBSERVED)&OBSERVED,
    "input_xor":delta(r.before),"tail_xor":delta(r.stopped),
    "input_0450":{"iq_corr_enable_xor":diff.map(|x| x & IQ_CORR),
    "reg_set_new_xor":diff.map(|x| x & REG_SET)}})
}

fn observe(text: &str) -> Result<[Value; 2]> {
    let mut rows = text.lines();
    let mut pair = [Value::Null, Value::Null];
    for item in &mut pair {
        *item = match rows.next().ok_or("missing witness")? {
            "WITNESS ERROR 170" => json!({"error":170,"observed":false}),
            row => hold::witness(row)?,
        };
    }
    if rows.next().is_some() {
        return Err("extra witness");
    }
    Ok(pair)
}

pub(in crate::c6) fn verify() -> Result<Value> {
    let (_, a) = replay("bbseq6", "bbseq6", FORWARD, 65)?;
    let (_, b) = replay("bbrev6", "bbrev6", REVERSE, 65)?;
    let host = [
        observe(include_str!("../../../../verification/v65/host-bbseq6.txt"))?,
        observe(include_str!("../../../../verification/v65/host-bbrev6.txt"))?,
    ];
    let observed = host
        .iter()
        .flatten()
        .filter(|h| h["rssi_dbm"].is_number())
        .count();
    let mut normal = include_str!("../../../../verification/v65/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../../verification/v65/s3-normal.txt").lines();
    if include_str!("../../../../verification/v65/s3-ap.txt")
        .lines()
        .ne(["AP UP 6"])
        || normal.next() != Some("SLOS C6 0.0.65 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.65 gp=0 period=1000 rf=0 mode=normal")
        || !s3
            .next_back()
            .is_some_and(|l| l.starts_with("PASS 7 denied, recovery,"))
    {
        return Err("sequence receipts");
    }
    let (_, _, restored) = super::super::timing_count(normal, 32)?;
    let matched = a["matched_beacons"].as_u64().ok_or("forward match count")?
        + b["matched_beacons"].as_u64().ok_or("reverse match count")?;
    let mut equal = true;
    for i in 1..=2 {
        let left = &a["gate_sequence"][i];
        let right = &b["gate_sequence"][3 - i];
        if left["edge"] != right["edge"] {
            return Err("missing gate crossover");
        }
        equal &= left["inputs"] == right["inputs"] && left["tail_inputs"] == right["tail_inputs"];
    }
    Ok(
        json!({"bbseq6":a,"bbrev6":b,"c6_normal":restored,"host":host,"verified_host_observations":observed,
        "input_addresses":["600A0414","600A044C","600A0450","600A0468","600A046C","600A08F8","600A7400","600A7428"],
        "paired_inputs_equal":equal,"static_reference_only":true,"vendor_live_readback":false,
        "target_beacon_verified":matched>0,"live_access":false,"rf_lock":"unknown","c6_vendor_library":false}),
    )
}

#[test]
fn distinguish_iq_and_reg_set_fields_at_both_boundaries() {
    let mut sample = Audit {
        edge: false,
        gate: [0; 14],
        before: [0; INPUTS],
        stopped: [0; INPUTS],
    };
    sample.before[2] = IQ_CORR | 1;
    sample.stopped[2] = REG_SET | 1;
    let v = describe(&sample);
    assert_eq!(v["input_0450"]["iq_corr_enable_xor"], json!([0, IQ_CORR]));
    assert_eq!(v["input_0450"]["reg_set_new_xor"], json!([REG_SET, 0]));
}

#[test]
fn offline_masks_ignore_untouched_bits() {
    let targets = FIELDS.map(|p| p.1);
    assert_eq!(delta(targets), [0; INPUTS]);
    for i in 0..INPUTS {
        let mut words = targets;
        words[i] ^= u32::MAX;
        assert_eq!(delta(words)[i], FIELDS[i].0);
    }
}

#[test]
fn require_order_reset_and_complete_observations() {
    for (from, to) in [
        ("BBSEQ 2 0 0 2 2 0", "BBSEQ 2 0 0 2 2 2"),
        ("BBIN 1", "BBIN 2"),
        ("BBGATE 0 0 256", "BBGATE 0 0 0"),
        ("BBGATE 1 0 0 0 14 14 2", "BBGATE 1 0 0 0 14 14 2050"),
        ("MATCH 1 0", "MATCH 1 1"),
    ] {
        let bad = FORWARD.replacen(from, to, 1);
        assert_ne!(bad, FORWARD);
        assert!(replay("bbseq6", "bbseq6", &bad, 65).is_err());
    }
    assert!(observe("WITNESS ERROR 170").is_err());
    assert!(observe("WITNESS ERROR 170\nWITNESS 6 -20 6001").is_err());
}
