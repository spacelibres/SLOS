//! Send only a target SSID to the standalone passive reference.
//! Accept bounded aggregate records. Never echo arbitrary USB bytes.
use std::{
    io::{self, IsTerminal, Read},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn line(port: &mut impl Read) -> Result<String> {
    let mut bytes = Vec::new();
    while bytes.len() < 200 {
        let mut b = [0];
        port.read_exact(&mut b)?;
        if b[0] == b'\n' {
            return Ok(String::from_utf8_lossy(&bytes).trim_end().to_owned());
        }
        bytes.push(b[0]);
    }
    Err("unexpected station output".into())
}

fn digital_row(port: &mut impl Read, log: &mut String, tag: &str, index: u32) -> Result<()> {
    let raw = line(port)?;
    let mut parts = raw.split_ascii_whitespace();
    if parts.next() != Some(tag) || parts.next().ok_or("index")?.parse::<u32>()? != index {
        return Err("input order".into());
    }
    log.push_str(&format!("{tag} {index}"));
    let width = if matches!(tag, "PBUS" | "RXBUS") {
        slos_rt::c6_pbus::WORDS
    } else {
        slos_rt::c6_digital::WORDS
    };
    for _ in 0..width {
        let word = parts.next().ok_or("short input")?.parse::<u32>()?;
        log.push_str(&format!(" {word}"));
    }
    if parts.next().is_some() {
        return Err("long input".into());
    }
    log.push('\n');
    Ok(())
}

fn main() -> Result<()> {
    if io::stdin().is_terminal() {
        return Err("private input pipe required".into());
    }
    let device = std::env::args().nth(1).ok_or("serial port required")?;
    let arg = std::env::args().nth(2);
    let pbus = arg.as_deref() == Some("--pbus");
    let digital = pbus || arg.as_deref() == Some("--digital");
    let analog = digital || arg.as_deref() == Some("--analog");
    let counters = match arg.as_deref() {
        None => false,
        Some("--counters" | "--analog" | "--digital" | "--pbus") => true,
        _ => return Err("unexpected mode".into()),
    };
    let label = if pbus {
        "REF69"
    } else if digital {
        "REF66"
    } else if analog {
        "REF61"
    } else if counters {
        "REF58"
    } else {
        "REF50"
    };
    let mut name = String::new();
    io::stdin().read_line(&mut name)?;
    let name = name.trim_end_matches(['\r', '\n']).as_bytes();
    if !(1..=32).contains(&name.len()) || name.iter().all(|v| *v == 0) {
        return Err("invalid target".into());
    }
    let mut port = serialport::new(device, 115200)
        .timeout(Duration::from_secs(8))
        .open()?;
    let start = Instant::now();
    while line(&mut port)? != format!("WAIT {label}") {
        if start.elapsed() > Duration::from_secs(12) {
            return Err("passive reference unavailable".into());
        }
    }
    port.write_all(b"REFB?")?;
    for _ in 0..32 {
        match line(&mut port)?.as_str() {
            s if s == format!("WAIT {label}") => continue,
            s if s == format!("READY {label}") => {
                let mut data = [0u8; 33];
                data[0] = name.len() as u8;
                data[1..=name.len()].copy_from_slice(name);
                port.write_all(&data)?;
                data.fill(0);
                let mut log = String::new();
                let mut sample = 0;
                let mut callbacks = 0;
                for step in 0..if counters { 16 } else { 12 } {
                    let i = step - sample;
                    let s = line(&mut port)?;
                    if let Some(reason) = s.strip_prefix("FAIL ") {
                        return Err(format!("reference status {}", reason.parse::<u8>()?).into());
                    }
                    let (tag, width, idx) = if counters && matches!(step, 4 | 7 | 10 | 11) {
                        sample += 1;
                        ("COUNT", 17, sample - 1)
                    } else {
                        match i {
                            10 => ("TARGET", 6, 6),
                            11 => ("IFACE", 17, 0),
                            _ if i % 2 == 0 => ("CHECK", 14, i / 2),
                            _ => ("FILTER", 3, i / 2),
                        }
                    };
                    let fields: Vec<u32> = s
                        .strip_prefix(tag)
                        .ok_or("unexpected tag")?
                        .split_ascii_whitespace()
                        .map(str::parse)
                        .collect::<std::result::Result<_, _>>()?;
                    if fields.len() != width || fields[0] != idx {
                        return Err("invalid reference row".into());
                    }
                    if tag == "TARGET" {
                        callbacks = fields[1];
                    }
                    log.push_str(tag);
                    for v in fields {
                        log.push_str(&format!(" {v}"))
                    }
                    log.push('\n');
                    if analog && tag == "COUNT" {
                        let extra = line(&mut port)?;
                        if !extra
                            .bytes()
                            .all(|b| b.is_ascii_digit() || b == b' ' || b.is_ascii_uppercase())
                        {
                            return Err("malformed analog row".into());
                        }
                        log.push_str(&extra);
                        log.push('\n');
                        if digital {
                            digital_row(
                                &mut port,
                                &mut log,
                                if pbus { "PBUS" } else { "INPUT" },
                                idx,
                            )?;
                        }
                    }
                }
                if digital {
                    for i in 0..callbacks.min(slos_rt::c6_digital::LIMIT as u32) {
                        digital_row(&mut port, &mut log, if pbus { "RXBUS" } else { "CALL" }, i)?;
                    }
                }
                if line(&mut port)? != format!("END {label}") {
                    return Err("incomplete reference".into());
                }
                log.push_str(&format!("END {label}\n"));
                if pbus {
                    slos_rt::c6_queue::reference69(&log).ok_or("inconsistent PBUS reference")?;
                } else if digital {
                    if slos_rt::c6_queue::reference66(&log).is_none() {
                        eprint!("{log}");
                        return Err("inconsistent passive digital record".into());
                    }
                } else if analog {
                    slos_rt::c6_queue::reference61(&log)
                        .ok_or("inconsistent passive analog record")?;
                } else if counters {
                    if slos_rt::c6_queue::reference58(&log).is_none() {
                        eprint!("{log}");
                        return Err("inconsistent counters".into());
                    }
                } else {
                    slos_rt::c6_queue::reference(&log).ok_or("inconsistent passive record")?;
                }
                print!("{log}");
                return Ok(());
            }
            _ => break,
        }
    }
    Err("wrong reference".into())
}
