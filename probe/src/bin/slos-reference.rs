//! Local single-request probe for the separately authorized C6 reference.
//! Never persist unsolicited USB output or unvalidated lines.
use std::{
    io::{Read, Write},
    time::{Duration, Instant},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let port = args.next().ok_or("expected port")?;
    if args.next().as_deref() != Some("--vendor-passive6") || args.next().is_some() {
        return Err("expected --vendor-passive6".into());
    }
    let mut usb = serialport::new(port, 921600)
        .timeout(Duration::from_millis(300))
        .open()?;
    usb.clear(serialport::ClearBuffer::Input)?;
    let mut sent = false;
    let start = Instant::now();
    let mut report = String::new();
    let mut row = Vec::new();
    let mut started = false;
    while start.elapsed() < Duration::from_secs(14) {
        let mut buf = [0; 128];
        let n = match usb.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
            Err(e) => return Err(e.into()),
        };
        for &c in &buf[..n] {
            if c == b'\n' {
                let s = std::str::from_utf8(&row).unwrap_or("").trim_end();
                if !started && s == "WAIT REF38" && !sent {
                    usb.write_all(b"REF6?")?;
                    sent = true;
                    eprintln!("reference booted");
                }
                if !started
                    && (s.contains("boot:")
                        || s.contains("ESP-ROM")
                        || s.contains("invalid header")
                        || s.contains("DOWNLOAD")
                        || s.contains("load:"))
                {
                    eprintln!(
                        "boot indication rom={} download={} bad_header={} load={}",
                        s.contains("ESP-ROM"),
                        s.contains("DOWNLOAD"),
                        s.contains("invalid header"),
                        s.contains("load:")
                    );
                }
                if matches!(s, "START RTOS" | "START SCAN") {
                    eprintln!("{s}");
                    row.clear();
                    continue;
                }
                if !started {
                    if s != "REF 0.0.38 passive" {
                        row.clear();
                        continue;
                    }
                    started = true;
                }
                if s == "ERR scan" || s == "ERR init" {
                    return Err(s.to_owned().into());
                }
                report.push_str(s);
                report.push('\n');
                if s == "END REF" {
                    if slos_rt::c6_reference::vendor(&report).is_none() {
                        // Diagnostics on stderr never count as an accepted scan.
                        for row in report
                            .lines()
                            .filter(|s| s.starts_with("OBS ") || s.starts_with("SCAN "))
                        {
                            if row
                                .split_ascii_whitespace()
                                .skip(1)
                                .all(|s| s.parse::<u32>().is_ok())
                            {
                                eprintln!("incomplete {row}");
                            }
                        }
                        return Err("invalid passive scan records".into());
                    }
                    print!("{report}");
                    return Ok(());
                }
                if report.len() > 1600 {
                    return Err("oversize report".into());
                }
                row.clear();
            } else if row.len() < 180 {
                row.push(c)
            } else {
                return Err("oversize line".into());
            }
        }
    }
    Err(if started {
        "timeout after driver request"
    } else {
        "no reference handshake"
    }
    .into())
}
