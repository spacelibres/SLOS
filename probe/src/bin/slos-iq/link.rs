//! Explicit receive-only adapter for a separately provisioned S3 instrument.
use super::{Result, fsb};
use std::io::{BufReader, Read, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
pub struct Link<T> {
    io: BufReader<T>,
    deadline: Instant,
}
impl<T: Read + Write> Link<T> {
    pub fn new(io: T) -> Self {
        Self {
            io: BufReader::new(io),
            deadline: Instant::now() + Duration::from_secs(60),
        }
    }
    fn read(&mut self, mut bytes: &mut [u8]) -> Result<()> {
        while !bytes.is_empty() {
            if Instant::now() > self.deadline {
                return Err("session timeout".into());
            }
            let n = self.io.read(bytes)?;
            if n == 0 {
                return Err("truncated response".into());
            }
            bytes = &mut bytes[n..];
        }
        Ok(())
    }
    fn line(&mut self) -> Result<String> {
        let mut text = String::new();
        for _ in 0..512 {
            let mut byte = [0];
            self.read(&mut byte)?;
            match byte[0] {
                b'\n' if !text.is_empty() => return Ok(text),
                b'\n' | b'\r' => {}
                b' '..=b'~' => text.push(char::from(byte[0])),
                _ => return Err("invalid console byte".into()),
            }
        }
        Err("unbounded response".into())
    }
    fn send(&mut self, cmd: &str) -> Result<()> {
        let port = self.io.get_mut();
        port.write_all(format!("{cmd}\n").as_bytes())?;
        port.flush()?;
        Ok(())
    }
    fn query(&mut self, cmd: &str) -> Result<String> {
        self.send(cmd)?;
        self.line()
    }
    pub fn sync(&mut self) -> Result<()> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.subsec_nanos();
        let expected = format!("SYNC {nonce}");
        let reply = self.query(&expected)?;
        if reply != expected {
            return Err("no FSB1 SYNC response, refusing to tune".into());
        }
        Ok(())
    }
    fn audit(&mut self) -> Result<u32> {
        let reply = self.query("TXAUDIT")?;
        if !reply.starts_with("TXAUDIT ")
            || field(&reply, "rx_only")? != "1"
            || field(&reply, "after_boot_blocked")? != "0"
        {
            return Err("receive-only audit failed".into());
        }
        Ok(field(&reply, "boot_cal_tones")?.parse()?)
    }
    fn identify(&mut self) -> Result<(u16, u64)> {
        let id = self.query("FSID")?;
        if !id.starts_with("FSID ")
            || field(&id, "chip")? != "esp32s3"
            || field(&id, "cpu_mhz")? != "240"
            || field(&id, "iq_invert")? != "1"
            || field(&id, "has_rf_switch")? != "0"
            || id
                .split_ascii_whitespace()
                .any(|v| v.starts_with("rx_iq=") && v != "rx_iq=1")
        {
            return Err("not a compatible S3 IQ instrument".into());
        }
        check_temp(field(&id, "temp")?)?;
        Ok((
            field(&id, "mhz")?.parse()?,
            field(&id, "uptime_us")?.parse()?,
        ))
    }
    pub fn capture(&mut self, mhz: u16, n: usize, wide: bool) -> Result<(Vec<u8>, fsb::Report)> {
        if !(2402..=2480).contains(&mhz) || !(1..=fsb::LIMIT).contains(&n) {
            return Err("expected 2402..2480 MHz and 1..128 snapshots".into());
        }
        let (_, start) = self.identify()?;
        let tones = self.audit()?;
        for cmd in [
            "BANDWIDTH 14",
            "FREQ 2437",
            "GAIN MANUAL 75",
            &format!("FREQ {mhz}"),
        ] {
            if self.query(cmd)?.split_ascii_whitespace().next() != Some("OK") {
                return Err(format!("setup rejected: {cmd}").into());
            }
        }
        let (lo, tuned) = self.identify()?;
        if lo != mhz || tuned <= start {
            return Err("receiver reset or LO mismatch".into());
        }
        let (bits, shift, width) = if wide { (8, 2, 2) } else { (4, 15, 1) };
        self.send(&format!("TB {n} 16380 6 {bits} {shift} 1200000 0 0 296880"))?;
        let size = 56 + fsb::COUNT * width;
        let mut file = Vec::with_capacity(n * (size + 13));
        let mut wire = vec![0; size];
        for _ in 0..n {
            self.read(&mut wire[..4])?;
            if &wire[..4] != b"FSB1" {
                return Err("short burst or unexpected frame".into());
            }
            self.read(&mut wire[4..])?;
            let utc = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64();
            fsb::wrap(&mut wire, utc, &mut file)?;
        }
        let end = self.line()?;
        if !end.starts_with("TBEND done ")
            || field(&end, "sent")?.parse::<usize>()? != n
            || field(&end, "bad")? != "0"
            || field(&end, "tones_after")? != "0"
        {
            return Err("burst failed".into());
        }
        check_temp(field(&end, "temp")?)?;
        if self.audit()? != tones {
            return Err("boot calibration count changed".into());
        }
        let (lo, finish) = self.identify()?;
        if lo != mhz || finish <= tuned {
            return Err("unexpected receiver state".into());
        }
        let report = fsb::inspect(&file)?;
        if report.bits != bits || report.mhz != mhz {
            return Err("snapshot frequency mismatch".into());
        }
        println!("audit rx_only=1 boot_cal_tones={tones} after_boot_blocked=0 bad=0");
        Ok((file, report))
    }
}
fn check_temp(value: &str) -> Result<()> {
    if !(-40.0..68.0).contains(&value.parse::<f64>()?) {
        return Err("invalid or high die temperature".into());
    }
    Ok(())
}
fn field<'a>(reply: &'a str, key: &str) -> Result<&'a str> {
    let mut found = reply
        .split_ascii_whitespace()
        .filter_map(|s| s.split_once('='))
        .filter(|(k, _)| *k == key);
    match (found.next(), found.next()) {
        (Some((_, v)), None) => Ok(v),
        _ => Err(format!("missing or duplicate field {key}").into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Mock {
        incoming: std::io::Cursor<Vec<u8>>,
        out: Vec<u8>,
    }
    impl Read for Mock {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            let n = b.len().min(73);
            self.incoming.read(&mut b[..n])
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.out.write(b)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    fn scenario(end: &str) -> Link<Mock> {
        let id = "FSID chip=esp32s3 cpu_mhz=240 has_rf_switch=0 iq_invert=1 temp=44.5 mhz=2437 uptime_us=";
        let audit = "TXAUDIT rx_only=1 boot_cal_tones=51 after_boot_blocked=0";
        let mut raw = format!("{id}1\n{audit}\nOK\nOK\nOK\nOK\n{id}2\n").into_bytes();
        raw.extend(fsb::fixture(0));
        raw.extend(
            format!("\nTBEND done sent=1 bad=0 temp=45 tones_after=0\n{audit}\n{id}3\n")
                .replace("tones_after=0", end)
                .bytes(),
        );
        Link::new(Mock {
            incoming: std::io::Cursor::new(raw),
            ..Mock::default()
        })
    }
    #[test]
    fn fragmented_one_snapshot() {
        let mut link = scenario("tones_after=0");
        let (file, r) = link.capture(2437, 1, false).unwrap();
        assert_eq!((file.len(), r.mhz), (fsb::RECORD, 2437));
        let commands = String::from_utf8(link.io.into_inner().out).unwrap();
        assert_eq!(
            commands,
            "FSID\nTXAUDIT\nBANDWIDTH 14\nFREQ 2437\nGAIN MANUAL 75\nFREQ 2437\nFSID\nTB 1 16380 6 4 15 1200000 0 0 296880\nTXAUDIT\nFSID\n"
        );
    }
    #[test]
    fn refuse_invalid_instrument_before_tuning() {
        for bad in ["rx_iq=0", "cpu_mhz=240", "temp=60", "iq_invert=0"] {
            let mut s = scenario("tones_after=0");
            s.io.get_mut()
                .incoming
                .get_mut()
                .splice(5..5, format!("{bad} ").bytes());
            assert!(s.capture(2437, 1, false).is_err());
            assert_eq!(s.io.get_ref().out, b"FSID\n");
        }
        for bad in ["NaN", "68", "inf", "-99"] {
            assert!(check_temp(bad).is_err())
        }
    }
    #[test]
    fn reject_incomplete_or_unaudited_data() {
        for s in [
            "tones_after=1",
            "tones_after=0 sent=1",
            "tones_after=0 bad=0",
            "",
        ] {
            assert!(scenario(s).capture(2437, 1, false).is_err())
        }
        assert!(scenario("tones_after=0").capture(2437, 2, false).is_err());
        assert!(scenario("tones_after=0").capture(2403, 1, false).is_err());
    }
}
