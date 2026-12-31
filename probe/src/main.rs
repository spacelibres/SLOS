//! Opt-in acceptance test for a connected SLOS board. No boot/reset commands.
#![forbid(unsafe_code)]
mod delivery;
mod flow;
mod ring;
mod rx;
use std::{
    error::Error,
    io::{Read, Write},
    thread::sleep,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn ask(io: &mut (impl Read + Write), command: &[u8]) -> Result<String> {
    let start = Instant::now();
    let context = |phase: &str, index: usize, e: std::io::Error| -> Box<dyn Error> {
        let kind = match command {
            b"FRAME" => "FRAME",
            b"READ" => "READ",
            b"HELLO" => "HELLO",
            b"STATUS" => "STATUS",
            b"HEALTH" => "HEALTH",
            _ => "other",
        };
        format!(
            "command={kind} phase={phase} bytes={index} elapsed_us={} kind={:?}",
            start.elapsed().as_micros(),
            e.kind()
        )
        .into()
    };
    io.write_all(command).map_err(|e| context("write", 0, e))?;
    io.write_all(b"\n")
        .map_err(|e| context("newline", command.len(), e))?;
    io.flush()
        .map_err(|e| context("flush", command.len() + 1, e))?;
    let mut buf = [0; 128];
    for i in 0..buf.len() {
        io.read_exact(&mut buf[i..=i])
            .map_err(|e| context("reply", i, e))?;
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

fn status(io: &mut (impl Read + Write)) -> Result<[u32; 6]> {
    let response = ask(io, b"STATUS")?;
    let fields = response.strip_prefix("STATUS ").ok_or("no status")?;
    let values = fields
        .split(' ')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    values.try_into().map_err(|_| "status count".into())
}

fn block(io: &mut (impl Read + Write)) -> Result<slos_ipc::stream::Block> {
    use slos_ipc::stream::*;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        let header = ask(io, b"FRAME")?;
        if header == "ERR EMPTY" || header == "ERR STALE" {
            sleep(Duration::from_millis(2));
            continue;
        }
        if header != format!("BLOCK {BYTES}") {
            return Err(format!("bad frame response {header:?}").into());
        }
        let mut raw = [0; BYTES];
        io.read_exact(&mut raw).map_err(|e| {
            format!(
                "FRAME payload elapsed_us={} kind={:?}",
                start.elapsed().as_micros(),
                e.kind()
            )
        })?;
        let b = Block::decode(&raw).ok_or("invalid frame or CRC")?;
        if b.format != Format::Adc12 || b.period_ns != 1_000_000 {
            return Err("source or nominal period".into());
        }
        return Ok(b);
    }
    Err("frame timeout".into())
}

// The lab firmware stops its own acquisition timer. No injection command exists.
fn observe_reset(io: &mut (impl Read + Write), expected: u32) -> Result<()> {
    let start = Instant::now();
    loop {
        if start.elapsed() > Duration::from_secs(7) {
            return Err("no offline transition".into());
        }
        let reply = ask(io, b"HEALTH")?;
        if reply == "ERR OFFLINE" {
            break;
        }
        if !reply.starts_with("PROGRESS ") {
            return Err("bad progress".into());
        }
        sleep(Duration::from_millis(10));
    }
    println!("OFFLINE after {} ms", start.elapsed().as_millis());
    let offline = Instant::now();
    for command in [
        b"FAULT".as_slice(),
        b"BENCH",
        b"OBJECTS",
        b"PROFILE",
        b"CAPTURE",
        b"TIMING",
        b"FRAME",
        b"READ",
        b"KERNEL",
        b"STATUS",
        b"FAULT",
    ] {
        let response = ask(io, command)?;
        let want = if command == b"FAULT" {
            format!("FAULT {expected}")
        } else {
            "ERR OFFLINE".into()
        };
        if response != want {
            return Err(format!("unexpected offline response {response:?}").into());
        }
    }
    println!("FAULT {expected} latched, nine requests offline");
    let mut data = [0; 2048];
    let mut pos = 0;
    while pos < data.len() && offline.elapsed() < Duration::from_secs(3) {
        let n = io.read(&mut data[pos..])?;
        pos += n;
        if data[..pos]
            .windows(b"TG0WDT_SYS_RST".len())
            .any(|w| w == b"TG0WDT_SYS_RST")
        {
            println!(
                "PASS ROM reports TG0WDT_SYS_RST {} ms after OFFLINE",
                offline.elapsed().as_millis()
            );
            return Ok(());
        }
    }
    Err("watchdog reset reason unconfirmed".into())
}

fn kernel(line: &str, lab: bool) -> Result<[u32; 10]> {
    let values = line
        .strip_prefix("KERNEL ")
        .ok_or("no kernel status")?
        .split(' ')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let k: [u32; 10] = values.try_into().map_err(|_| "kernel counter count")?;
    let [
        protected,
        denied,
        changes,
        preempt,
        checks,
        faults,
        restarts,
        audits,
        starts,
        resumed,
    ] = k;
    let want = u32::from(lab);
    if protected != 1
        || denied != 3 * want
        || changes == 0
        || checks == 0
        || faults != want
        || restarts != want
        || audits == 0
        || starts != 1 + want
        || preempt < 2 * want
        || resumed < 2 * want
    {
        return Err(format!("isolation or context switch failure {k:?}").into());
    }
    Ok(k)
}

fn bench(line: &str, lab: bool) -> Result<[u32; 6]> {
    let fields = line
        .strip_prefix("BENCH ")
        .ok_or("no benchmark")?
        .split(' ')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let b: [u32; 6] = fields.try_into().map_err(|_| "benchmark width")?;
    let [denials, calls, peak, samples, latency, over] = b;
    if denials != (if lab { 15 } else { 0 })
        || calls == 0
        || !(1..1000).contains(&peak)
        || samples == 0
        || !(1..1000).contains(&latency)
        || over != 0
    {
        return Err(format!("protection or timing violation {b:?}").into());
    }
    Ok(b)
}

fn objects(line: &str, sync: bool) -> Result<[u32; 7]> {
    let fields = line
        .strip_prefix("OBJECTS ")
        .ok_or("no objects")?
        .split(' ')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let s: [u32; 7] = fields.try_into().map_err(|_| "objects width")?;
    let [copies, peak, sent, received, drops, boost, handoff] = s;
    if (copies > 0 && peak == 0)
        || peak >= 1000
        || sent == 0
        || received == 0
        || drops != 0
        || boost != u32::from(sync)
        || handoff != boost
    {
        return Err(format!("object or DMA counters {s:?}").into());
    }
    Ok(s)
}

fn fields<const N: usize>(io: &mut (impl Read + Write), key: &str) -> Result<[u32; N]> {
    let mut line = ask(io, key.as_bytes())?;
    if key == "CAPTURE" {
        for _ in 0..2 {
            if line != "ERR BUSY" {
                break;
            }
            line = ask(io, key.as_bytes())?;
        }
    }
    println!("{line}");
    let data = line
        .strip_prefix(key)
        .and_then(|s| s.strip_prefix(' '))
        .ok_or("missing fields")?;
    Ok(data
        .split(' ')
        .map(str::parse)
        .collect::<std::result::Result<Vec<u32>, _>>()?
        .try_into()
        .map_err(|_| "field count")?)
}
fn profile(io: &mut (impl Read + Write), sync: bool) -> Result<[u32; 2]> {
    let [gp, rt, pack, audit, ps, as_, idle, latency, cycles] = fields(io, "PROFILE")?;
    if gp > 1000
        || !(1..=1000).contains(&rt)
        || pack == 0
        || audit == 0
        || [ps, as_, idle].iter().any(|s| !(1..16384).contains(s))
        || !(1..1000).contains(&latency)
        || cycles != u32::from(sync)
    {
        return Err("bad profile".into());
    }
    Ok([pack, audit])
}
fn capture(io: &mut (impl Read + Write)) -> Result<[u32; 2]> {
    let [n, a, b, dt, peak, lo, hi] = fields(io, "CAPTURE")?;
    if n < 10
        || a != n.div_ceil(2)
        || b != n / 2
        || !(1..=1600).contains(&peak)
        || lo > hi
        || hi > 4095
        || ((n as u64 - 1) * 800).abs_diff(dt as u64) > 1600
    {
        return Err("ADC double-buffer evidence".into());
    }
    Ok([n, dt])
}
fn timing(io: &mut (impl Read + Write)) -> Result<u32> {
    let [once, repeats, wakes, peak] = fields(io, "TIMING")?;
    if once != 1
        || repeats == 0
        || wakes == 0
        || wakes.abs_diff(repeats.checked_add(1).ok_or("timer count overflow")?) > 1
        || !(1..500).contains(&peak)
    {
        return Err("timer wake failure".into());
    }
    Ok(wakes)
}
// Ordinary mode only. All requests are fixed read-only commands.
fn pressure(mut link: Box<dyn serialport::SerialPort>, id: String) -> Result<()> {
    const N: usize = 265;
    let before = status(&mut link)?;

    let mut bytes = b"HELLO\n".repeat(N);
    bytes.extend_from_slice(b"HEALTH\n");
    let start = Instant::now();
    link.write_all(&bytes)
        .map_err(|e| format!("burst write: {:?}", e.kind()))?;
    sleep(Duration::from_millis(320));
    let pause = start.elapsed().as_micros();
    let mut received = 0usize;
    let mut tail = Vec::new();
    let mut buf = [0u8; 64];
    let mut broken = 0;
    let mut end = false;
    while !end && start.elapsed() < Duration::from_secs(25) {
        let n = match link.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                return Err(format!(
                    "burst complete={received} damaged={broken} partial={} read={:?}",
                    tail.len(),
                    e.kind()
                )
                .into());
            }
        };
        for &b in &buf[..n] {
            if end || tail.len() > 256 {
                return Err(format!("burst overflow after {received} valid lines").into());
            }
            if b == b'\n' {
                if tail == id.as_bytes() {
                    received += 1;
                } else if tail
                    .strip_prefix(b"PROGRESS ")
                    .is_some_and(|s| !s.is_empty() && s.iter().all(u8::is_ascii_digit))
                {
                    end = true;
                } else {
                    broken += 1;
                }
                tail.clear();
            } else {
                tail.push(b);
            }
        }
    }

    let after = status(&mut link)?;
    let irq = after[0].checked_sub(before[0]).ok_or("IRQ regression")?;
    let feeds = after[4].checked_sub(before[4]).ok_or("feed regression")?;
    println!(
        "BURST sent={N} complete={received} damaged={broken} end={} pause_us={pause} elapsed_us={} irq={irq} feeds={feeds} rf=0",
        u8::from(end),
        start.elapsed().as_micros()
    );
    if received != N
        || broken != 0
        || !end
        || irq < 300
        || feeds == 0
        || ask(&mut link, b"HELLO")? != id
    {
        return Err("burst failed".into());
    }
    Ok(())
}

