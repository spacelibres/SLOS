//! Recheck the two sanitized GP link receipts, never access hardware.
use super::{Result, Value, json, timing_count};

const AP: &str = include_str!("../../../verification/v78/ap.txt");
const STA: &str = include_str!("../../../verification/v78/sta.txt");

fn counters(line: &str, min: u32) -> Result<Value> {
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    let ["AIR", "32", "1024", rx, tx, busy, "0"] = fields.as_slice() else {
        return Err("Wi-Fi block or rejection count");
    };
    let number = |s: &str| s.parse::<u32>().map_err(|_| "Wi-Fi counter");
    let (rx, tx) = (number(rx)?, number(tx)?);
    if rx < min || tx < min {
        return Err("incomplete Wi-Fi traffic");
    }
    Ok(json!({"received":rx,"submitted":tx,"busy":number(busy)?,"rejected":0}))
}

fn pair(ap: &str, sta: &str) -> Result<Value> {
    let a: Vec<_> = ap.lines().collect();
    let s: Vec<_> = sta.lines().collect();
    let (
        ["AP UP 6", "AP LEASE 1", server, "END AP78"],
        [scan, "WPA2 6 1", "DHCP 4 24 1", client, "END ST78"],
    ) = (a.as_slice(), s.as_slice())
    else {
        return Err("incomplete Wi-Fi pair");
    };
    let dbm = scan
        .strip_prefix("SCAN 6 1 ")
        .and_then(|x| x.parse::<i8>().ok())
        .filter(|&x| x < 0)
        .ok_or("Wi-Fi scan")?;
    Ok(json!({
        "vendor_library":true, "wifi_rx_tx_verified":true, "rf_iq_verified":false,
        "live_access":false, "channel":6, "rssi_dbm": dbm, "wpa2":true, "dhcp":true,
        "source":"C6 D0 ADC12", "round_trips":32, "samples":1024,
        "s3_ap":counters(server,34)?, "c6_sta":counters(client,32)?
    }))
}

pub(super) fn verify() -> Result<Value> {
    let mut result = pair(AP, STA)?;
    let mut c6 = include_str!("../../../verification/v78/c6-normal.txt").lines();
    let mut s3 = include_str!("../../../verification/v78/s3-normal.txt").lines();
    if include_str!("../../../verification/v78/restore.txt")
        .lines()
        .ne(["C6 4194304 IDENTICAL", "S3 8388608 IDENTICAL"])
        || c6.next() != Some("SLOS C6 0.0.78 normal 1000 rf=0")
        || s3.next() != Some("SLOS 2 0.0.78 gp=0 period=1000 rf=0 mode=normal")
        || !s3.next().is_some_and(|s| {
            s.starts_with(
                "PASS 7 denied, recovery, 150 ms stall, stale rejection, 200 advancing records: ",
            )
        })
        || s3.next().is_some()
    {
        return Err("Wi-Fi restore receipts");
    }
    timing_count(c6, 32)?;
    result["restore_receipts"] = json!(true);
    Ok(result)
}

#[test]
fn require_both_directions_and_completed_session() {
    assert!(pair(AP, "").is_err());
    assert!(pair(&AP.replace("34 34", "34 33"), STA).is_err());
    for (from, to) in [
        ("1024", "1023"),
        ("WPA2 6", "WPA2 1"),
        ("32 32 0", "31 32 0"),
        ("END ST78", "FAIL"),
    ] {
        assert!(pair(AP, &STA.replace(from, to)).is_err());
    }
}
