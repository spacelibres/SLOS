//! Replay anonymized observations. These checks never open a socket or serial port.
use super::{Result, Value, json, timing_count};

const BOARD: &str = include_str!("../../../verification/v80/board.txt");
const API: &str = include_str!("../../../verification/v80/api.txt");
const WEB: &str = include_str!("../../../verification/v80/viewer.txt");
type Lines<'a> = std::str::Lines<'a>;

fn expect(lines: &mut Lines<'_>, row: &str) -> Result<()> {
    if lines.next() != Some(row) {
        return Err("direct event order");
    }
    Ok(())
}
fn numbers<const N: usize>(line: &str) -> Result<[u32; N]> {
    let mut fields = line.split_ascii_whitespace();
    let mut out = [0; N];
    for n in &mut out {
        *n = fields
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or("direct number")?
    }
    if fields.next().is_some() {
        return Err("extra direct field");
    }
    Ok(out)
}
fn row<const N: usize>(lines: &mut Lines<'_>, tag: &str) -> Result<[u32; N]> {
    numbers(
        lines
            .next()
            .and_then(|s| s.strip_prefix(tag))
            .ok_or("direct row")?,
    )
}
fn association(lines: &mut Lines<'_>, reg: &str) -> Result<i8> {
    let dbm = lines
        .next()
        .and_then(|s| s.strip_prefix("SCAN 6 "))
        .and_then(|s| s.parse::<i8>().ok())
        .filter(|x| *x < 0)
        .ok_or("direct scan")?;
    expect(lines, "WPA2 6")?;
    expect(lines, "DHCP 4")?;
    expect(lines, reg)?;
    Ok(dbm)
}

fn checkpoints(api: &str, web: &str, peak: u32, total: u32) -> Result<u32> {
    let mut viewer = web.lines();
    let (mut blocks, mut polls, mut checks, mut time, mut previous_peak, mut epoch) =
        (0, 0, 0, 0, 0, 0);
    let mut states = Vec::new();
    let mut backlog_observed = false;
    let mut drained = [false; 2];
    let mut outages = Vec::new();
    for line in api.lines() {
        let (state, rest) = line
            .strip_prefix("API ")
            .and_then(|s| s.split_once(' '))
            .ok_or("direct API")?;
        let [b, r, p, h, c, t] = numbers(rest)?;
        let (status, rest) = viewer
            .next()
            .and_then(|s| s.strip_prefix("WEB "))
            .and_then(|s| s.split_once(' '))
            .ok_or("direct viewer")?;
        let [count, beats, reg, queue, max] = numbers(rest)?;
        if state != status
            || b < blocks
            || count < b
            || count > 2048
            || h == 0
            || h < polls
            || beats < h
            || beats > total
            || r != reg
            || r < epoch
            || !matches!((r, b), (1, 0..=256) | (2, 256..=2048))
            || h < b
            || beats < count
            || p < previous_peak
            || max < p
            || max > peak
            || queue > max
            || c <= checks
            || t <= time
        {
            return Err("direct checkpoint counters");
        }
        if states.last() != Some(&state) {
            states.push(state)
        }
        match state {
            "DOWN" if b == count && r == 1 && queue == 0 && matches!(b, 64 | 256) => {
                outages.push(b)
            }
            "UP" => {
                // The host can empty the FIFO between HTTP observations.
                // The peak still has to rise after the pause, and the queue
                // must return to zero in both association epochs.
                if outages.last() == Some(&64) && r == 1 && b > 64 && p > previous_peak && p >= 18 {
                    backlog_observed = true;
                }
                if backlog_observed && queue == 0 && b > if r == 1 { 64 } else { 256 } {
                    drained[(r - 1) as usize] = true;
                }
            }
            "DONE" if b == 2048 && queue == 0 && beats == total && max == peak => {}
            _ => return Err("direct checkpoint state"),
        }
        (blocks, polls, checks, time, previous_peak, epoch) = (count, beats, c, t, max, reg);
    }
    if viewer.next().is_some()
        || !((states == ["UP", "DOWN", "UP", "DONE"] && outages == [64])
            || (states == ["UP", "DOWN", "UP", "DOWN", "UP", "DONE"] && outages == [64, 256]))
        || drained != [true, true]
        || time < 650000
        || epoch != 2
    {
        return Err("direct missing recovery");
    }
    Ok(checks)
}

