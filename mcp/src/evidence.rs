//! Recompute aggregated trial counters from immutable, redacted fixtures.
use crate::tools::Result;
use serde_json::{Value, json};
use slos_ipc::delivery::{CAPACITY, PAIRS, RATE_FRAMES, START, STRIDE};
const NORMAL: &[&str] = &[
    include_str!("../../verification/v19/rate.txt"),
    include_str!("../../verification/v19/rate2.txt"),
    include_str!("../../verification/v19/rate3.txt"),
];
const PRESSURE: &[&str] = &[
    include_str!("../../verification/v19/rate-pressure.txt"),
    include_str!("../../verification/v19/rate-pressure2.txt"),
    include_str!("../../verification/v19/rate-pressure3.txt"),
];
const CLOSED: &str = include_str!("../../verification/v19/rate-closed.txt");

const CURRENT: &str = include_str!("../../verification/v26/rate.txt");
const PAUSED: &str = include_str!("../../verification/v26/rate-pressure.txt");
const TAGGED: &str = include_str!("../../verification/v26/s3-long.txt");

fn tickets(log: &str) -> Result<Value> {
    let mut rows = log.lines();
    if rows.next() != Some("SLOS 2 0.0.26 gp=0 period=1000 rf=0 mode=normal") {
        return Err("tagged header");
    }
    let mut fields=rows.next().and_then(|s|s.strip_prefix("FLOW tagged=34816 groups=2048 sent=34816 ack=34816 peak=136 pauses=64 pause_ms=320 ")).ok_or("ticket totals")?.split_ascii_whitespace();
    let mut read = |prefix: &str| fields.next()?.strip_prefix(prefix)?.parse::<u64>().ok();
    let elapsed = read("elapsed_us=").ok_or("duration")?;
    let irq = read("irq=").ok_or("IRQ")?;
    let feeds = read("feeds=").ok_or("feeds")?;
    if !(20480000..=300000000).contains(&elapsed)
        || irq < 19200
        || feeds == 0
        || feeds > irq
        || fields.next() != Some("rf=0")
        || fields.next().is_some()
        || rows.next().is_some()
    {
        return Err("ticket liveness");
    }
    Ok(
        json!({"tagged":34816,"peak_outstanding":136,"pauses":64,"elapsed_us":elapsed,"irq":irq,"feeds":feeds}),
    )
}

