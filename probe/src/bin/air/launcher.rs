//! Run the same two probe processes with a shared, disposable configuration.
use super::{Result, line};
use std::{
    io::Write,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn credentials() -> Result<[u8; 52]> {
    let mut entropy = [0; 25];
    getrandom::getrandom(&mut entropy).map_err(|_| "system randomness unavailable")?;
    let mut data = [b'\n'; 52];
    let hex = b"0123456789abcdef";
    for (i, value) in entropy.iter().enumerate() {
        let j = 2 * i + usize::from(i >= 9);
        data[j] = hex[(value >> 4) as usize];
        data[j + 1] = hex[(value & 15) as usize];
    }
    entropy.fill(0);
    Ok(data)
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let [exe, ap, sta, http] = args else {
        return Err("station OBSERVATORY_EXE S3_PORT C6_PORT HTTP_PORT".into());
    };
    if ap.eq_ignore_ascii_case(sta) {
        return Err("distinct serial ports required".into());
    }
    let http = http.parse::<u16>()?;
    let mut data = credentials()?;
    let mut companion = Command::new(std::fs::canonicalize(exe)?)
        .args(["station", ap, "--port", &http.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let result = (|| -> Result<()> {
        companion.stdin.take().unwrap().write_all(&data)?;
        let out = companion.stdout.as_mut().unwrap();
        let addr = line(out)?;
        let port = addr
            .strip_prefix("SPACEXWAY ")
            .ok_or("companion version")?
            .parse::<u16>()?;
        if port == 0 || (http != 0 && port != http) || line(out)? != "AP UP 6" {
            return Err("station unavailable".into());
        }
        println!("http://127.0.0.1:{port}/api/stations");
        let mut client = Command::new(std::env::current_exe()?)
            .args([sta, "sta79"])
            .stdin(Stdio::piped())
            .spawn()?;
        let upload = (|| -> Result<()> {
            client.stdin.take().unwrap().write_all(&data)?;
            data.fill(0);
            let start = Instant::now();
            loop {
                if let Some(s) = client.try_wait()? {
                    if !s.success() {
                        return Err("client failure".into());
                    }
                    break;
                }
                if start.elapsed() > Duration::from_secs(540)
                    || companion.try_wait()?.is_some_and(|s| !s.success())
                {
                    return Err("station stopped".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Ok(())
        })();
        if upload.is_err() {
            let _ = client.kill();
            let _ = client.wait();
        }
        upload?;
        let mut stored = false;
        for _ in 0..7 {
            let msg = line(companion.stdout.as_mut().unwrap())?;
            if msg == "END AP79" && stored && companion.wait()?.success() {
                println!("END AP79");
                return Ok(());
            }
            let fields: Vec<_> = msg.split_ascii_whitespace().collect();
            match fields.as_slice() {
                ["REGISTER", n] if !stored => {
                    println!("SpaceXway registered at block {}", n.parse::<u32>()?)
                }
                ["STORED", "1024", regs, retries] if !stored => {
                    println!(
                        "STORED 1024 {} {}",
                        regs.parse::<u32>()?,
                        retries.parse::<u32>()?
                    );
                    stored = true;
                }
                _ => return Err("invalid companion output".into()),
            }
        }
        Err("incomplete station".into())
    })();
    data.fill(0);
    if result.is_err() {
        let _ = companion.kill();
        let _ = companion.wait();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_private_input_format() {
        let data = credentials().unwrap();
        assert_eq!(data[18], b'\n');
        assert_eq!(data[51], b'\n');
        assert!(
            data[..18]
                .iter()
                .chain(&data[19..51])
                .all(u8::is_ascii_alphanumeric)
        );
    }
    #[test]
    fn rejects_colliding_ports() {
        assert!(run(&["unused".into(), "board".into(), "BOARD".into(), "0".into()]).is_err());
    }
    #[test]
    fn client_requires_two_leases_after_injected_disconnect() {
        let trace=b"SCAN 6 1 -41\nWPA2 6 1\nDHCP 4 24 1\nREGISTER 0\nOFFLINE 64 65\nSCAN 6 1 -40\nWPA2 6 1\nDHCP 4 24 1\nREGISTER 64\nUPLOAD 1024 32768 2 1\nEND ST79\n";
        assert!(super::super::station(&mut &trace[..]).is_ok());
        let bad = std::str::from_utf8(trace)
            .unwrap()
            .replace("REGISTER 64", "REGISTER 63");
        assert!(super::super::station(&mut bad.as_bytes()).is_err());
    }
}
