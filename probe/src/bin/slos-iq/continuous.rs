//! A session is the start line, IQS1 frames, then the instrument's end line.
//! Count both the output grid and the receiver-reported losses.
use super::{Result, link::Link};
use slos_ipc::iq::{Format, Frame, HEADER, MAX_FRAME};
use slos_rt::iq::{Receiver, Stats};
use std::io::{Read, Write};
use std::time::{Duration, Instant};
pub const LIMIT: usize = 68 * 1024 * 1024;
const INPUT: u64 = 16_000_000;
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Setup {
    pub mhz: u16,
    pub format: Format,
}
impl Setup {
    pub fn new(mhz: u16, bits: u8, rate: u32) -> Result<Self> {
        if !(2402..=2480).contains(&mhz)
            || !matches!(bits, 8 | 16)
            || !matches!(rate, 62500 | 125000 | 250000)
        {
            return Err("expected 2402..2480 MHz, bits 8 or 16, rate 62500/125000/250000".into());
        }
        Ok(Self {
            mhz,
            format: Format {
                bits,
                decimation: (INPUT / rate as u64) as u16,
                shift: if bits == 8 { 7 } else { 0 },
            },
        })
    }
    pub fn rate(self) -> u64 {
        INPUT / u64::from(self.format.decimation)
    }
    fn line(self) -> String {
        let f = self.format;
        format!(
            "IQS {INPUT} {} {} {} 0 {}",
            f.decimation, f.bits, f.shift, self.mhz
        )
    }
    fn parse(s: &str) -> Result<Self> {
        let fields: Vec<_> = s.split_ascii_whitespace().collect();
        let ["IQS", "16000000", d, bits, _, "0", mhz] = fields[..] else {
            return Err("unexpected IQS configuration".into());
        };
        let rate = INPUT.checked_div(d.parse()?).ok_or("zero divisor")?;
        let cfg = Self::new(mhz.parse()?, bits.parse()?, rate.try_into()?)?;
        if cfg.line() != s {
            return Err("unexpected rate, shift or mode".into());
        }
        Ok(cfg)
    }
}
#[derive(Debug)]
pub struct Run {
    pub cfg: Setup,
    pub stats: Stats,
    pub elapsed: u64,
    pub input: u64,
}
impl Run {
    fn finish(cfg: Setup, stats: Stats, end: &str) -> Result<Self> {
        let rest = end.strip_prefix("IQSEND ").ok_or("missing IQSEND")?;
        let [
            status,
            detail,
            units,
            input,
            elapsed,
            _late,
            _work,
            frames,
            drops,
            abandoned,
            lost,
            stop,
        ]: [u64; 12] = rest
            .split_ascii_whitespace()
            .map(str::parse)
            .collect::<std::result::Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "bad end report")?;
        if status != 0
            || detail != 0
            || units == 0
            || stop != 0
            || frames != u64::from(stats.frames)
            || drops != 0
            || abandoned != 0
            || lost != 0
            || !stats.contiguous()
        {
            return Err(format!(
                "stream rejected: {end}, received={} missing={} flags={}",
                stats.frames, stats.missing, stats.flags
            )
            .into());
        }
        if stats.changed != [true, true]
            || !(990_000..=60_100_000).contains(&elapsed)
            || input.abs_diff(elapsed * 16) > elapsed * 16 / 100
            || input / u64::from(cfg.format.decimation) != stats.pairs
        {
            return Err(format!(
                "bad timing, coverage or constant IQ: {end} output_pairs={} changed={:?}",
                stats.pairs, stats.changed
            )
            .into());
        }
        Ok(Self {
            cfg,
            stats,
            elapsed,
            input,
        })
    }
    pub fn show(&self) {
        let s = self.stats;
        println!(
            "MHz={} rate={} bits={} frames={} pairs={} raw_pairs={} elapsed_us={} missing={} flags={} peak_i={} peak_q={} rail_components={} rail_ppm={:.2}",
            self.cfg.mhz,
            self.cfg.rate(),
            self.cfg.format.bits,
            s.frames,
            s.pairs,
            self.input,
            self.elapsed,
            s.missing,
            s.flags,
            s.peaks[0],
            s.peaks[1],
            s.rail_components,
            s.rail_components as f64 * 500000. / s.pairs as f64
        );
    }
}
impl<T: Read + Write> Link<T> {
    pub fn stream(&mut self, cfg: Setup, seconds: u32) -> Result<Vec<u8>> {
        if !(1..=60).contains(&seconds) {
            return Err("duration must be 1..60 seconds".into());
        }
        let (tones, tuned) = self.prepare(cfg.mhz)?;
        let f = cfg.format;
        let mut data = Vec::with_capacity(
            (seconds as usize + 1) * cfg.rate() as usize * usize::from(f.bits / 4),
        );
        self.extend_deadline(Duration::from_secs(u64::from(seconds) + 8));
        let start = Instant::now();
        let reply = self.query(&format!(
            "IQS {} {} {} 6 {} 0",
            seconds * 1000,
            f.decimation,
            f.bits,
            f.shift
        ))?;
        if reply != cfg.line() {
            return Err(format!("stream setup mismatch {reply:?}").into());
        }
        writeln!(data, "{reply}")?;
        let mut raw = [0; MAX_FRAME];
        let mut rx = Receiver::new(f);
        let end = loop {
            self.read(&mut raw[..4])?;
            if &raw[..4] == b"IQSE" {
                break format!("IQSE{}", self.line()?);
            }
            if &raw[..4] != b"IQS1" {
                return Err(format!("bad stream prefix {:02x?}", &raw[..4]).into());
            }
            self.read(&mut raw[4..HEADER])?;
            let len = Frame::size(&raw[..HEADER]).map_err(|e| format!("header {e:?}"))?;
            self.read(&mut raw[HEADER..len])?;
            rx.push(&raw[..len]).map_err(|e| format!("frame {e:?}"))?;
            if data.len() + len + 512 > LIMIT {
                return Err("recording size bound".into());
            }
            data.extend_from_slice(&raw[..len]);
        };
        let host = start.elapsed().as_micros();
        println!("{end} host_us={host}");
        self.postflight(cfg.mhz, tones, tuned)?;
        let run = Run::finish(
            cfg,
            rx.stats().map_err(|e| format!("receiver {e:?}"))?,
            &end,
        )?;
        if run.elapsed.abs_diff(u64::from(seconds) * 1000000) > 20000
            || host.abs_diff(u128::from(run.elapsed)) > u128::from(run.elapsed) / 50 + 50000
        {
            return Err("session timing mismatch".into());
        }
        writeln!(data, "{end}")?;
        run.show();
        Ok(data)
    }
}
pub fn inspect(data: &[u8]) -> Result<Run> {
    if data.len() > LIMIT {
        return Err("oversize session".into());
    }
    let nl = data
        .iter()
        .take(120)
        .position(|b| *b == b'\n')
        .ok_or("missing header")?;
    let cfg = Setup::parse(std::str::from_utf8(&data[..nl])?)?;
    let mut body = &data[nl + 1..];
    let mut rx = Receiver::new(cfg.format);
    while body.starts_with(b"IQS1") {
        let size = Frame::size(body).map_err(|e| format!("header {e:?}"))?;
        let (raw, rest) = body.split_at_checked(size).ok_or("short IQ frame")?;
        rx.push(raw).map_err(|e| format!("IQ frame {e:?}"))?;
        body = rest;
    }
    if body.len() > 512 {
        return Err("invalid trailer".into());
    }
    let end = std::str::from_utf8(body)?
        .strip_suffix('\n')
        .ok_or("short end report")?;
    if end.contains(['\r', '\n']) {
        return Err("extra lines".into());
    }
    Run::finish(cfg, rx.stats().map_err(|e| format!("IQ state {e:?}"))?, end)
}

