//! One session with the separate C6 station comparison. Pipe two private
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

fn main() -> Result<()> {
    if io::stdin().is_terminal() {
        return Err("private input pipe required".into());
    }
    let device = std::env::args().nth(1).ok_or("serial port required")?;
    let mut name = String::new();
    let mut pass = String::new();
    io::stdin().read_line(&mut name)?;
    io::stdin().read_line(&mut pass)?;
    let name = name.trim_end_matches(['\r', '\n']).as_bytes();
    let pass = pass.trim_end_matches(['\r', '\n']).as_bytes();
    if !(1..=32).contains(&name.len()) || !(8..=63).contains(&pass.len()) {
        return Err("invalid input".into());
    }
    let mut port = serialport::new(device, 115200)
        .timeout(Duration::from_secs(5))
        .open()?;
    let start = Instant::now();
    while line(&mut port)? != "WAIT LINK48" {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("station unavailable".into());
        }
    }
    port.write_all(b"LINK?")?;
    for _ in 0..32 {
        match line(&mut port)?.as_str() {
            "WAIT LINK48" => continue,
            "READY LINK48" => {
                let mut data = vec![name.len() as u8, pass.len() as u8];
                data.extend_from_slice(name);
                data.extend_from_slice(pass);
                port.write_all(&data)?;
                data.fill(0);
                port.set_timeout(Duration::from_secs(30))?;
                for step in 0..4 {
                    let s = line(&mut port)?;
                    let fields: Vec<_> = s.split_ascii_whitespace().collect();
                    match (step, fields.as_slice()) {
                        (_, ["FAIL", n]) => {
                            return Err(format!("station failure {}", n.parse::<u8>()?).into());
                        }
                        (0, ["SCAN", "6", n, r])
                            if n.parse::<u8>()? > 0 && r.parse::<i8>()? < 0 =>
                        {
                            println!("SCAN 6 {} {}", n.parse::<u8>()?, r.parse::<i8>()?)
                        }
                        (1, ["WPA2", "6", "1"]) => println!("WPA2 6 1"),
                        (2, ["DHCP", "4", prefix, "1"])
                            if (1..=30).contains(&prefix.parse::<u8>()?) =>
                        {
                            println!("DHCP 4 {} 1", prefix.parse::<u8>()?)
                        }
                        (3, ["END", "LINK48"]) => println!("END LINK48"),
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
