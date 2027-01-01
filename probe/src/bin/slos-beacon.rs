//! Send only a target SSID to the standalone passive reference.
//! Accept bounded aggregate records. Never echo arbitrary USB bytes.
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

fn main() -> Result<()> {
    if io::stdin().is_terminal() {
        return Err("private input pipe required".into());
    }
    let device = std::env::args().nth(1).ok_or("serial port required")?;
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
    while line(&mut port)? != "WAIT REF49" {
        if start.elapsed() > Duration::from_secs(12) {
            return Err("passive reference unavailable".into());
        }
    }
    port.write_all(b"REFB?")?;
    for _ in 0..32 {
        match line(&mut port)?.as_str() {
            "WAIT REF49" => continue,
            "READY REF49" => {
                let mut data = [0u8; 33];
                data[0] = name.len() as u8;
                data[1..=name.len()].copy_from_slice(name);
                port.write_all(&data)?;
                data.fill(0);
                for i in 0..6 {
                    let s = line(&mut port)?;
                    if let Some(reason) = s.strip_prefix("FAIL ") {
                        return Err(format!("reference status {}", reason.parse::<u8>()?).into());
                    }
                    let tag = if i == 5 { "TARGET" } else { "CHECK" };
                    let fields: Vec<u32> = s
                        .strip_prefix(tag)
                        .ok_or("unexpected tag")?
                        .split_ascii_whitespace()
                        .map(str::parse)
                        .collect::<std::result::Result<_, _>>()?;
                    if fields.len() != if i == 5 { 6 } else { 14 }
                        || fields[0] != if i == 5 { 6 } else { i }
                    {
                        return Err("invalid reference row".into());
                    }
                    print!("{tag}");
                    for v in fields {
                        print!(" {v}")
                    }
                    println!();
                }
                if line(&mut port)? != "END REF49" {
                    return Err("incomplete reference".into());
                }
                println!("END REF49");
                return Ok(());
            }
            _ => break,
        }
    }
    Err("wrong reference".into())
}