fn main() -> Result<()> {
    let port = std::env::args().nth(1).ok_or("usage: slos-probe PORT")?;
    let mut link = serialport::new(port, 921600)
        .timeout(Duration::from_millis(1200))
        .open()?;
    link.clear(serialport::ClearBuffer::Input)?;
    let id = ask(&mut link, b"HELLO")?;
    println!("{id}");
    let mode = std::env::args().nth(2);
    let blocks = if mode.as_deref() == Some("--soak") {
        2048u64
    } else if mode.as_deref() == Some("--capture") {
        512
    } else {
        16u64
    };
    let experiment = match mode.as_deref() {
        None | Some("--soak" | "--usb-pressure" | "--flow" | "--flow-soak") => "normal",
        Some("--transient") => "transient",
        Some("--isolation") => "isolation",
        Some("--stall") => "stall",
        Some("--breach") => "breach",
        Some("--sync") => "sync",
        Some("--dma") => "dma",
        Some("--capture") => "capture",
        Some("--timer") => "timer",
        Some("--iq") => "iq",
        Some("--phy") => "phy",
        Some("--dump") => "dump",
        Some("--rx") => "rx",
        Some("--ring") => "ring",
        Some(
            "--rate" | "--rate-pressure" | "--rate-closed" | "--rate-early" | "--rate-duplicate"
            | "--rate-timeout" | "--rate-late",
        ) => "rate",
        Some("--delivery" | "--pressure" | "--closed") => "delivery",
        Some("--panic") => "panic",
        _ => return Err("unknown experiment".into()),
    };
    if id
        != format!(
            "SLOS 2 {} gp=0 period=1000 rf=0 mode={experiment}",
            env!("CARGO_PKG_VERSION")
        )
    {
        return Err("unexpected device or protocol".into());
    }

    if matches!(mode.as_deref(), Some("--flow" | "--flow-soak")) {
        return flow::trial(link, id, mode.as_deref() == Some("--flow-soak"));
    }
    if mode.as_deref() == Some("--usb-pressure") {
        return pressure(link, id);
    }
    let closed = matches!(
        mode.as_deref(),
        Some(
            "--closed"
                | "--rate-closed"
                | "--rate-early"
                | "--rate-duplicate"
                | "--rate-timeout"
                | "--rate-late"
        )
    );
    if closed {
        match mode.as_deref() {
            Some("--rate-early") => link.write_all(b"IQMORE\nIQOPEN\n")?,
            Some("--rate-duplicate") => link.write_all(b"IQOPEN\nIQOPEN\n")?,
            Some("--rate-timeout") => {
                link.write_all(b"IQO")?;
                link.flush()?;
                sleep(Duration::from_millis(120));
                link.write_all(b"PEN\n")?;
            }
            Some("--rate-late") => {
                sleep(Duration::from_millis(900));
                link.write_all(b"IQOPEN\n")?;
            }
            _ => {}
        }
        link.flush()?;
        sleep(Duration::from_millis(if experiment == "rate" {
            11200
        } else {
            3200
        }));
        let received = link.bytes_to_read()?;
        if received != 0 {
            return Err(format!("unexpected bytes after closed trial: {received}").into());
        }
        if ask(&mut link, b"HELLO")? != id {
            return Err("closed trial boot mismatch".into());
        }
        println!(
            "CLOSED trial={} unsolicited_bytes=0",
            mode.as_deref().unwrap_or_default()
        );
    }
    let delivered = if matches!(experiment, "delivery" | "rate") && !closed {
        let counts = delivery::receive(
            &mut link,
            matches!(mode.as_deref(), Some("--pressure" | "--rate-pressure")),
            experiment == "rate",
        )?;
        sleep(Duration::from_millis(100));
        if ask(&mut link, b"HELLO")? != id {
            return Err("post-delivery boot mismatch".into());
        }
        Some(counts)
    } else {
        None
    };
    if matches!(experiment, "normal" | "ring" | "delivery" | "rate") {
        delivery::closed(&mut link)?;
        if experiment == "rate" {
            println!("DENIED post_run_open=1 post_run_more=1 malformed=3");
        }
    }
    if matches!(
        experiment,
        "phy" | "dump" | "rx" | "ring" | "delivery" | "rate"
    ) {
        let data = fields::<10>(&mut link, "PHY")?;
        let [
            code,
            rollback,
            initial,
            gates,
            active,
            restored,
            a,
            b,
            c,
            hz,
        ] = data;
        if code != 0
            || rollback != 1
            || initial != 11
            || gates & !0x0078_078f != 0
            || active != 4
            || restored != initial
            || slos_rt::phy::screen([a, b, c], 40_000_000)
                != Ok(slos_rt::phy::Reading {
                    edges: [a, b, c],
                    slow_hz: hz,
                })
            || fields::<10>(&mut link, "PHY")? != data
        {
            return Err("modem preflight failed".into());
        }
    } else if experiment == "normal" && ask(&mut link, b"PHY")? != "ERR DENIED" {
        return Err("unexpected PHY interface".into());
    }
    let mut durations = [0; 5];
    let mut active = 0u32;
    let mut valid = true;
    for (i, key) in ["DUMP", "DUMPBUS", "DUMPMEM", "DUMPMID", "DUMPFAST"]
        .into_iter()
        .enumerate()
    {
        if matches!(experiment, "dump" | "rx" | "ring" | "delivery" | "rate") {
            let d = fields::<11>(&mut link, key)?;
            let [
                state,
                flags,
                rate,
                done,
                elapsed,
                written,
                ci,
                cq,
                rails,
                guard,
                nonzero,
            ] = d;
            durations[i] = elapsed;
            active += u32::from(ci > 0 && cq > 0 && rails == 0);
            let nominal = [64, 64, 64, 26, 13][i];
            valid &= state == 2
                && flags == [3, 15, 463, 463, 463][i]
                && rate == [65536, 65536, 65536, 32768, 0][i]
                && done == 1
                && (nominal - 2..=nominal + 10).contains(&elapsed)
                && written == 1024
                && ci < 1024
                && cq < 1024
                && nonzero <= written
                && rails <= 2 * nonzero
                && ci <= 2 * nonzero
                && cq <= 2 * nonzero
                && guard == 1
                && fields::<11>(&mut link, key)? == d;
        } else if matches!(experiment, "normal" | "phy")
            && ask(&mut link, key.as_bytes())? != "ERR DENIED"
        {
            return Err("unexpected dump interface".into());
        }
    }
    if matches!(experiment, "dump" | "rx" | "ring" | "delivery" | "rate") {
        if !valid || durations[2] <= durations[3] || durations[3] <= durations[4] {
            return Err("dump transaction failed".into());
        }
        println!("Digital windows=5 changing_unclipped_iq={active} rf=0");
    }
    if matches!(experiment, "delivery" | "rate") {
        ring::endurance::delivery(&mut link, delivered, experiment == "rate")?;
    } else if experiment == "ring" {
        ring::check(&mut link)?;
    } else if matches!(experiment, "normal" | "phy" | "dump" | "rx") {
        for key in ring::KEYS.into_iter().chain(ring::EXTRA).chain(ring::LONG) {
            if ask(&mut link, key.as_bytes())? != "ERR DENIED" {
                return Err("unexpected ring interface".into());
            }
        }
    }
    if experiment == "rx" {
        rx::check(&mut link)?;
    } else if matches!(
        experiment,
        "normal" | "phy" | "dump" | "ring" | "delivery" | "rate"
    ) {
        for key in rx::KEYS
            .into_iter()
            .chain(rx::dc::KEYS)
            .chain(rx::gain::KEYS)
        {
            if ask(&mut link, key.as_bytes())? != "ERR DENIED" {
                return Err("unexpected RX interface".into());
            }
        }
    }
    let c0 = if experiment == "capture" {
        Some(capture(&mut link)?)
    } else {
        None
    };
    let host_start = Instant::now();
    let t0 = if experiment == "timer" {
        Some(timing(&mut link)?)
    } else {
        None
    };
    if ask(&mut link, b"FAULT")? != "FAULT 0" {
        return Err("initial fault".into());
    }
    let lab = experiment == "isolation";
    let sync = experiment == "sync";
    let profile0 = profile(&mut link, sync)?;
    let initial_objects = ask(&mut link, b"OBJECTS")?;
    println!("{initial_objects}");
    let o0 = objects(&initial_objects, sync)?;
    let b0 = bench(&ask(&mut link, b"BENCH")?, lab)?;
    if experiment == "dma" {
        let start = Instant::now();
        loop {
            match ask(&mut link, b"FRAME")?.as_str() {
                "ERR STALE" | "ERR EMPTY" if start.elapsed() < Duration::from_secs(2) => {
                    sleep(Duration::from_millis(2))
                }
                "ERR OFFLINE" => break,
                _ => return Err("damaged DMA frame not rejected".into()),
            }
        }
        println!("Damaged frame rejected before BLOCK header");
        return observe_reset(&mut link, 9);
    }
    if let Some(code) = match experiment {
        "stall" => Some(6),
        "panic" => Some(4),
        "breach" => Some(1),
        _ => None,
    } {
        let k = ask(&mut link, b"KERNEL")?;
        println!("{k}");
        kernel(&k, false)?;
        return observe_reset(&mut link, code);
    }
    let retries = match mode.as_deref() {
        None
        | Some(
            "--soak" | "--isolation" | "--sync" | "--capture" | "--timer" | "--iq" | "--phy"
            | "--dump" | "--rx" | "--ring" | "--delivery" | "--pressure" | "--closed" | "--rate"
            | "--rate-pressure" | "--rate-closed" | "--rate-early" | "--rate-duplicate"
            | "--rate-timeout" | "--rate-late",
        ) => 0,
        Some("--transient") => 1,
        _ => return Err("unexpected probe mode".into()),
    };

    let initial_kernel = ask(&mut link, b"KERNEL")?;
    println!("{initial_kernel}");
    let k0 = kernel(&initial_kernel, lab)?;
    let initial = status(&mut link)?;
    if initial[2] != retries {
        return Err(format!("unexpected retry count {initial:?}").into());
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
    for record in 1..=200 {
        sleep(Duration::from_millis(2));
        let next = fresh(&mut link).map_err(|e| format!("record {record}/200: {e}"))?;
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
    let mut frame = block(&mut link).map_err(|e| format!("ADC frame 1: {e}"))?;
    let first_received = Instant::now();
    let begin = frame;
    for index in 1..blocks {
        let next = block(&mut link).map_err(|e| format!("ADC frame {}: {e}", index + 1))?;
        if frame.first.checked_add(32) != Some(next.first)
            || next.start_us <= frame.start_us
            || next.gaps != begin.gaps
            || next.dropped_blocks != begin.dropped_blocks
        {
            return Err(format!("stream gap at {} to {}", frame.first, next.first).into());
        }
        frame = next;
    }
    let host_us = first_received.elapsed().as_micros();
    if let Some([n, dt]) = c0 {
        let [m, end] = capture(&mut link)?;
        let wall = host_start.elapsed().as_micros();
        let samples = u64::from(m.checked_sub(n).ok_or("capture regression")?) * 40;
        let duration = u64::from(end.wrapping_sub(dt));
        if samples < 800_000
            || duration.abs_diff(samples * 20) > 1600
            || wall.abs_diff(duration as u128) > duration as u128 / 50
        {
            return Err("capture timing".into());
        }
        println!("ADC samples={samples} capture_us={duration} host_us={wall}");
    }
    if let Some(t) = t0
        && timing(&mut link)?.wrapping_sub(t) < 100
    {
        return Err("timer stalled".into());
    }
    let p1 = profile(&mut link, sync)?;
    for i in 0..2 {
        if !(1..=i32::MAX as u32).contains(&p1[i].wrapping_sub(profile0[i])) {
            return Err("runtime not advancing".into());
        }
    }
    let line = ask(&mut link, b"OBJECTS")?;
    println!("{line}");
    let o1 = objects(&line, sync)?;
    if o1[0].wrapping_sub(o0[0]) != blocks as u32
        || [2, 3]
            .iter()
            .any(|&i| !(1..=i32::MAX as u32).contains(&o1[i].wrapping_sub(o0[i])))
    {
        return Err("DMA or queue progress mismatch".into());
    }
    let end = status(&mut link)?;
    let line = ask(&mut link, b"BENCH")?;
    println!("{line}");
    let b1 = bench(&line, lab)?;
    if ask(&mut link, b"FAULT")? != "FAULT 0"
        || [1, 3]
            .iter()
            .any(|&i| !(1..=i32::MAX as u32).contains(&b1[i].wrapping_sub(b0[i])))
    {
        return Err("stale benchmark or fatal fault".into());
    }
    let final_kernel = ask(&mut link, b"KERNEL")?;
    println!("{final_kernel}");
    let k1 = kernel(&final_kernel, lab)?;
    if sync && k1[3] == 0 {
        return Err("missing preemption".into());
    }
    for i in [2, 4, 7] {
        let diff = k1[i].wrapping_sub(k0[i]);
        if diff == 0 || diff > i32::MAX as u32 {
            return Err("kernel progress failure".into());
        }
    }
    for i in [0, 1, 4] {
        if end[i].wrapping_sub(initial[i]) == 0 {
            return Err("stalled job or watchdog".into());
        }
    }
    if end[2] != retries || end[3] == 0 || end[3] >= 1000 {
        return Err("retry or ISR timing fault".into());
    }
    let span = frame.start_us - begin.start_us;
    println!("host_receive_us={host_us} board_span_us={span}");
    // Delivery time includes USB and FIFO backlog. Only compare long runs.
    if blocks == 2048 && host_us.abs_diff(span as u128) > span as u128 / 50 {
        return Err("host clock divergence >2%".into());
    }
    if span.abs_diff((blocks - 1) * 32_000) > 500 {
        return Err("stream phase drift".into());
    }
    let final_sample = fresh(&mut link)?;
    if end[5] >= 500
        || frame.gaps != retries
        || final_sample.missed != retries
        || final_sample.max_late >= 500
        || prev.missed != u32::from(retries != 0)
        || prev.max_late >= 500
    {
        return Err("missed deadline".into());
    }
    println!(
        "{blocks} ADC frames OK first={} span_us={} dropped_blocks={} gaps={} IRQ={} packed={} retries={} peak_us={} feeds={}",
        begin.first, span, frame.dropped_blocks, frame.gaps, end[0], end[1], end[2], end[3], end[4]
    );
    println!(
        "max interval error_us={} missed={}",
        end[5], final_sample.missed
    );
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

#[test]
fn require_both_pms_probes_and_resumed_frames() {
    let valid = "KERNEL 1 3 500 2 501 1 1 20 2 2";
    assert!(kernel(valid, true).is_ok());
    assert!(kernel(valid, false).is_err());
    for bad in [
        "KERNEL 1 1 500 2 501 1 1 20 2 2",
        "KERNEL 1 3 500 2 501 1 1 20 2 0",
        "KERNEL 1 3 500 2 501 1 1 20 1 2",
        "KERNEL 0 3 500 2 501 1 1 20 2 2",
        "ERR OFFLINE",
    ] {
        assert!(kernel(bad, true).is_err())
    }
}
#[test]
fn reject_partial_or_expired_benchmarks() {
    let line = "BENCH 15 200 7 100 42 0";
    assert!(bench(line, true).is_ok());
    assert!(bench(line, false).is_err());
    for bad in [
        "BENCH 7 200 7 100 42 0",
        "BENCH 15 0 7 100 42 0",
        "BENCH 15 200 7 100 42 1",
        "BENCH 15 200 7 100 1000 0",
        "BENCH 15 200 7 100 42",
        "ERR OFFLINE",
    ] {
        assert!(bench(bad, true).is_err());
    }
}
#[test]
fn require_dma_and_handoff_evidence() {
    assert!(objects("OBJECTS 16 10 30 29 0 1 1", true).is_ok());
    for s in [
        "OBJECTS 16 0 30 29 0 1 1",
        "OBJECTS 16 1000 30 29 0 1 1",
        "OBJECTS 16 10 30 29 0 1 0",
        "OBJECTS 16 10 30 29 1 1 1",
        "OBJECTS 16 10 30 29 0 0 0",
        "ERR OFFLINE",
    ] {
        assert!(objects(s, true).is_err())
    }
}

#[cfg(test)]
mod diagnostics {
    use super::*;
    struct Link<'a>(&'a [u8]);
    impl Read for Link<'_> {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(b)
        }
    }
    impl Write for Link<'_> {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn partial_reply_reports_offset() {
        let e = ask(&mut Link(b"DA"), b"READ").unwrap_err().to_string();
        assert!(e.contains("command=READ phase=reply bytes=2"));
    }
    #[test]
    fn bank_counts_and_cadence() {
        assert!(capture(&mut Link(b"ERR BUSY\nCAPTURE 11 6 5 8000 831 0 4095\n")).is_ok());
        assert!(
            capture(&mut Link(
                b"ERR BUSY\nERR BUSY\nERR BUSY\nCAPTURE 11 6 5 8000 831 0 4095\n"
            ))
            .is_err()
        );
        assert_eq!(
            capture(&mut Link(b"CAPTURE 11 6 5 8000 831 0 4095\n")).unwrap(),
            [11, 8000]
        );
        for line in [
            "11 5 6 8000 831 0 4095",
            "11 6 5 6000 831 0 4095",
            "11 6 5 8000 1601 0 4095",
            "11 6 5 8000 831 0 4096",
            "11 6 5 8000 831 7 6",
            "11 6 5 8000 831 7",
        ] {
            let reply = format!("CAPTURE {line}\n");
            assert!(capture(&mut Link(reply.as_bytes())).is_err());
        }
    }
    #[test]
    fn profile_requires_matching_experiment_and_valid_stack() {
        let line = b"PROFILE 0 55 10 22 800 608 2128 51 1\n";
        assert_eq!(profile(&mut Link(line), true).unwrap(), [10, 22]);
        assert!(profile(&mut Link(line), false).is_err());
        assert!(profile(&mut Link(b"PROFILE 0 55 10 22 800 608 16384 51 1\n"), true).is_err());
    }
    #[test]
    fn invalid_timer_counts_are_rejected() {
        assert_eq!(timing(&mut Link(b"TIMING 1 308 309 26\n")).unwrap(), 309);
        assert!(timing(&mut Link(b"TIMING 1 4294967295 1 26\n")).is_err());
        assert!(timing(&mut Link(b"TIMING 2 308 309 26\n")).is_err());
        assert!(timing(&mut Link(b"TIMING 1 308 300 26\n")).is_err());
    }
}