#[cfg(test)]
mod tests {
    use super::*;
    const TRAILER: &str = "IQSEND 0 0 1301 16000000 1000001 6 0 489 0 0 0 0";
    fn stats() -> Stats {
        Stats {
            frames: 489,
            pairs: 250000,
            changed: [true, true],
            ..Stats::default()
        }
    }
    #[test]
    fn strict_configuration() {
        for mode in [8, 16] {
            for hz in [62500, 125000, 250000] {
                let c = Setup::new(2404, mode, hz).unwrap();
                assert_eq!(Setup::parse(&c.line()).unwrap(), c);
            }
        }
        for line in [
            "IQS 16000000 0 8 7 0 2404",
            "IQS 16000000 64 8 7 1 2404",
            "IQS 16000000 64 8 6 0 2404",
            "IQS 16000000 64 16 0 0 0",
            "IQS 16000000 64 4 7 0 2404",
        ] {
            assert!(Setup::parse(line).is_err())
        }
    }
    #[test]
    fn all_terminal_losses_and_stale_counters_rejected() {
        let c = Setup::new(2404, 8, 250000).unwrap();
        Run::finish(c, stats(), TRAILER).unwrap();
        assert!(Run::finish(c, stats(), &TRAILER.replace("16000000", "15999999")).is_err());
        for i in [1, 2, 3, 4, 5, 8, 9, 10, 11, 12] {
            let mut fields: Vec<_> = TRAILER.split_ascii_whitespace().collect();
            fields[i] = if fields[i] == "0" { "1" } else { "0" };
            assert!(Run::finish(c, stats(), &fields.join(" ")).is_err());
        }
        for s in [
            Stats {
                flags: 1,
                ..stats()
            },
            Stats {
                missing: 1,
                ..stats()
            },
            Stats {
                pairs: 249999,
                ..stats()
            },
            Stats {
                changed: [true, false],
                ..stats()
            },
        ] {
            assert!(Run::finish(c, s, TRAILER).is_err())
        }
        assert!(Run::finish(c, stats(), &format!("{TRAILER} 0")).is_err());
    }
    #[test]
    fn no_success_without_binary_payload_and_matching_trailer() {
        let h = "IQS 16000000 64 8 7 0 2404\n";
        for trailer in ["", "IQS1", "IQSEND", TRAILER, "IQSEND 0\n\n"] {
            assert!(inspect(format!("{h}{trailer}\n").as_bytes()).is_err());
        }
    }
}