fn report(log: &str, pressure: bool) -> Result<Value> {
    check(log, pressure, false)
}
fn check(log: &str, pressure: bool, current: bool) -> Result<Value> {
    let header = if current {
        "SLOS 2 0.0.26 gp=0 period=1000 rf=0 mode=rate"
    } else {
        "SLOS 2 0.0.19 gp=0 period=1000 rf=0 mode=rate"
    };
    let schedule = [
        (256, 65),
        (1536, 41),
        (3072, 89),
        (3328, 57),
        (3584, 49),
        (3840, 65),
    ];
    let pauses = &schedule[..if current { 6 } else { 3 }];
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
    if log.lines().next() != Some(header)
        || line("PASS ")?.is_empty()
        || run[..2] != [16384, 16382]
        || run[6..] != [0, 0, 1, 16384, 31]
        || !(16384 * 9600..=16384 * 11000).contains(&run[2])
        || !(16384 * 580..=16384 * 812).contains(&run[3])
        || run[2].abs_diff(run[3] * 16) > 128
        || run[4] != run[2] / 16384
        || run[5] != run[2] % 16384
        || !(580..=812).contains(&timing[9])
        || !(timing[9]..=812).contains(&timing[10])
        || !(16384 * timing[9]..=16384 * timing[10]).contains(&run[3])
        || !(1..800).contains(&timing[0])
        || !(1..16384).contains(&timing[1])
        || !(1..timing[10]).contains(&timing[2])
        || !(1..=16384).contains(&timing[3])
        || timing[4..9] != [16383, 0, 0, 0, 0]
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
        || board.abs_diff((u64::from(RATE_FRAMES) - 1) * 2048) > 750
        || host.abs_diff(board) > 100_000
        || rate != (frames - 1) * PAIRS as u64 * 1_000_000 / host
    {
        return Err("inconsistent delivery");
    }
    let mut episodes = Vec::new();
    let mut missing = 0;
    for row in log.lines().filter_map(|s| s.strip_prefix("GAP ")) {
        let &(target, ms) = pauses.get(episodes.len()).ok_or("unexpected pause")?;
        let first = field(row, "first")?;
        let resume = field(row, "resumed")?;
        if field(row, "after")? != target
            || field(row, "pause_ms")? != ms
            || first != target + missing + CAPACITY as u64 + 1
            || resume <= first
            || resume != field(row, "last")? + 1
            || resume > u64::from(RATE_FRAMES) - 128
            || (resume - first) * PAIRS as u64 != field(row, "lost_pairs")?
        {
            return Err("invalid pause");
        }
        missing += resume - first;
        episodes.push(json!({"after_received":target,"pause_ms":ms,"first":first,"last":resume-1,"resumed":resume}));
    }
    if missing * PAIRS as u64 != dropped {
        return Err("loss total");
    }
    if pressure {
        if high != CAPACITY as u64
            || dropped == 0
            || start != 257 + high
            || resumed != last + 1
            || resumed <= start
            || resumed >= u64::from(RATE_FRAMES) - 128
            || episodes.len() != pauses.len()
            || episodes[pauses.len() - 1]["resumed"] != resumed
            || v("blocked_steps")? == 0
        {
            return Err("invalid recovery");
        }
    } else if [start, last, resumed, dropped] != [0; 4] {
        return Err("unexpected loss");
    }
    Ok(
        json!({"trial":if pressure{"pressure"}else{"normal"},"processed_pairs":run[2],"selected":selected,
        "episodes":episodes,"received":delivered,"lost":dropped,"first_drop":start,"last_drop":last,"resumed":resumed,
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
        json!({"source":"embedded verification/v19","trials":rows,"closed_unsolicited_bytes":0,
        "rf_verified":false,"verified":"aggregate counters only",
        "s3_v26":{"source":"embedded verification/v26","trials":[check(CURRENT,false,true)?,check(PAUSED,true,true)?],"console":tickets(TAGGED)?,"rf_verified":false}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extended_recoveries() {
        assert!(check(&PAUSED.replace("after=3840", "after=3856"), true, true).is_err());
        assert!(check(PRESSURE[0], true, true).is_err());
        for key in [
            "ack=34816",
            "peak=136",
            "pauses=64",
            "feeds=",
            "elapsed_us=",
            "rf=0",
        ] {
            assert!(tickets(&TAGGED.replace(key, "missing")).is_err());
        }
    }
    #[test]
    fn reject_bad_accounting() {
        verify().unwrap();
        // Corrupt both copies identically. Equality alone is insufficient.
        let row = NORMAL[0]
            .lines()
            .find(|s| s.starts_with("RGLONGTIME "))
            .unwrap();
        for (index, wrong) in [
            (1, "801"),
            (2, "16384"),
            (3, "812"),
            (4, "0"),
            (10, "579"),
            (11, "900"),
        ] {
            let mut fields: Vec<_> = row.split_whitespace().collect();
            fields[index] = wrong;
            assert!(report(&NORMAL[0].replace(row, &fields.join(" ")), false).is_err());
        }
        for (key, value) in [
            ("selected", "0"),
            ("frames", "4294967295"),
            ("dropped", "0"),
            ("stride", "1"),
            ("last_drop", "1"),
            ("after", "257"),
            ("lost_pairs", "0"),
            ("pause_ms", "33"),
            ("resumed", "1"),
            ("host_us", "0"),
            ("rf", "1"),
        ] {
            let corrupt =
                PRESSURE[0].replacen(&format!("{key}="), &format!("{key}={value} ignored="), 1);
            assert!(report(&corrupt, true).is_err(), "{key}");
        }
    }
}
