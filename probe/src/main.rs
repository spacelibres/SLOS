//! Opt-in acceptance test for a connected SLOS board. No boot/reset commands.
#![forbid(unsafe_code)]
use std::{
    error::Error,
    io::{Read, Write},
    thread::sleep,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn ask(io: &mut (impl Read + Write), command: &[u8]) -> Result<String> {
    io.write_all(command)?;
    io.write_all(b"\n")?;
    io.flush()?;
    let mut buf = [0; 128];
    for i in 0..buf.len() {
        io.read_exact(&mut buf[i..=i])?;
        if buf[i] == b'\n' {
            return Ok(std::str::from_utf8(&buf[..i])?.to_owned());
        }
    }
    Err("oversized reply".into())
}

#[derive(Debug)]
struct Reading {
    number: u64,
    us: u64,
    max_late: u32,
    missed: u32,
    drops: u32,
}

fn parse(s: &str) -> Result<Reading> {
    let ["DATA", "1", n, t, v, late, missed, drops] = s.split(' ').collect::<Vec<_>>()[..] else {
        return Err(format!("invalid reply {s:?}").into());
    };
    if v.parse::<u16>()? > 4095 {
        return Err("ADC width".into());
    }
    let r = Reading {
        number: n.parse()?,
        us: t.parse()?,
        max_late: late.parse()?,
        missed: missed.parse()?,
        drops: drops.parse()?,
    };
    if r.number == 0 || u64::from(r.drops) >= r.number {
        return Err("invalid counters".into());
    }
    Ok(r)
}

fn fresh(io: &mut (impl Read + Write)) -> Result<Reading> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        let s = ask(io, b"READ")?;
        if s != "ERR EMPTY" && s != "ERR STALE" {
            return parse(&s);
        }
        sleep(Duration::from_millis(2));
    }
    Err("RT sample timeout".into())
}

fn main() -> Result<()> {
    let port = std::env::args().nth(1).ok_or("usage: slos-probe PORT")?;
    let mut link = serialport::new(port, 921600)
        .timeout(Duration::from_millis(1200))
        .open()?;
    link.clear(serialport::ClearBuffer::Input)?;
    let id = ask(&mut link, b"HELLO")?;
    println!("{id}");
    if id != format!("SLOS 1 {} gp=0 period=1000 rf=0", env!("CARGO_PKG_VERSION")) {
        return Err("unexpected device or protocol".into());
    }
    let first = fresh(&mut link)?;
    println!("RT core 1: {first:?}");
    for invalid in [
        b"TX".as_slice(),
        b"WRITE",
        b"READ\0",
        b"\xffREAD",
        b"AAAAAAAAAAAAAAAAAAREAD",
        b"",
        b"READ ",
    ] {
        if ask(&mut link, invalid)? != "ERR DENIED" {
            return Err("fail-open console".into());
        }
    }
    if ask(&mut link, b"HELLO")? != id {
        return Err("parser recovery".into());
    }
    let mut progress = || -> Result<u32> {
        Ok(ask(&mut link, b"HEALTH")?
            .strip_prefix("PROGRESS ")
            .ok_or("no heartbeat")?
            .parse()?)
    };
    let before = progress()?;
    sleep(Duration::from_millis(150));
    let delta = progress()?.wrapping_sub(before);
    if !(100..=10_000).contains(&delta) {
        return Err("heartbeat outside stall bounds".into());
    }
    println!("acquisitions during host stall: {delta}");
    if ask(&mut link, b"READ")? != "ERR STALE" {
        return Err("expired record accepted".into());
    }
    let mut prev = fresh(&mut link)?;
    if prev.drops <= first.drops || prev.us <= first.us || prev.number <= first.number {
        return Err("producer failed to advance under load".into());
    }
    for _ in 0..200 {
        sleep(Duration::from_millis(2));
        let next = fresh(&mut link)?;
        if next.number <= prev.number
            || next.us <= prev.us
            || next.drops < prev.drops
            || next.missed < prev.missed
            || next.max_late < prev.max_late
        {
            return Err("nonmonotonic RT record".into());
        }
        prev = next;
    }
    println!(
        "PASS 7 denied, recovery, 150 ms stall, stale rejection, 200 advancing records: {prev:?}"
    );
    Ok(())
}

#[test]
fn validate_measurements() {
    assert!(parse("DATA 1 9 9000 4095 0 0 1").is_ok());
    for bad in [
        "DATA 0 9 9000 4095 0 0 1",
        "DATA 1 9 9000 4096 0 0 1",
        "DATA 1 9 9000 0 0 0 9",
        "DATA 1 9 0 0 0 0 0 extra",
        "ERR EMPTY",
    ] {
        assert!(parse(bad).is_err())
    }
}