fn trial(board: &str, api: &str, web: &str) -> Result<Value> {
    let mut lines = board.lines();
    let initial = association(&mut lines, "REGISTER 0 1")?;
    expect(&mut lines, "PAUSE 64")?;
    let (mut polls, mut peak, mut ms) = (0, 0, 0);
    let mut resumed = None;
    for expected in (128..=2048).step_by(128).chain([2048]) {
        let [b, h, p, t] = row(&mut lines, "LIVE ")?;
        if b != expected || h <= polls || h < b || p < peak || !(2..=33).contains(&p) || t <= ms {
            return Err("direct live sequence");
        }
        (polls, peak, ms) = (h, p, t);
        if b == 128 {
            expect(&mut lines, "DEFER 128")?
        }
        if b == 256 {
            expect(&mut lines, "OFFLINE 256 73")?;
            resumed = Some(association(&mut lines, "REGISTER 256 2")?);
        }
    }
    let [rejected, timeouts] = row(&mut lines, "POLL ")?;
    let [shortest, longest, span] = row(&mut lines, "EDGES ")?;
    let [samples, adc_us, slow] = row(&mut lines, "TIMER ")?;
    let [delivered, regs, observed, fault] = row(&mut lines, "DIRECT ")?;
    if shortest < 9500
        || longest > 10500
        || span.abs_diff(655_350_000) > 66_035
        || shortest > longest
        || rejected == 0
        || ms < 650000
        || samples != 65536
        || slow > samples
        || (adc_us >= 500) != (slow > 0)
        || delivered != 2048
        || regs != 2
        || observed != peak
        || fault != 1
        || lines.ne(["END ST80"])
    {
        return Err("direct completion");
    }
    let checks = checkpoints(api, web, peak, polls)?;
    Ok(
        json!({"live_access":false,"vendor_library":true,"rf_iq_verified":false,"s3_gateway":false,
        "committed_blocks":delivered,"adc_samples":samples,"period_us":10000,"adc_peak_us":adc_us,
        "adc_at_least_500_us":slow,"edge_range_us":[shortest,longest],"edge_span_us":span,"rssi_dbm":[initial,resumed],"registrations":regs,
        "peak_backlog":peak,"resumed_at":256,"heartbeats":polls,"elapsed_ms":ms,
        "rejected_datagrams":rejected,"poll_timeouts":timeouts,"http_checks_at_checkpoint":checks}),
    )
}
pub(super) fn verify() -> Result<Value> {
    let mut result = trial(BOARD, API, WEB)?;
    let mut normal = include_str!("../../../verification/v80/c6-normal.txt").lines();
    expect(&mut normal, "SLOS C6 0.0.80 normal 1000 rf=0")?;
    timing_count(normal, 32)?;
    if include_str!("../../../verification/v80/restore.txt")
        .lines()
        .ne([
            "1 C6 4194304 IDENTICAL",
            "2 C6 4194304 IDENTICAL",
            "3 C6 4194304 IDENTICAL",
            "4 C6 4194304 IDENTICAL",
            "5 C6 4194304 IDENTICAL",
        ])
    {
        return Err("direct restoration records");
    }
    result["restore_receipts"] = json!(true);
    Ok(result)
}

#[test]
fn require_receipts_and_ordered_fault_recovery() {
    for incomplete in [
        include_str!("../../../verification/v80/first-board.txt"),
        include_str!("../../../verification/v80/second-board.txt"),
        include_str!("../../../verification/v80/third-board.txt"),
        include_str!("../../../verification/v80/fourth-board.txt"),
    ] {
        assert!(trial(incomplete, API, WEB).is_err());
    }
    for (old, new) in [
        ("REGISTER 256 2", "REGISTER 255 2"),
        ("OFFLINE 256 73", "OFFLINE 256 1"),
        ("DEFER 128", ""),
        ("LIVE 512", "LIVE 513"),
        ("TIMER 65536", "TIMER 65535"),
        ("EDGES ", "BAD EDGES "),
        ("END ST80", ""),
    ] {
        assert!(trial(&BOARD.replace(old, new), API, WEB).is_err())
    }
    assert!(
        trial(
            BOARD,
            &API.replace("DOWN", "UP"),
            &WEB.replace("DOWN", "UP")
        )
        .is_err()
    );
    assert!(trial(BOARD, API, &WEB.replace("WEB DONE", "WEB UP")).is_err());
    assert!(trial(BOARD, API, &format!("{WEB}\nWEB UP 1 1 1 0 1")).is_err());
}
