//! Probe the standalone comparison or SLOS vendor-backed Wi-Fi. Pipe two private
//! lines via stdin. Only emit validated, anonymous status fields.
use std::{
    io::{self, IsTerminal, Read},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn line(port: &mut impl Read) -> Result<String> {
    let mut bytes = Vec::new();
    while bytes.len() < 128 {
        let mut b = [0];
        port.read_exact(&mut b)?;
        if b[0] == b'\n' {
            return Ok(String::from_utf8_lossy(&bytes).trim_end().to_owned());
        }
        bytes.push(b[0]);
    }
    Err("unexpected station output".into())
}

#[path = "air/launcher.rs"]
mod launcher;
fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("station") {
        return launcher::run(&std::env::args().skip(2).collect::<Vec<_>>());
    }
    if io::stdin().is_terminal() {
        return Err("private input pipe required".into());
    }
    let device = std::env::args().nth(1).ok_or("serial port required")?;
    let role = match std::env::args().nth(2).as_deref() {
        Some("ap") => "AP56",
        Some("sta") => "ST56",
        Some("ap78") => "AP78",
        Some("sta78") => "ST78",
        Some("sta79") => "ST79",
        _ => return Err("ap or sta role required".into()),
    };
    let mut name = String::new();
    let mut pass = String::new();
    io::stdin().read_line(&mut name)?;
    io::stdin().read_line(&mut pass)?;
    let name = name.trim_end_matches(['\r', '\n']).as_bytes();
    let pass = pass.trim_end_matches(['\r', '\n']).as_bytes();
    if name.len() != 18
        || pass.len() != 32
        || !name.iter().chain(pass).all(u8::is_ascii_alphanumeric)
    {
        return Err("invalid input".into());
    }
    let mut port = serialport::new(device, 115200)
        .timeout(Duration::from_secs(5))
        .open()?;
    let start = Instant::now();
    while line(&mut port)? != format!("WAIT {role}") {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("station unavailable".into());
        }
    }
    port.write_all(format!("{role}?").as_bytes())?;
    for _ in 0..32 {
        match line(&mut port)?.as_str() {
            s if s == format!("WAIT {role}") => continue,
            s if s == format!("READY {role}") => {
                let mut data = vec![name.len() as u8, pass.len() as u8];
                data.extend_from_slice(name);
                data.extend_from_slice(pass);
                port.write_all(&data)?;
                data.fill(0);
                port.set_timeout(Duration::from_secs(30))?;
                if role == "ST79" {
                    port.set_timeout(Duration::from_secs(400))?;
                    return station(&mut port);
                }
                if role.ends_with("78") {
                    use std::io::Write;
                    let ap = role == "AP78";
                    for i in 0..if ap { 4 } else { 5 } {
                        let s = line(&mut port)?;
                        let parts: Vec<_> = s.split_ascii_whitespace().collect();
                        match (ap, i, parts.as_slice()) {
                            (_, _, ["FAIL", code]) => {
                                return Err(
                                    format!("{role} failure {}", code.parse::<u8>()?).into()
                                );
                            }
                            (true, 0, ["AP", "UP", "6"]) => println!("AP UP 6"),
                            (true, 1, ["AP", "LEASE", "1"]) => println!("AP LEASE 1"),
                            (false, 0, ["SCAN", "6", "1", r]) if r.parse::<i8>()? < 0 => {
                                println!("SCAN 6 1 {}", r.parse::<i8>()?)
                            }
                            (false, 1, ["WPA2", "6", "1"]) => println!("WPA2 6 1"),
                            (false, 2, ["DHCP", "4", "24", "1"]) => println!("DHCP 4 24 1"),
                            (true, 2, ["AIR", "32", "1024", rx, tx, busy, "0"])
                            | (false, 3, ["AIR", "32", "1024", rx, tx, busy, "0"]) => {
                                let (rx, tx, busy) =
                                    (rx.parse::<u32>()?, tx.parse::<u32>()?, busy.parse::<u32>()?);
                                if rx < 32 || tx < 32 {
                                    return Err("incomplete radio counts".into());
                                }
                                println!("AIR 32 1024 {rx} {tx} {busy} 0");
                            }
                            (true, 3, ["END", "AP78"]) | (false, 4, ["END", "ST78"]) => {
                                println!("END {role}")
                            }
                            _ => return Err("invalid SLOS Wi-Fi receipt".into()),
                        }
                        io::stdout().flush()?;
                        if ap {
                            port.set_timeout(Duration::from_secs(110))?;
                        }
                    }
                    return Ok(());
                }
                if role == "AP56" {
                    use std::io::Write;
                    for item in ["AP UP 6", "AP LEASE 1", "AP RX 16", "END AP56"] {
                        let s = line(&mut port)?;
                        if s != item {
                            if let Some(code) = s.strip_prefix("FAIL ") {
                                return Err(format!("AP failure {}", code.parse::<u8>()?).into());
                            }
                            return Err("unexpected AP receipt".into());
                        }
                        println!("{item}");
                        io::stdout().flush()?;
                        port.set_timeout(Duration::from_secs(370))?;
                    }
                    return Ok(());
                }
                for step in 0..5 {
                    let s = line(&mut port)?;
                    let fields: Vec<_> = s.split_ascii_whitespace().collect();
                    match (step, fields.as_slice()) {
                        (_, ["FAIL", n]) => {
                            return Err(format!("station failure {}", n.parse::<u8>()?).into());
                        }
                        (0, ["SCAN", "6", n, r])
                            if n.parse::<u8>()? == 1 && r.parse::<i8>()? < 0 =>
                        {
                            println!("SCAN 6 {} {}", n.parse::<u8>()?, r.parse::<i8>()?)
                        }
                        (1, ["WPA2", "6", "1"]) => println!("WPA2 6 1"),
                        (2, ["DHCP", "4", prefix, "1"]) if prefix.parse::<u8>()? == 24 => {
                            println!("DHCP 4 {} 1", prefix.parse::<u8>()?)
                        }
                        (3, ["UDP", "RX", "16"]) => println!("UDP RX 16"),
                        (4, ["END", "ST56"]) => println!("END ST56"),
                        _ => return Err("invalid station receipt".into()),
                    }
                }
                return Ok(());
            }
            _ => break,
        }
    }
    Err("unexpected station handshake".into())
}

