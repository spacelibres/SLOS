//! Recompute aggregated trial counters from immutable, redacted fixtures.
use crate::tools::Result;
use serde_json::{Value, json};
use slos_ipc::delivery::{CAPACITY, PAIRS, RATE_FRAMES, START, STRIDE};
const NORMAL: &[&str] = &[
    include_str!("../../verification/v18/rate.txt"),
    include_str!("../../verification/v18/rate2.txt"),
    include_str!("../../verification/v18/rate3.txt"),
];
const PRESSURE: &[&str] = &[
    include_str!("../../verification/v18/rate-pressure.txt"),
    include_str!("../../verification/v18/rate-pressure2.txt"),
    include_str!("../../verification/v18/rate-pressure3.txt"),
];
const CLOSED: &str = include_str!("../../verification/v18/rate-closed.txt");

fn report(log: &str, pressure: bool) -> Result<Value> {
    let line = |key: &str| {
        let mut rows = log.lines().filter_map(|s| s.strip_prefix(key));
        let row = rows.next().ok_or("missing row")?;
        if rows.next().is_some() {
            return Err("duplicate row");
        }
        Ok(row)
    };
    let register = |key: &str| -> Result<[u64; 11]> {
        let mut rows = log.lines().filter_map(|s| s.strip_prefix(key));
        let row = rows.next().ok_or("missing audit")?;
        if rows.next() != Some(row) || rows.next().is_some() {
            return Err("unstable audit");
        }
        let mut values = row.split_whitespace();
        let mut out = [0; 11];
        for v in &mut out {
            *v = values
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("audit format")?;
        }
        if values.next().is_some() {
            return Err("audit size");
        }
        Ok(out)
    };
    let filter = line("FILTER ")?;
    let delivery = line("DELIVERY ")?;
    let field = |row: &str, key: &str| -> Result<u64> {
        let mut fields = row
            .split_whitespace()
            .filter_map(|s| s.split_once('='))
            .filter(|(k, _)| *k == key);
        let value = fields
            .next()
            .and_then(|(_, s)| s.parse::<u32>().ok())
            .ok_or("invalid counter")?;
        if fields.next().is_some() {
            return Err("duplicate counter");
        }
        Ok(u64::from(value))
    };
    let v = |key: &str| field(delivery, key);
    let run = register("RGLONG ")?;
    let timing = register("RGLONGTIME ")?;
    let selected = u64::from(RATE_FRAMES) * PAIRS as u64;
    let frames = v("frames")?;
    let dropped = v("dropped")?;
    let delivered = v("delivered")?;
    let host = v("host_us")?;
    let board = v("board_us")?;
    let rate = v("pairs_per_s")?;
    let high = v("high")?;
    let start = v("first_drop")?;
    let last = v("last_drop")?;
    let resumed = v("resumed")?;
    if !log.starts_with("SLOS 2 0.0.18 gp=0 period=1000 rf=0 mode=rate")
        || line("PASS ")?.is_empty()
        || run[..2] != [4096, 4094]
        || run[6..] != [0, 0, 1, 4096, 7]
        || !(4096 * 9600..=4096 * 11000).contains(&run[2])
        || !(4096 * 580..=4096 * 812).contains(&run[3])
        || run[2].abs_diff(run[3] * 16) > 128
        || timing[0] == 0
        || timing[2] == 0
        || timing[4..9] != [4095, 0, 0, 0, 0]
        || field(filter, "stride")? != u64::from(STRIDE)
        || field(filter, "first")? != u64::from(START)
        || field(filter, "last")? != u64::from(START) + (selected - 1) * u64::from(STRIDE)
        || field(filter, "q")? != 5
        || field(filter, "rf")? != 0
        || field(filter, "generated")? != run[2] / u64::from(STRIDE) - 3
        || v("rf")? != 0
        || v("processed")? != run[2]
        || v("selected")? != selected
        || delivered + dropped != selected
        || v("capacity")? != CAPACITY as u64
        || !(1..=CAPACITY as u64).contains(&high)
        || frames < 2
        || frames * PAIRS as u64 != delivered
        || v("i_changes")? == 0
        || v("q_changes")? == 0
        || board.abs_diff(863 * 2048) > 750
        || host.abs_diff(board) > 100_000
        || rate != (frames - 1) * PAIRS as u64 * 1_000_000 / host
    {
        return Err("inconsistent delivery");
    }
    if pressure {
        if high != CAPACITY as u64
            || dropped == 0
            || start != 257 + high
            || resumed != last + 1
            || resumed <= start
            || resumed >= u64::from(RATE_FRAMES) - 128
            || (resumed - start) * PAIRS as u64 != dropped
            || v("blocked_steps")? == 0
        {
            return Err("invalid recovery");
        }
    } else if [start, last, resumed, dropped] != [0; 4] {
        return Err("unexpected loss");
    }
    Ok(
        json!({"trial":if pressure{"pressure"}else{"normal"},"processed_pairs":run[2],"selected":selected,
        "received":delivered,"lost":dropped,"first_drop":start,"last_drop":last,"resumed":resumed,
        "host_us":host,"pairs_per_s":rate,"peak_us":timing[2],"min_slack_us":timing[0]}),
    )
}

pub fn verify() -> Result<Value> {
    if !CLOSED
        .lines()
        .any(|s| s == "CLOSED subscribed=0 unsolicited_bytes=0")
        || CLOSED.contains("DELIVERY ")
        || !CLOSED.lines().any(|s| s.starts_with("PASS "))
    {
        return Err("closed trial");
    }
    let mut rows = Vec::new();
    for (group, pressure) in [(NORMAL, false), (PRESSURE, true)] {
        for log in group {
            rows.push(report(log, pressure)?);
        }
    }
    Ok(
        json!({"source":"embedded verification/v18","trials":rows,"closed_unsolicited_bytes":0,
        "rf_verified":false,"verified":"aggregate counters only"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_bad_accounting() {
        verify().unwrap();
        for (key, value) in [
            ("selected", "0"),
            ("frames", "4294967295"),
            ("dropped", "0"),
            ("stride", "1"),
            ("last_drop", "1"),
            ("host_us", "0"),
            ("rf", "1"),
        ] {
            let corrupt =
                PRESSURE[0].replacen(&format!("{key}="), &format!("{key}={value} ignored="), 1);
            assert!(report(&corrupt, true).is_err(), "{key}");
        }
    }
}
