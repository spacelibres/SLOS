//! Validate the recorded fault trial on the two boards and the native companion.
use super::{Result, Value, json, timing_count};
const AP: &str = include_str!("../../../verification/v79/ap.txt");
const STA: &str = include_str!("../../../verification/v79/sta.txt");
const HTTP: &str = include_str!("../../../verification/v79/http.txt");

fn associations(lines: &mut std::str::Lines<'_>, cursor: &str) -> Result<i8> {
    let dbm = lines
        .next()
        .and_then(|s| s.strip_prefix("SCAN 6 1 "))
        .and_then(|s| s.parse::<i8>().ok())
        .filter(|r| *r < 0)
        .ok_or("station scan")?;
    if lines.next() != Some("WPA2 6 1")
        || lines.next() != Some("DHCP 4 24 1")
        || lines.next() != Some(cursor)
    {
        return Err("station lease or registration");
    }
    Ok(dbm)
}
fn count(line: Option<&str>, prefix: &str) -> Result<u32> {
    line.and_then(|s| s.strip_prefix(prefix))
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&n| n > 0)
        .ok_or("missing retransmission evidence")
}
fn trial(ap: &str, sta: &str, http: &str) -> Result<Value> {
    let mut client = sta.lines();
    let initial = associations(&mut client, "REGISTER 0")?;
    if client.next() != Some("OFFLINE 64 65") {
        return Err("disconnect not observed");
    }
    let resumed = associations(&mut client, "REGISTER 64")?;
    let sent = count(client.next(), "UPLOAD 1024 32768 2 ")?;
    let mut server = ap.lines();
    if server.next() != Some("AP UP 6")
        || server.next() != Some("REGISTER 0")
        || server.next() != Some("REGISTER 64")
    {
        return Err("missing companion registration");
    }
    let duplicates = count(server.next(), "STORED 1024 2 ")?;
    if client.ne(["END ST79"]) || server.ne(["END AP79"]) || duplicates > sent {
        return Err("station completion");
    }
    let (mut blocks, mut regs, mut checks, mut elapsed) = (0, 0, 0, 0);
    for line in http.lines() {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let ["HTTP", b, r, c, t] = fields.as_slice() else {
            return Err("station HTTP row");
        };
        let number = |s: &str| s.parse::<u32>().map_err(|_| "station HTTP count");
        let (b, r, c, t) = (number(b)?, number(r)?, number(c)?, number(t)?);
        if b < blocks
            || b == 0
            || b > 1024
            || c <= checks
            || t <= elapsed
            || r < regs
            || !matches!(r, 1 | 2)
            || (regs == 0 && r != 1)
            || (r == 1 && b > 64)
            || (r == 2 && b < 64)
        {
            return Err("station HTTP progress");
        }
        (blocks, regs, checks, elapsed) = (b, r, c, t);
    }
    if regs != 2 || blocks < 960 || elapsed < 300_000 {
        return Err("short station observation");
    }
    Ok(
        json!({"vendor_library":true,"live_access":false,"rf_iq_verified":false,
        "tcp_registrations":2,"disconnect_at":64,"resumed_at":64,"udp_retries":sent,
        "duplicates_suppressed":duplicates,"committed_blocks":1024,"adc_samples":32768,
        "period_us":10000,"rssi_dbm":[initial,resumed],"http_checkpoint_blocks":blocks,
        "http_checks_at_checkpoint":checks,"checkpoint_ms":elapsed}),
    )
}
pub(super) fn verify() -> Result<Value> {
    let mut record = trial(AP, STA, HTTP)?;
    let mut c6 = include_str!("../../../verification/v79/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../verification/v79/s3-normal.txt").lines();
    if include_str!("../../../verification/v79/restore.txt")
        .lines()
        .ne(["C6 4194304 IDENTICAL", "S3 8388608 IDENTICAL"])
        || c6.next() != Some("SLOS C6 0.0.79 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.79 gp=0 period=1000 rf=0 mode=normal")
        || !s3.next().is_some_and(|s| {
            s.starts_with(
                "PASS 7 denied, recovery, 150 ms stall, stale rejection, 200 advancing records: ",
            )
        })
        || s3.next().is_some()
    {
        return Err("station recovery records");
    }
    timing_count(c6, 32)?;
    record["restore_receipts"] = json!(true);
    Ok(record)
}
#[test]
fn require_real_recovery_and_companion() {
    for (from, to) in [
        ("OFFLINE 64 65", "OFFLINE 64 42"),
        ("REGISTER 64", "REGISTER 63"),
        ("UPLOAD 1024", "UPLOAD 1023"),
        ("WPA2 6", "WPA2 1"),
    ] {
        assert!(trial(AP, &STA.replace(from, to), HTTP).is_err());
    }
    assert!(trial(&AP.replace("STORED 1024", "STORED 1023"), STA, HTTP).is_err());
    assert!(trial(AP, STA, "HTTP 1 1 1 1\nHTTP 1024 2 2 2").is_err());
    assert!(trial(AP, STA, &format!("{HTTP}\nHTTP 1 1 1 1")).is_err());
}