// Only relay validated status summaries. Never echo an unknown device line.
fn station(port: &mut impl Read) -> Result<()> {
    use std::io::Write;
    let mut stage = 0;
    let mut registrations = 0u32;
    let mut cursor = 0u32;
    for _ in 0..32 {
        let msg = line(port)?;
        let parts: Vec<_> = msg.split_ascii_whitespace().collect();
        match parts.as_slice() {
            ["SCAN", "6", "1", r] if stage == 0 && r.parse::<i8>()? < 0 => stage = 1,
            ["WPA2", "6", "1"] if stage == 1 => stage = 2,
            ["DHCP", "4", "24", "1"] if stage == 2 => stage = 3,
            ["REGISTER", n] if stage == 3 && n.parse::<u32>()? == cursor => {
                registrations += 1;
                stage = 4;
            }
            ["OFFLINE", n, e] if stage < 5 && e.parse::<u8>()? > 0 => {
                let next = n.parse::<u32>()?;
                if next < cursor || next >= 1024 || (stage != 4 && next != cursor) {
                    return Err("invalid resume".into());
                }
                cursor = next;
                stage = 0;
            }
            ["UPLOAD", "1024", "32768", n, r]
                if stage == 4 && n.parse::<u32>()? == registrations && r.parse::<u32>().is_ok() =>
            {
                stage = 5
            }
            ["END", "ST79"] if stage == 5 => {
                println!("END ST79");
                return Ok(());
            }
            ["FAIL", code] => return Err(format!("ST79 failure {}", code.parse::<u8>()?).into()),
            _ => return Err("invalid station receipt".into()),
        }
        println!("{}", parts.join(" "));
        io::stdout().flush()?;
    }
    Err("station did not finish".into())
}
