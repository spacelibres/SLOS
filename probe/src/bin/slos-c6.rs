//! Host acceptance for the RAM-only XIAO C6 port. Never persist samples.
#[path = "slos-c6/mac.rs"]
mod mac;
use slos_ipc::stream::{BYTES, Block, COUNT, Format};
use std::{
    io::{self, Read, Write},
    thread::sleep,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn line(p: &mut impl Read) -> Result<String> {
    let mut result = Vec::new();
    for _ in 0..208 {
        let mut byte = [0];
        p.read_exact(&mut byte)?;
        if byte[0] == b'\n' {
            return Ok(String::from_utf8(result)?.trim_end().into());
        }
        result.push(byte[0]);
    }
    Err("oversized result".into())
}
fn request(p: &mut (impl Read + Write), cmd: &[u8; 5]) -> Result<String> {
    p.write_all(cmd)?;
    line(p)
}
fn stats(p: &mut (impl Read + Write)) -> Result<[u32; 6]> {
    let reply = request(p, b"SLOS!")?;
    let body = reply
        .strip_prefix("STAT ")
        .and_then(|s| s.strip_suffix(" rf=0"))
        .ok_or("unexpected status")?;
    let mut fields = body.split_whitespace();
    let mut out = [0; 6];
    for v in &mut out {
        *v = fields.next().ok_or("short status")?.parse()?;
    }
    let [seq, _, peak, jitter, blocks, fed] = out;
    if fields.next().is_some()
        || peak == 0
        || peak >= 1000
        || jitter >= 500
        || blocks > seq / 32
        || fed > seq
        || seq - fed > 34
    {
        return Err("invalid audit".into());
    }
    Ok(out)
}

fn check_frame(buf: &[u8; BYTES], prev: Option<&Block>) -> Result<Block> {
    let b = Block::decode(buf).ok_or("bad CRC or frame")?;
    if b.format != Format::Adc12
        || b.period_ns != 1_000_000
        || b.first == 0
        || b.start_us == 0
        || b.dropped_blocks != 0
        || b.gaps != 0
        || b.words.iter().any(|&v| v > 4095)
    {
        return Err("invalid D0 block".into());
    }
    if let Some(p) = prev
        && (p.first.checked_add(COUNT as u64) != Some(b.first)
            || p.start_us
                .checked_add(32_000)
                .is_none_or(|t| t.abs_diff(b.start_us) > 500))
    {
        return Err(format!(
            "discontinuity after {}: next={} dt_us={}",
            p.first,
            b.first,
            b.start_us.abs_diff(p.start_us)
        )
        .into());
    }
    Ok(b)
}
// Target phase four of a 32-sample block. A status read near the last
// tick can race the next drain before the first USB request is serviced.
fn pause_ms(seq: u32) -> u64 {
    150 + u64::from((36 - (seq % 32 + 150) % 32) % 32)
}
fn run(p: &mut (impl Read + Write), n: u32) -> Result<()> {
    for cmd in [b"SLOS-", b"SLOST", b"SLOSW"] {
        if request(p, cmd)? != "DENY" {
            return Err("unexpected command acceptance".into());
        }
    }
    let before = stats(p)?;
    sleep(Duration::from_millis(pause_ms(before[0])));
    let start = stats(p)?;
    if start[0] % 32 >= 16 || start[4] != start[0] / 32 {
        return Err("status too close to a drain boundary".into());
    }
    if start[0]
        .checked_sub(before[0])
        .is_none_or(|d| !(140..=350).contains(&d))
        || start[1] == before[1]
        || start[5] <= before[5]
    {
        return Err("no independent progress during pause".into());
    }
    let mut old = None;
    let mut witness: Option<u32> = None;
    let mut board = 0;
    let mut host = Instant::now();
    let mut first = 0;
    let mut last_time = 0;
    let mut last_arrival = None;
    let mut worst_gap = 0;
    let mut worst_request = 0;
    let mut long_gaps = 0;
    let mut late_requests = 0;
    for i in 0..n {
        let sent = Instant::now();
        p.write_all(b"SLOS+")?;
        let mut buf = [0; BYTES];
        p.read_exact(&mut buf)?;
        let mut reply = [0; 4];
        p.read_exact(&mut reply)?;
        let digest = u32::from_le_bytes(reply);
        let arrival = Instant::now();
        let pending = arrival.duration_since(sent).as_micros();
        worst_request = worst_request.max(pending);
        late_requests += u32::from(pending > 48_000);
        if let Some(prev) = last_arrival {
            let gap = arrival.duration_since(prev).as_micros();
            worst_gap = worst_gap.max(gap);
            long_gaps += u32::from(gap > 48_000);
        }
        last_arrival = Some(arrival);
        let b = check_frame(&buf, old.as_ref()).map_err(|e| {
            format!("frame {i}, max_gap_us={worst_gap}, max_request_us={worst_request}: {e}")
        })?;
        if let Some(mut state) = witness {
            for (k, adc) in b.words.iter().enumerate() {
                let seq = (b.first as u32).wrapping_add(k as u32);
                state = state.rotate_left(7).wrapping_add(seq) ^ (*adc | (*adc << 16));
            }
            if state != digest {
                return Err("LP audit diverged".into());
            }
        }
        witness = Some(digest);
        if i == 0 {
            host = arrival;
            if b.first != u64::from(start[4]) * 32 + 1 {
                return Err("first ADC block skipped after status".into());
            }
            board = b.start_us;
            first = b.first;
        }
        last_time = b.start_us;
        old = Some(b);
    }
    let elapsed = u64::try_from(host.elapsed().as_micros())?;
    let span = last_time.checked_sub(board).ok_or("time order")?;
    let end = stats(p)?;
    let failures = audit(start, end, n, first, span, elapsed);
    println!(
        "HOST frames={n} max_gap_us={worst_gap} max_request_us={worst_request} gaps_gt48ms={long_gaps} requests_gt48ms={late_requests} block_delta={} span_error_us={} clock_difference_us={} failed={}",
        end[4].wrapping_sub(start[4]),
        span.abs_diff(u64::from(n - 1) * 32000),
        span.abs_diff(elapsed),
        failures.len()
    );
    if !failures.is_empty() {
        return Err(format!("audit failed: {}", failures.join(", ")).into());
    }
    println!(
        "PASS C6 adc_frames={n} samples={} lp_recomputed={} first={first} span_us={span} host_us={elapsed} audited={} peak_us={} jitter_us={} pause_progress={} denied=3 gaps=0 rf=0",
        n * 32,
        (n - 1) * 32,
        end[0],
        end[2],
        end[3],
        start[0] - before[0]
    );
    Ok(())
}

// Keep all previously enforced conditions, but report simultaneous failures.
fn audit(
    start: [u32; 6],
    end: [u32; 6],
    n: u32,
    first: u64,
    span: u64,
    elapsed: u64,
) -> Vec<&'static str> {
    [
        ("board span", span.abs_diff(u64::from(n - 1) * 32_000) > 500),
        ("host span", elapsed.abs_diff(span) > 100_000),
        (
            "LP behind",
            first
                .checked_add(u64::from(n) * 32 - 1)
                .is_none_or(|last| u64::from(end[0]) < last),
        ),
        ("drained blocks", end[4].checked_sub(start[4]) != Some(n)),
        ("watchdog progress", end[5] <= start[5]),
        ("digest progress", end[1] == start[1]),
        (
            "stale first",
            first.saturating_add(31) <= u64::from(start[0]),
        ),
    ]
    .into_iter()
    .filter_map(|(reason, failed)| failed.then_some(reason))
    .collect()
}

fn inspect(row: &str, index: usize) -> Result<bool> {
    let fields = row
        .strip_prefix("C6D ")
        .and_then(|s| s.strip_suffix(" rf=0"))
        .ok_or("wrong C6D record")?;
    let mut words = fields.split_whitespace();
    let mut values = [0u32; 11];
    for value in &mut values {
        *value = words.next().ok_or("short dump")?.parse()?;
    }
    let (n, div, time) = [
        (1024, 3, 60..=72),
        (1024, 3, 60..=72),
        (1024, 1, 23..=34),
        (1024, 0, 11..=21),
        (4096, 3, 252..=266),
    ]
    .get(index)
    .ok_or("extra trial")?
    .clone();
    let [
        stage,
        ready,
        lanes,
        src,
        us,
        written,
        di,
        dq,
        rails,
        nonzero,
        outside,
    ] = values;
    if words.next().is_some()
        || stage != 3
        || ready & 0x7ffff != n | (div << 15)
        || lanes & 0x1ffffff != 794688
        || src & 0x78000 != 15 << 15
        || !time.contains(&us)
        || written != n
        || outside != 0
        || di >= n
        || dq >= n
        || rails > 2 * nonzero.min(n)
        || nonzero > n
        || di.max(dq) > 2 * nonzero
    {
        return Err("bad dump or bank guard".into());
    }
    Ok(di > 0 && dq > 0 && rails == 0)
}

fn dump(p: &mut (impl Read + Write)) -> Result<()> {
    let mut reference = Vec::new();
    let mut changing = 0;
    for pass in 0..2 {
        p.write_all(b"SLOSD")?;
        for i in 0..5 {
            let row = line(p)?;
            let active = inspect(&row, i)?;
            if pass == 0 {
                changing += u32::from(active);
                println!("{row}");
                reference.push(row);
            } else if row != reference[i] {
                return Err("unstable dump summary".into());
            }
        }
    }
    println!("DIGITAL windows=5 written=8192 changing_unclipped={changing} outside=0 rf=0");
    Ok(())
}

fn paths(p: &mut (impl Read + Write)) -> Result<()> {
    let mut reference = Vec::new();
    for pass in 0..2 {
        p.write_all(b"SLOSP")?;
        for i in 0..22 {
            let row = line(p)?;
            slos_rt::c6_path::negative_control(&row, i).ok_or("unexpected path observation")?;
            if pass == 0 {
                println!("{row}");
                reference.push(row);
            } else if row != reference[i] {
                return Err("unstable path summary".into());
            }
        }
    }
    println!("PATH trials=22 completed=7 timeouts=15 written=7168 nonzero=0 outside=0 rf=0");
    Ok(())
}

fn clocks(p: &mut (impl Read + Write)) -> Result<()> {
    let mut frozen = Vec::new();
    for pass in 0..2 {
        p.write_all(b"SLOSC")?;
        for i in 0..36 {
            let row = line(p)?;
            if pass == 0 {
                println!("{row}");
                frozen.push(row);
            } else if frozen[i] != row {
                return Err("unstable clock evidence".into());
            }
        }
    }
    let delta = slos_rt::c6_path::clock_controls(frozen.iter().map(String::as_str))
        .ok_or("changed clock controls")?;
    let delta = delta.map(|d| d.to_string()).join(",");
    println!("CLOCK windows=36 written=64512 nonzero=0 delta_us={delta} rf=0");
    Ok(())
}

fn sense(p: &mut (impl Read + Write)) -> Result<()> {
    let mut frozen = Vec::new();
    for pass in 0..2 {
        p.write_all(b"SLOSR")?;
        for i in 0..8 {
            let row = line(p)?;
            if pass == 0 {
                println!("{row}");
                frozen.push(row);
            } else if frozen[i] != row {
                return Err("unstable sense evidence".into());
            }
        }
    }
    slos_rt::c6_path::sense_controls(frozen.iter().map(String::as_str))
        .ok_or("changed estimator evidence")?;
    println!("SENSE timeouts=8 written=8192 nonzero=0 rf=0");
    Ok(())
}

fn handoff(p: &mut (impl Read + Write)) -> Result<()> {
    let rows = frozen(p, slos_rt::relay::ROWS + 18)?;
    let a = slos_rt::relay::online(rows.iter().map(String::as_str))
        .ok_or("invalid LP relay or handoff")?;
    p.write_all(b"SLOSF")?;
    let mut totals = [0u32; 3];
    for j in 0..16 {
        let at = match j {
            0..=7 => 8 + j,
            8..=13 => 16 + j,
            _ => j,
        };
        let proof = if j >= 14 {
            Some(rows[32 + j].as_str())
        } else {
            None
        };
        let batch = (0..8).map(|_| line(p)).collect::<Result<Vec<_>>>()?;
        let count =
            slos_rt::relay::check_window(j, &rows[at], proof, batch.iter().map(String::as_str))
                .ok_or_else(|| format!("invalid filtered window {j}"))?;
        totals[if j < 8 {
            0
        } else if j < 14 {
            1
        } else {
            2
        }] += count;
    }
    if request(p, b"SLOSF")? != "DENY" {
        return Err("window replay".into());
    }
    let [live, synthetic, recovered] = totals;
    println!(
        "WINDOW batches=64 live={live} synthetic={synthetic} recovery={recovered} replay=denied rf=0"
    );
    let [n, w, t, peak, margin] = a.capture;
    println!(
        "RELAY segments={n} words={w} elapsed_us={t} peak_us={peak} margin_words={margin} generated={} received={} dropped={} offer_us={} synthetic={} rf=0",
        a.generated, a.received, a.dropped, a.peak_us, a.synthetic
    );
    Ok(())
}

fn cycle(p: &mut (impl Read + Write)) -> Result<()> {
    let rows = frozen(p, 84)?;
    let report = slos_rt::c6_signal::verify(rows.iter().map(String::as_str))
        .ok_or("invalid circular evidence")?;
    let [a, b, c] = report.positions;
    let [x, y, z] = report.elapsed;
    println!(
        "CYCLE windows=84 varying=24 wraps=672 positions={a},{b},{c} elapsed_us={x},{y},{z} rf=0"
    );
    Ok(())
}

fn frozen(p: &mut (impl Read + Write), count: usize) -> Result<Vec<String>> {
    let mut frozen = Vec::new();
    for pass in 0..2 {
        p.write_all(b"SLOSR")?;
        for i in 0..count {
            let row = line(p)?;
            if pass == 0 {
                println!("{row}");
                frozen.push(row);
            } else if frozen[i] != row {
                return Err("unstable receive evidence".into());
            }
        }
    }
    Ok(frozen)
}

fn domain(p: &mut (impl Read + Write)) -> Result<()> {
    use slos_rt::c6_domain::{PHASES, RECORDS, verify};
    let rows = frozen(p, PHASES * RECORDS * 3)?;
    let report = verify(rows.iter().map(String::as_str)).ok_or("invalid estimator observations")?;
    println!("{}", report.summary());
    Ok(())
}
fn bus(p: &mut (impl Read + Write)) -> Result<()> {
    let frozen = frozen(p, 32)?;
    let report = slos_rt::c6_path::mapped_controls(frozen.iter().map(String::as_str))
        .ok_or("changed RX bus evidence")?;
    println!(
        "BUS estimator_timeouts=32 written={} varying_windows=8 varying_words={} i_changes={} q_changes={} i_span={} q_span={} rf=0",
        report.written,
        report.varying_words,
        report.changes[0],
        report.changes[1],
        report.max_span[0],
        report.max_span[1]
    );
    Ok(())
}

fn gate(p: &mut (impl Read + Write)) -> Result<()> {
    let mut frozen = Vec::new();
    for pass in 0..2 {
        p.write_all(b"SLOSR")?;
        for i in 0..26 {
            let row = line(p)?;
            if pass == 0 {
                println!("{row}");
                frozen.push(row);
            } else if frozen[i] != row {
                return Err("unstable gate evidence".into());
            }
        }
    }
    slos_rt::c6_path::gate_controls(frozen.iter().map(String::as_str))
        .ok_or("changed estimator evidence")?;
    println!(
        "GATE estimator_timeouts=26 dump_timeouts=15 written=11264 constant_nonzero=5120 changes=0 rf=0"
    );
    Ok(())
}

fn pause_trial(p: &mut (impl Read + Write)) -> Result<()> {
    let before = stats(p)?;
    let started = Instant::now();
    p.write_all(b"SLOSQ")?;
    p.flush()?;
    sleep(Duration::from_millis(2200));
    let held = started.elapsed().as_micros();
    for i in 0..4096u32 {
        let mut buf = [0; 192];
        p.read_exact(&mut buf)?;
        if buf[..4] != i.to_le_bytes() || buf[4..].iter().any(|&b| b != (i as u8 ^ 0xa5)) {
            return Err(format!("broken synthetic record {i}").into());
        }
    }
    let proof = line(p)?;
    let m = proof
        .strip_prefix("PAUSE ")
        .and_then(|s| s.strip_suffix(" rf=0"))
        .ok_or("no endpoint audit")?
        .split_whitespace()
        .map(str::parse::<u64>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let [us, ack, feed]: [u64; 3] = m.try_into().map_err(|_| "bad endpoint audit")?;
    let after = stats(p)?;
    println!(
        "USB records=4096 bytes=786432 held_us={held} blocked_us={us} lp_acks={ack} feeds={feed} start={} end={} rf=0",
        before[0], after[0]
    );
    if !(1_000_000..=5_000_000).contains(&us)
        || ack.abs_diff(us / 1000) > 2
        || feed > 200
        || ack.abs_diff(feed * 32) > 33
        || u64::from(after[0].checked_sub(before[0]).ok_or("restart")?) < ack
        || after[4]
            .checked_sub(before[4])
            .is_none_or(|x| u64::from(x) < feed)
        || request(p, b"SLOSQ")? != "DENY"
    {
        return Err("unproven stall isolation or rearm".into());
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("expected port")?;
    let opt = args.next();
    let mode = match opt.as_deref() {
        None | Some("--soak") => "normal",
        Some("--dump") => "dump",
        Some("--mac") => "mac",
        Some("--drift") => "drift",
        Some("--dsss") => "dsss",
        Some("--wifi") => "wifi",
        Some("--phy") => "phy",
        Some("--synth") => "synth",
        Some("--gain") => "gain",
        Some("--gain6") => "gain6",
        Some("--table6") => "table6",
        Some("--ref6") => "ref6",
        Some("--cold6") => "cold6",
        Some("--clock6") => "clock6",
        Some("--agc6") => "agc6",
        Some("--sync6") => "sync6",
        Some("--ckgen6") => "ckgen6",
        Some("--hold6") => "hold6",
        Some("--live6") => "live6",
        Some("--free6") => "free6",
        Some("--fe6") => "fe6",
        Some("--analog6") => "analog6",
        Some("--index6") => "index6",
        Some("--reverse6") => "reverse6",
        Some("--bbadc6") => "bbadc6",
        Some("--rate6") => "rate6",
        Some("--rfpath6") => "rfpath6",
        Some("--aux6") => "aux6",
        Some("--edge6") => "edge6",
        Some("--flip6") => "flip6",
        Some("--speed6") => "speed6",
        Some("--pace6") => "pace6",
        Some("--stream6") => "stream6",
        Some("--noise6") => "noise6",
        Some("--sdm6") => "sdm6",
        Some("--track6") => "track6",
        Some("--cfg6") => "cfg6",
        Some("--rfsel6") => "rfsel6",
        Some("--pbus6") => "pbus6",
        Some("--gaincode6") => "gaincode6",
        Some("--iqctrl6") => "iqctrl6",
        Some("--iqstep6") => "iqstep6",
        Some("--bbread6") => "bbread6",
        Some("--bbseq6") => "bbseq6",
        Some("--bbrev6") => "bbrev6",
        Some("--retained") => "retained",
        Some("--buf6") => "buf6",
        Some("--ready6") => "ready6",
        Some("--queue6") => "queue6",
        Some("--beacon6") => "beacon6",
        Some("--auto6") => "auto6",
        Some("--swap6") => "swap6",
        Some("--direct6") => "direct6",
        Some("--preset6") => "preset6",
        Some("--quiet6") => "quiet6",
        Some("--split6") => "split6",
        Some("--tap6") => "tap6",
        Some("--meter6") => "meter6",
        Some("--span6") => "span6",
        Some("--usb") => "usb",
        Some("--handoff") => "handoff",
        Some("--cycle") => "cycle",
        Some("--domain") => "domain",
        Some("--bus") => "bus",
        Some("--gate") => "gate",
        Some("--sense") => "sense",
        Some("--clock") => "clock",
        Some("--path") => "path",
        Some("--stall") => "stall",
        _ => return Err("unknown option".into()),
    };
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let mut dev = serialport::new(path, 921600)
        .timeout(Duration::from_millis(1200))
        .open()?;
    let p = &mut dev;
    // live6 uses ckgen6's transport with its own handshake and RX controls.
    let image_mode = mode;
    let index = matches!(image_mode, "index6" | "reverse6");
    let adc = matches!(
        image_mode,
        "bbadc6" | "rate6" | "speed6" | "pace6" | "edge6" | "flip6"
    );
    if image_mode == "retained" {
        let reply = request(p, b"S64R?")?;
        if reply != format!("SLOS C6 {} retained rf=0", env!("CARGO_PKG_VERSION")) {
            return Err("retained image mismatch".into());
        }
        println!("{reply}");
        let row = line(p)?;
        println!("{row}");
        slos_rt::c6_rfpath::verify(&row, 0).ok_or("invalid retained snapshot")?;
        return Ok(());
    }
    let rfpath = image_mode == "rfpath6";
    let iq = matches!(image_mode, "iqctrl6" | "iqstep6");
    let switches = matches!(
        image_mode,
        "aux6" | "cfg6" | "rfsel6" | "track6" | "sdm6" | "noise6" | "stream6" | "pace6"
    );
    let pbus = switches || image_mode == "pbus6";
    let gaincode = pbus || image_mode == "gaincode6";
    let digital = iq || gaincode || image_mode == "bbread6";
    let sequence = matches!(image_mode, "bbseq6" | "bbrev6");
    let clock_trial = digital
        || sequence
        || rfpath
        || adc
        || index
        || matches!(image_mode, "free6" | "fe6" | "analog6");
    let live = image_mode == "live6" || clock_trial;
    let mode = if live { "ckgen6" } else { mode };
    // Startup-only sweeps precede the command loop. Bound the extra
    // wait to this one handshake, never to the stream or MAC tests.
    if mode == "split6" {
        p.set_timeout(Duration::from_secs(10))?;
    }
    if matches!(
        mode,
        "beacon6" | "queue6" | "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6"
    ) {
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let name = input.trim_end_matches(['\r', '\n']).as_bytes();
        if !(1..=32).contains(&name.len()) || name.iter().all(|v| *v == 0) {
            return Err("invalid network name".into());
        }
        let mut packet = [0u8; 33];
        packet[0] = name.len() as u8;
        packet[1..=name.len()].copy_from_slice(name);
        if request(p, b"S49B?")? != format!("READY SLOS {} {image_mode}", env!("CARGO_PKG_VERSION"))
        {
            return Err("target rejected".into());
        }
        p.write_all(&packet)?;
        packet.fill(0);
        sleep(Duration::from_secs(3));
    }
    let hello = request(p, b"SLOS?")?;
    if mode == "split6" {
        p.set_timeout(Duration::from_millis(1200))?;
    }
    if hello
        != format!(
            "SLOS C6 {} {image_mode} 1000 rf=0",
            env!("CARGO_PKG_VERSION")
        )
    {
        if switches
            && hello.len() == 12
            && hello.starts_with("RFSTOP ")
            && matches!(hello.as_bytes()[7], b'H' | b'M' | b'X' | b'W' | b'P' | b'E')
            && hello.as_bytes()[8..].iter().all(u8::is_ascii_digit)
        {
            return Err(hello.into());
        }
        if hello.starts_with("SLOS C6 ") || hello == "EXPIRED" || hello == "DENY" {
            return Err("wrong image or stale record".into());
        }
        return Err(format!(
            "unrecognized hello ({} bytes, boot={}, panic={})",
            hello.len(),
            hello.contains("boot:") || hello.contains("ESP-ROM"),
            hello.contains("panic")
        )
        .into());
    }
    println!("{hello}");
    if index {
        for i in 1..=2u8 {
            let cmd = [b'S', b'6', b'2', b'I', b'0' + i];
            let row = request(p, &cmd)?;
            if request(p, &cmd)? != row
                || slos_rt::c6_index::verify(&row, image_mode, usize::from(i)).is_none()
            {
                return Err("RX index change or restore".into());
            }
            println!("{row}");
        }
    } else if mode != "stall" && request(p, b"S62I1")? != "DENY" {
        return Err("unexpected index controls".into());
    }
    let mut adc_rows = Vec::new();
    if adc {
        for i in 1..=2u8 {
            let cmd = [b'S', b'6', b'3', b'A', b'0' + i];
            let row = request(p, &cmd)?;
            if request(p, &cmd)? != row {
                return Err("unstable BBADC record".into());
            }
            let checked = slos_rt::c6_bbadc::verify(&row, image_mode, usize::from(i))
                .ok_or("ADC rate or restoration")?;
            adc_rows.push(checked);
            println!("{row}");
        }
    } else if mode != "stall" && request(p, b"S63A1")? != "DENY" {
        return Err("unexpected ADC controls".into());
    }
    if rfpath {
        let mut path = Vec::new();
        for i in 0..5u8 {
            let cmd = [b'S', b'6', b'4', b'P', b'0' + i];
            let row = request(p, &cmd)?;
            if request(p, &cmd)? != row {
                return Err("unstable receive path record".into());
            }
            println!("{row}");
            path.push(
                slos_rt::c6_rfpath::verify(&row, usize::from(i)).ok_or("analog control pair")?,
            );
        }
        if !slos_rt::c6_rfpath::check(path.try_into().map_err(|_| "path length")?) {
            return Err("analog controls changed".into());
        }
    } else if mode != "stall" && request(p, b"S64P0")? != "DENY" {
        return Err("unexpected analog bank access".into());
    }
    let mut gates = Vec::new();
    if sequence {
        for i in 0..4u8 {
            let mut rows = [String::new(), String::new()];
            for (row, op) in rows.iter_mut().zip(*b"GI") {
                let cmd = [b'S', b'6', b'5', op, b'0' + i];
                *row = request(p, &cmd)?;
                println!("{row}");
                if request(p, &cmd)? != *row {
                    return Err("unstable BB sequence".into());
                }
            }
            gates.push(
                slos_rt::c6_bbseq::verify(
                    rows.each_ref().map(String::as_str),
                    image_mode,
                    i as usize,
                )
                .ok_or("unexpected gate sequence or restoration")?,
            );
        }
    } else if mode != "stall"
        && (request(p, b"S65G0")? != "DENY" || request(p, b"S65I0")? != "DENY")
    {
        return Err("unexpected BB sequence".into());
    }
    let mut iq_rows = Vec::new();
    if iq {
        for i in 1..=2u8 {
            let cmd = [b'S', b'6', b'7', b'I', b'0' + i];
            let line = request(p, &cmd)?;
            println!("{line}");
            if request(p, &cmd)? != line {
                return Err("unstable RX IQ".into());
            }
            iq_rows.push(
                slos_rt::c6_iq_trial::verify(&line, image_mode, i.into())
                    .ok_or("RX IQ transition or restore")?,
            );
        }
    } else if mode != "stall" && request(p, b"S67I1")? != "DENY" {
        return Err("unexpected RX IQ access".into());
    }
    if matches!(image_mode, "edge6" | "flip6") {
        for i in 1..=2u8 {
            let cmd = [b'S', b'7', b'7', b'E', b'0' + i];
            let row = request(p, &cmd)?;
            println!("{row}");
            if request(p, &cmd)? != row
                || slos_rt::c6_edge::verify(&row, image_mode, i.into()).is_none()
            {
                return Err("ADC pulse or restoration".into());
            }
        }
    } else if mode != "stall" && request(p, b"S77E1")? != "DENY" {
        return Err("unexpected ADC pulse access".into());
    }
    if matches!(
        image_mode,
        "stream6" | "speed6" | "pace6" | "edge6" | "flip6"
    ) {
        let mut valid = true;
        for i in 0..4u8 {
            let cmd = [b'S', b'7', b'5', b'F', b'0' + i];
            let line = request(p, &cmd)?;
            println!("{line}");
            valid &=
                request(p, &cmd)? == line && slos_rt::c6_stream::parse(&line, i.into()).is_some();
        }
        if !valid {
            return Err("invalid stream receipt".into());
        }
    } else if mode != "stall" && request(p, b"S75F0")? != "DENY" {
        return Err("unexpected stream access".into());
    }
    if matches!(image_mode, "noise6" | "stream6" | "pace6") {
        for i in 0..4u8 {
            let cmd = [b'S', b'7', b'4', b'N', b'0' + i];
            let line = request(p, &cmd)?;
            println!("{line}");
            if request(p, &cmd)? != line || slos_rt::c6_noise::parse(&line, i.into()).is_none() {
                return Err("invalid noise control or observation".into());
            }
        }
    } else if mode != "stall" && request(p, b"S74N0")? != "DENY" {
        return Err("unexpected noise access".into());
    }
    if image_mode == "sdm6" {
        for i in 1..=2u8 {
            let cmd = [b'S', b'7', b'3', b'D', b'0' + i];
            let line = request(p, &cmd)?;
            println!("{line}");
            if request(p, &cmd)? != line || slos_rt::c6_synth::sdm::parse(&line, i.into()).is_none()
            {
                return Err("invalid SDM change or restore".into());
            }
        }
    } else if mode != "stall" && request(p, b"S73D1")? != "DENY" {
        return Err("unexpected SDM access".into());
    }
    if matches!(
        image_mode,
        "track6" | "sdm6" | "noise6" | "stream6" | "pace6"
    ) {
        for i in 0..4u8 {
            let cmd = [b'S', b'7', b'2', b'A', b'0' + i];
            let line = request(p, &cmd)?;
            println!("{line}");
            if request(p, &cmd)? != line
                || slos_rt::c6_agc_watch::parse_for(image_mode, &line, i.into()).is_none()
            {
                return Err("invalid AGC watch".into());
            }
        }
    } else if mode != "stall" && request(p, b"S72A0")? != "DENY" {
        return Err("unexpected AGC watch".into());
    }
    if !pbus && mode != "stall" && request(p, b"S6900")? != "DENY" {
        return Err("unexpected PBUS access".into());
    }
    if !gaincode && mode != "stall" && request(p, b"S6800")? != "DENY" {
        return Err("unexpected RF route access".into());
    }
    if !digital && mode != "stall" && request(p, b"S6600")? != "DENY" {
        return Err("unexpected live input access".into());
    }
    if digital || sequence || rfpath || adc || index || image_mode == "analog6" {
        for i in 0..20u8 {
            let cmd = [b'S', b'6', b'1', b'0' + i / 5, b'0' + i % 5];
            let row = request(p, &cmd)?;
            let parsed = if adc {
                slos_rt::c6_bbadc::running_mode(&row, usize::from(i), &adc_rows, image_mode)
            } else if gaincode {
                slos_rt::c6_gain_plan::running_mode(&row, usize::from(i), image_mode)
            } else if index {
                slos_rt::c6_index::running(&row, image_mode, usize::from(i))
            } else {
                slos_rt::c6_analog::pure(&row, usize::from(i))
            };
            if sequence
                && !parsed.is_some_and(|pair| {
                    gates[usize::from(i / 5)].matches_analog(pair, usize::from(i % 5))
                })
            {
                return Err("analog gate mismatch".into());
            }
            if request(p, &cmd)? != row || parsed.is_none() {
                return Err("invalid analog receipt".into());
            }
            println!("{row}");
            if digital {
                let cmd = [b'S', b'6', b'6', b'0' + i / 5, b'0' + i % 5];
                let input = request(p, &cmd)?;
                let values =
                    slos_rt::c6_digital::input(&input, i.into(), parsed.ok_or("missing analog")?)
                        .ok_or("digital observations")?;
                if request(p, &cmd)? != input
                    || (iq && (5..15).contains(&i) && !iq_rows[usize::from(i / 5 - 1)].live(values))
                {
                    return Err("invalid live inputs".into());
                }
                println!("{input}");
                if gaincode {
                    let cmd = [b'S', b'6', b'8', b'0' + i / 5, b'0' + i % 5];
                    let route = request(p, &cmd)?;
                    println!("{route}");
                    let decoded = slos_rt::c6_gain_plan::Route::for_mode(
                        &route,
                        i.into(),
                        parsed.ok_or("analog")?,
                        image_mode,
                    )
                    .ok_or("invalid gain route")?;
                    if request(p, &cmd)? != route {
                        return Err("unstable route".into());
                    }
                    if pbus {
                        let cmd = [b'S', b'6', b'9', b'0' + i / 5, b'0' + i % 5];
                        let row = request(p, &cmd)?;
                        if request(p, &cmd)? != row
                            || (if switches {
                                slos_rt::c6_rx_switch::window(image_mode, &row, i.into(), decoded)
                            } else {
                                slos_rt::c6_pbus::Sample::passive(&row, i.into(), decoded)
                            })
                            .is_none()
                        {
                            return Err("invalid PBUS sample".into());
                        }
                        println!("{row}");
                    }
                }
            }
        }
    } else if mode != "stall" && request(p, b"S6100")? != "DENY" {
        return Err("unexpected analog access".into());
    }
    if clock_trial {
        for i in 0..4 {
            let cmd = [b'S', b'6', b'0', b'C', b'0' + i];
            let row = request(p, &cmd)?;
            println!("{row}");
            if request(p, &cmd)? != row
                || slos_rt::c6_clock::verify(&row, image_mode, i as usize).is_none()
            {
                return Err("RX clock progression or restoration".into());
            }
        }
    } else if mode != "stall" && request(p, b"S60C0")? != "DENY" {
        return Err("unexpected RX clock access".into());
    }
    let mut running = Vec::new();
    if live {
        for i in 0..4 {
            for j in 0..5 {
                let cmd = [b'S', b'5', b'9', b'0' + i, b'0' + j];
                let row = request(p, &cmd)?;
                println!("{row}");
                if request(p, &cmd)? != row {
                    return Err("unstable live RX snapshot".into());
                }
                running.push(row);
            }
        }
    } else if mode != "stall" && request(p, b"S5900")? != "DENY" {
        return Err("unexpected live RX access".into());
    }
    if matches!(mode, "ckgen6" | "hold6") {
        let power = if live || mode == "hold6" {
            slos_rt::c6_sync::held_clock
        } else {
            slos_rt::c6_sync::clock
        };
        for i in 0..4 {
            let code = [b'S', b'5', b'7', b'C', b'0' + i as u8];
            let line = request(p, &code)?;
            println!("{line}");
            if request(p, &code)? != line || power(&line, i).is_none() {
                return Err("CKGEN power or restoration mismatch".into());
            }
        }
    } else if mode != "stall" && request(p, b"S57C0")? != "DENY" {
        return Err("unexpected clock report".into());
    }
    // Keep the stopped counter readings even when a later DMA invariant fails.
    if matches!(mode, "sync6" | "ckgen6" | "hold6") {
        for i in 0..4 {
            let mut rows = [String::new(), String::new(), String::new()];
            for (row, op) in rows.iter_mut().zip(*b"GPT") {
                let cmd = [b'S', b'5', b'2', op, b'0' + i as u8];
                *row = request(p, &cmd)?;
                println!("{row}");
                if request(p, &cmd)? != *row {
                    return Err("unstable BB report".into());
                }
            }
            let check = if sequence {
                slos_rt::c6_sync::verify_sequence
            } else if live || mode == "hold6" {
                slos_rt::c6_sync::verify_hold
            } else if mode == "ckgen6" {
                slos_rt::c6_sync::verify_clock
            } else {
                slos_rt::c6_sync::verify
            };
            let boundary =
                check(rows.each_ref().map(String::as_str), i).ok_or("invalid BB trial")?;
            if sequence
                && !gates
                    .get(i)
                    .is_some_and(|g| g.matches_boundary(boundary.controls))
            {
                return Err("BB boundary mismatch".into());
            }
        }
    }
    if mode != "stall" && request(p, b"SLOSF")? != "DENY" {
        return Err("early tail".into());
    }
    let commands = [b"SLOS1", b"SLOS2", b"SLOS3", b"SLOS4"];
    let synth = [b"SLOS5", b"SLOS6", b"SLOS7", b"SLOS8"];
    let cold = slos_rt::c6_cold::first(mode).is_some();
    let crossover = matches!(
        mode,
        "auto6" | "swap6" | "beacon6" | "queue6" | "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6"
    );
    let passive = matches!(
        mode,
        "direct6"
            | "preset6"
            | "auto6"
            | "swap6"
            | "beacon6"
            | "queue6"
            | "ready6"
            | "buf6"
            | "sync6"
            | "ckgen6"
            | "hold6"
    );
    let mut end_rows = [[0; 5]; 4];
    if mode != "stall" {
        if !matches!(
            mode,
            "beacon6" | "queue6" | "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6"
        ) && request(p, b"S49M0")? != "DENY"
        {
            return Err("unexpected target access".into());
        }
        if !matches!(mode, "sync6" | "ckgen6" | "hold6") {
            for cmd in [b"S52G0", b"S52P0", b"S52T0", b"S55P0"] {
                if request(p, cmd)? != "DENY" {
                    return Err("unexpected BB report".into());
                }
            }
        }
        if !matches!(mode, "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6")
            && request(p, b"S51R0")? != "DENY"
        {
            return Err("unexpected READY diagnostics".into());
        }
        if !matches!(
            mode,
            "queue6" | "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6"
        ) && request(p, b"S50Q0")? != "DENY"
        {
            return Err("unexpected queue access".into());
        }
        if !crossover && request(p, b"S48G0")? != "DENY" {
            return Err("unexpected gates".into());
        }
        if !passive && request(p, b"S47T0")? != "DENY" {
            return Err("unexpected queue trace".into());
        }
        if !matches!(
            mode,
            "split6"
                | "quiet6"
                | "direct6"
                | "preset6"
                | "auto6"
                | "swap6"
                | "beacon6"
                | "queue6"
                | "ready6"
                | "buf6"
                | "sync6"
                | "ckgen6"
                | "hold6"
        ) && request(p, b"S46R0")? != "DENY"
        {
            return Err("unexpected release".into());
        }
        let shared = request(p, b"SL48D")?;
        if mode == "drift" {
            println!("{shared}");
            if request(p, b"SL48D")? != shared
                || slos_rt::dsss::burst::lab::shared48(&shared).is_none()
            {
                return Err("invalid shared benchmark".into());
            }
        } else if shared != "DENY" {
            return Err("unexpected shared benchmark".into());
        }
        for i in 0..16 {
            let cmd = [b'S', b'4', b'8', b'D', b'A' + i as u8];
            let row = request(p, &cmd)?;
            if mode == "drift" && slos_rt::dsss::burst::lab::PROFILE_CASES.contains(&i) {
                println!("{row}");
                if request(p, &cmd)? != row || slos_rt::dsss::burst::lab::rank48(&row, i).is_none()
                {
                    return Err("invalid rank benchmark".into());
                }
            } else if row != "DENY" {
                return Err("unexpected ranking".into());
            }
        }
        for i in 0..16 {
            let cmd = [b'S', b'4', b'7', b'D', b'A' + i as u8];
            let row = request(p, &cmd)?;
            if mode == "drift" && slos_rt::dsss::burst::lab::PROFILE_CASES.contains(&i) {
                println!("{row}");
                if request(p, &cmd)? != row
                    || slos_rt::dsss::burst::lab::stages47(&row, i).is_none()
                {
                    return Err("invalid stage timing".into());
                }
            } else if row != "DENY" {
                return Err("unexpected stage report".into());
            }
        }
        let fixed = request(p, b"SL46D")?;
        if mode == "drift" {
            println!("{fixed}");
            if request(p, b"SL46D")? != fixed
                || slos_rt::dsss::burst::lab::fixed46(&fixed).is_none()
            {
                return Err("invalid fixed timings".into());
            }
        } else if fixed != "DENY" {
            return Err("unexpected fixed results".into());
        }
        let cache = request(p, b"SL45D")?;
        if mode == "drift" {
            println!("{cache}");
            if request(p, b"SL45D")? != cache
                || slos_rt::dsss::burst::lab::cached45(&cache).is_none()
            {
                return Err("invalid cache".into());
            }
        } else if cache != "DENY" {
            return Err("unexpected cache".into());
        }
        let burst = request(p, b"SL44D")?;
        if mode == "drift" {
            use slos_rt::dsss::burst::lab::{COUNT, SIZE, check_method, fill, timing44};
            println!("{burst}");
            let mut buf = [[0; 2]; SIZE];
            if request(p, b"SL44D")? != burst
                || timing44(&burst).is_none()
                || !(0..COUNT).all(|i| {
                    let input = fill(&mut buf, i).unwrap();
                    (0..3).all(|j| check_method(input, i, j))
                })
            {
                return Err("invalid burst test".into());
            }
        } else if burst != "DENY" {
            return Err("unexpected burst test".into());
        }
        if !matches!(
            mode,
            "split6"
                | "quiet6"
                | "direct6"
                | "preset6"
                | "auto6"
                | "swap6"
                | "beacon6"
                | "queue6"
                | "ready6"
                | "buf6"
                | "sync6"
                | "ckgen6"
                | "hold6"
        ) && request(p, b"S45L0")? != "DENY"
        {
            return Err("unexpected layer".into());
        }
        let link = request(p, b"SL54D")?;
        if mode == "dsss" {
            use slos_rt::dsss::link::lab::{CASES, Trial, verify};
            let mut trial = Trial::begin();
            if request(p, b"SL54D")? != link
                || verify(&link).is_none()
                || !(0..CASES).all(|_| trial.step().is_some())
            {
                return Err("invalid synthetic DSSS link".into());
            }
            println!("{link}");
        } else if link != "DENY" {
            return Err("unexpected digital link".into());
        }
        let digital = request(p, b"SL41B")?;
        if mode == "dsss" {
            use slos_rt::dsss::fixture::{CASE_COUNT, SIZE, check, verify};
            println!("{digital}");
            let mut buf = [[0; 2]; SIZE];
            if request(p, b"SL41B")? != digital
                || verify(&digital).is_none()
                || !(0..CASE_COUNT).all(|i| check(&mut buf, i))
            {
                return Err("invalid synthetic DSSS run".into());
            }
        } else if digital != "DENY" {
            return Err("unexpected baseband test".into());
        }
        for i in 0..if mode == "split6" { 56u8 } else { 1 } {
            let cmd = [b'S', b'4', b'6', b'0' + i / 14, b'A' + i % 14];
            let row = request(p, &cmd)?;
            if mode == "split6" {
                println!("{row}");
                if request(p, &cmd)? != row || slos_rt::c6_tap::focus46(&row, i.into()).is_none() {
                    return Err("invalid route".into());
                }
            } else if row != "DENY" {
                return Err("unexpected route".into());
            }
        }
        for i in 0..if mode == "split6" { 72u8 } else { 1 } {
            let cmd = [b'S', b'4', b'3', b'0' + i / 18, b'A' + i % 18];
            let row = request(p, &cmd)?;
            if mode == "split6" {
                println!("{row}");
                if request(p, &cmd)? != row || slos_rt::c6_tap::split(&row, i.into()).is_none() {
                    return Err("invalid split".into());
                }
            } else if row != "DENY" {
                return Err("unexpected split".into());
            }
        }
        for i in 0..if mode == "tap6" { 72u8 } else { 1 } {
            let cmd = [b'S', b'4', b'2', b'0' + i / 18, b'A' + i % 18];
            let row = request(p, &cmd)?;
            if mode == "tap6" {
                println!("{row}");
                if request(p, &cmd)? != row || slos_rt::c6_tap::verify(&row, i.into()).is_none() {
                    return Err("invalid tap".into());
                }
            } else if row != "DENY" {
                return Err("unexpected tap".into());
            }
        }
        let row = request(p, b"SL41E")?;
        if matches!(
            mode,
            "meter6"
                | "span6"
                | "tap6"
                | "split6"
                | "quiet6"
                | "direct6"
                | "preset6"
                | "auto6"
                | "swap6"
                | "beacon6"
                | "queue6"
                | "ready6"
                | "buf6"
                | "sync6"
                | "ckgen6"
                | "hold6"
        ) {
            if request(p, b"SL41E")? != row {
                return Err("unstable RX end fields".into());
            }
            println!("{row}");
            end_rows = slos_rt::c6_meter::ends(&row).ok_or("invalid RX end fields")?;
        } else if row != "DENY" {
            return Err("unexpected RX end fields".into());
        }
    }
    let mut meter_rows = Vec::new();
    if mode != "stall" {
        for suffix in b'A'..=b'Z' {
            let cmd = [b'S', b'L', b'4', b'0', suffix];
            let line = request(p, &cmd)?;
            if passive && suffix >= b'Q' {
                if line != "DENY" {
                    return Err("unexpected index report".into());
                }
                continue;
            }
            if matches!(
                mode,
                "meter6"
                    | "span6"
                    | "tap6"
                    | "split6"
                    | "quiet6"
                    | "direct6"
                    | "preset6"
                    | "auto6"
                    | "swap6"
                    | "beacon6"
                    | "queue6"
                    | "ready6"
                    | "buf6"
                    | "sync6"
                    | "ckgen6"
                    | "hold6"
            ) {
                if request(p, &cmd)? != line {
                    return Err("unstable meter".into());
                }
                println!("{line}");
                meter_rows.push(line);
            } else if line != "DENY" {
                return Err("unexpected meter".into());
            }
        }
    }
    let mut path_rows = Vec::new();
    if mode != "stall" {
        for k in b'w'..=b'z' {
            let cmd = [b'S', b'L', b'O', b'S', k];
            let line = request(p, &cmd)?;
            if cold {
                if request(p, &cmd)? != line {
                    return Err("unstable path".into());
                }
                println!("{line}");
                path_rows.push(line);
            } else if line != "DENY" {
                return Err("unexpected path".into());
            }
        }
    }
    let mut observations = Vec::new();
    if mode != "stall" {
        for k in b'o'..=b'v' {
            let cmd = [b'S', b'L', b'O', b'S', k];
            let line = request(p, &cmd)?;
            if cold || mode == "ref6" {
                if request(p, &cmd)? != line {
                    return Err("unstable reference".into());
                }
                println!("{line}");
                observations.push(line);
            } else if line != "DENY" {
                return Err("unexpected reference".into());
            }
        }
    }
    let mut banks = Vec::new();
    if mode != "stall" {
        for cmd in [b"SLOSm", b"SLOSn"] {
            let line = request(p, cmd)?;
            if mode == "table6" {
                if request(p, cmd)? != line {
                    return Err("unstable bank".into());
                }
                println!("{line}");
                banks.push(line);
            } else if line != "DENY" {
                return Err("unexpected bank".into());
            }
        }
    }
    if mode == "table6" {
        slos_rt::c6_bank::verify([&banks[0], &banks[1]])
            .ok_or("invalid receiver staging or AGC limits")?;
    }
    let gain = matches!(mode, "gain" | "gain6" | "table6");
    let mut evidence = None;
    if gain {
        let mut rows = Vec::new();
        for k in b'a'..=b'l' {
            let line = request(p, &[b'S', b'L', b'O', b'S', k])?;
            if !(b'c'..=b'j').contains(&k) {
                println!("{line}");
            }
            rows.push(line);
        }
        for (k, row) in (b'a'..=b'l').zip(&rows) {
            if request(p, &[b'S', b'L', b'O', b'S', k])? != *row {
                return Err("unstable gain evidence".into());
            }
        }
        let map = slos_rt::c6_gain::compare(core::array::from_fn(|i| rows[2 + i].as_str()))
            .ok_or("inconsistent gain table")?;
        println!("{map}");
        evidence = Some((map, rows));
    } else if mode != "stall" {
        for k in b'a'..=b'l' {
            if request(p, &[b'S', b'L', b'O', b'S', k])? != "DENY" {
                return Err("unexpected gain report".into());
            }
        }
    }
    let mut retained = false;
    if cold || matches!(mode, "synth" | "gain6" | "table6" | "ref6") {
        let mut records = Vec::new();
        for cmd in synth {
            let row = request(p, cmd)?;
            println!("{row}");
            records.push(row);
        }
        let nrx = request(p, b"SLOS9")?;
        println!("{nrx}");
        if request(p, b"SLOS9")? != nrx {
            return Err("unstable NRX".into());
        }
        let div = if matches!(mode, "sync6" | "ckgen6" | "hold6") {
            let mut codes: [String; 4] = core::array::from_fn(|_| String::new());
            for (i, row) in codes.iter_mut().enumerate() {
                let cmd = [b'S', b'5', b'5', b'P', b'0' + i as u8];
                *row = request(p, &cmd)?;
                println!("{row}");
                if request(p, &cmd)? != *row {
                    return Err("unstable coarse report".into());
                }
            }
            slos_rt::c6_synth::divider::verify(
                core::array::from_fn(|i| records[i].as_str()),
                &nrx,
                codes.each_ref().map(String::as_str),
            )
            .ok_or("invalid full divider evidence")?
            .to_string()
        } else {
            let verify = if cold || mode == "ref6" {
                slos_rt::c6_synth::verify_reference
            } else {
                slos_rt::c6_synth::verify
            };
            verify(core::array::from_fn(|i| records[i].as_str()), &nrx)
                .ok_or("invalid divider evidence")?
                .to_string()
        };
        if cold && !records[0].starts_with("SYN 0 99 ") {
            return Err("unexpected reference clock".into());
        }
        retained = mode == "ref6" && records[0].starts_with("SYN 0 107 ");
        println!("{div}");
        for (cmd, row) in synth.iter().zip(&records) {
            if &request(p, cmd)? != row {
                return Err("unstable synthesizer records".into());
            }
        }
    } else if mode != "stall" {
        for cmd in synth.into_iter().chain([b"SLOS9"]) {
            if request(p, cmd)? != "DENY" {
                return Err("unexpected synth access".into());
            }
        }
    }
    if cold || gain || matches!(mode, "phy" | "synth" | "ref6") {
        let mut records = Vec::new();
        for cmd in commands {
            let row = request(p, cmd)?;
            println!("{row}");
            records.push(row);
        }
        if matches!(
            mode,
            "split6"
                | "quiet6"
                | "direct6"
                | "preset6"
                | "auto6"
                | "swap6"
                | "beacon6"
                | "queue6"
                | "ready6"
                | "buf6"
                | "sync6"
                | "ckgen6"
                | "hold6"
        ) {
            for i in 0..4 {
                let cmd = [b'S', b'4', b'5', b'L', b'0' + i as u8];
                let row = request(p, &cmd)?;
                println!("{row}");
                let layer = slos_rt::c6_wifi::layer45(&row, i, &records[i], end_rows[i])
                    .ok_or("layer mismatch")?;
                if request(p, &cmd)? != row {
                    return Err("unstable layer".into());
                }
                if matches!(
                    mode,
                    "queue6" | "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6"
                ) {
                    let cmd = [b'S', b'5', b'0', b'Q', b'0' + i as u8];
                    let q = request(p, &cmd)?;
                    println!("{q}");
                    let check = if matches!(mode, "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6")
                    {
                        slos_rt::c6_queue::verify51
                    } else {
                        slos_rt::c6_queue::verify
                    };
                    if request(p, &cmd)? != q || check(&q, i).is_none() {
                        return Err("queue ordering or filter".into());
                    }
                }
                if matches!(mode, "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6") {
                    let cmd = [b'S', b'5', b'1', b'R', b'0' + i as u8];
                    let s = request(p, &cmd)?;
                    println!("{s}");
                    if request(p, &cmd)? != s
                        || (if matches!(mode, "sync6" | "ckgen6" | "hold6") {
                            slos_rt::c6_sync::ready(&s, i)
                        } else {
                            slos_rt::c6_queue::ready51(&s, i, mode == "buf6")
                        })
                        .is_none()
                    {
                        return Err("invalid MAC checkpoints".into());
                    }
                }

                if matches!(
                    mode,
                    "beacon6" | "queue6" | "ready6" | "buf6" | "sync6" | "ckgen6" | "hold6"
                ) && matches!(i, 1 | 2)
                {
                    let cmd = [b'S', b'4', b'9', b'M', b'0' + (i - 1) as u8];
                    let row = request(p, &cmd)?;
                    if request(p, &cmd)? != row
                        || slos_rt::c6_wifi::matched49(
                            &row,
                            i - 1,
                            &observations[4 * i - 1],
                            layer,
                            &records[i],
                        )
                        .is_none()
                    {
                        return Err("invalid target report".into());
                    }
                    println!("{row}");
                }
            }
        }
        if let Some((map, rows)) = evidence {
            slos_rt::c6_gain::verify(
                &map,
                [0, 1, 10, 11].map(|i| rows[i].as_str()),
                core::array::from_fn(|i| records[i].as_str()),
                mode != "gain",
            )
            .ok_or("invalid gain recovery")?;
        }
        if mode == "ref6" {
            slos_rt::c6_reference::rust(
                core::array::from_fn(|i| observations[i].as_str()),
                core::array::from_fn(|i| records[i].as_str()),
                retained,
            )
            .ok_or("invalid reference observations")?;
        }
        let audit = if cold {
            let cold_audit = slos_rt::c6_cold::verify(
                if mode == "split6" {
                    "focus46"
                } else {
                    image_mode
                },
                core::array::from_fn(|i| path_rows[i].as_str()),
                core::array::from_fn(|i| observations[i].as_str()),
                core::array::from_fn(|i| records[i].as_str()),
            )
            .ok_or("invalid cold path")?;
            if matches!(
                mode,
                "meter6"
                    | "span6"
                    | "tap6"
                    | "split6"
                    | "quiet6"
                    | "direct6"
                    | "preset6"
                    | "auto6"
                    | "swap6"
                    | "beacon6"
                    | "queue6"
                    | "ready6"
                    | "buf6"
                    | "sync6"
                    | "ckgen6"
                    | "hold6"
            ) {
                let measurement = if passive {
                    for (i, phy) in records.iter().enumerate() {
                        let cmd = [b'S', b'4', b'7', b'T', b'0' + i as u8];
                        let row = request(p, &cmd)?;
                        println!("{row}");
                        if request(p, &cmd)? != row
                            || slos_rt::c6_meter::trace_for_mode(
                                image_mode,
                                &row,
                                i,
                                phy,
                                &cold_audit.path[i],
                            )
                            .is_none()
                        {
                            return Err("bad queue trace".into());
                        }
                        if live {
                            let obs = matches!(i, 1 | 2).then(|| &cold_audit.trial.samples[i - 1]);
                            slos_rt::c6_live::verify(
                                core::array::from_fn(|j| running[5 * i + j].as_str()),
                                i,
                                phy,
                                obs,
                            )
                            .ok_or("inconsistent live RX evidence")?;
                        }
                    }
                    slos_rt::c6_meter::passive47(
                        core::array::from_fn(|i| meter_rows[i].as_str()),
                        &cold_audit,
                    )
                } else {
                    slos_rt::c6_meter::verify(
                        mode,
                        core::array::from_fn(|i| meter_rows[i].as_str()),
                        &cold_audit,
                    )
                }
                .ok_or("invalid clock or gain sweep")?;
                if matches!(
                    mode,
                    "split6"
                        | "quiet6"
                        | "direct6"
                        | "preset6"
                        | "auto6"
                        | "swap6"
                        | "beacon6"
                        | "queue6"
                        | "ready6"
                        | "buf6"
                        | "sync6"
                        | "ckgen6"
                        | "hold6"
                ) {
                    for i in 0..2u8 {
                        let gates = if crossover {
                            let cmd = [b'S', b'4', b'8', b'G', b'0' + i];
                            let g = request(p, &cmd)?;
                            println!("{g}");
                            if request(p, &cmd)? != g {
                                return Err("unstable gates".into());
                            }
                            Some(
                                slos_rt::c6_meter::gates48(&g, i.into(), &cold_audit)
                                    .ok_or("gate sequence")?,
                            )
                        } else {
                            None
                        };
                        let cmd = [b'S', b'4', b'6', b'R', b'0' + i];
                        let row = request(p, &cmd)?;
                        println!("{row}");
                        if request(p, &cmd)? != row
                            || (if let Some(g) = gates {
                                slos_rt::c6_meter::transfer48(&row, i.into(), &cold_audit, g)
                            } else if passive {
                                slos_rt::c6_meter::transfer47(&row, i.into(), &cold_audit)
                            } else if mode == "quiet6" {
                                slos_rt::c6_meter::automatic46(&row, i.into())
                            } else {
                                slos_rt::c6_meter::release46(&row, i.into(), &measurement)
                            })
                            .is_none()
                        {
                            return Err("bad release".into());
                        }
                    }
                }
            }
            cold_audit.front
        } else {
            let verify = if retained {
                slos_rt::c6_wifi::verify_retained
            } else if gain || mode == "ref6" {
                slos_rt::c6_wifi::verify_auto
            } else {
                slos_rt::c6_wifi::verify_front
            };
            verify(core::array::from_fn(|i| records[i].as_str()))
                .ok_or("invalid RX front end report")?
        };
        println!("{audit}");
        for (cmd, row) in commands.iter().zip(&records) {
            if &request(p, cmd)? != row {
                return Err("unstable PHY records".into());
            }
        }
    } else if mode != "stall" {
        for cmd in commands {
            if request(p, cmd)? != "DENY" {
                return Err("unexpected PHY access".into());
            }
        }
    }
    if mode == "wifi" {
        let a = request(p, b"SLOSI")?;
        let b = request(p, b"SLOSJ")?;
        println!("{a}\n{b}");
        if request(p, b"SLOSI")? != a || request(p, b"SLOSJ")? != b {
            return Err("unstable initialization report".into());
        }
        let audit = slos_rt::c6_wifi::verify([&a, &b]).ok_or("invalid MAC or RX queue state")?;
        println!("{audit}");
    } else if mode != "stall"
        && (request(p, b"SLOSI")? != "DENY" || request(p, b"SLOSJ")? != "DENY")
    {
        return Err("initialization reports enabled in wrong mode".into());
    }
    if cold
        || gain
        || matches!(
            mode,
            "mac" | "drift" | "dsss" | "wifi" | "phy" | "synth" | "ref6"
        )
    {
        mac::run(p)?;
    } else if mode != "stall" && request(p, b"SLOSM")? != "DENY" {
        return Err("unexpected MAC command".into());
    }
    if mode == "usb" {
        pause_trial(p)?;
    }
    if mode == "handoff" {
        handoff(p)?;
    }
    if mode == "cycle" {
        cycle(p)?;
    }
    if mode == "domain" {
        domain(p)?;
    }
    if mode == "bus" {
        bus(p)?;
    }
    if mode == "gate" {
        gate(p)?;
    }
    if mode == "sense" {
        sense(p)?;
    }
    if mode == "clock" {
        clocks(p)?;
    }
    if mode == "path" {
        paths(p)?;
    }
    if mode != "stall" {
        let sent = Instant::now();
        p.write_all(b"SLO")?;
        p.flush()?;
        let result = line(p)?;
        let waited = sent.elapsed().as_micros();
        if result != "EXPIRED" || waited < 49_000 {
            return Err("missing or premature expiration".into());
        }
        println!("FRAGMENT expired_us={waited}");
        if request(p, b"SLOS?")? != hello {
            return Err("expired prefix retained".into());
        }
        if (mode != "handoff"
            && mode != "cycle"
            && mode != "domain"
            && mode != "bus"
            && mode != "sense"
            && mode != "gate"
            && request(p, b"SLOSR")? != "DENY")
            || (mode != "usb" && request(p, b"SLOSQ")? != "DENY")
            || (mode != "clock" && request(p, b"SLOSC")? != "DENY")
            || (mode != "path" && request(p, b"SLOSP")? != "DENY")
            || (mode != "dump" && request(p, b"SLOSD")? != "DENY")
        {
            return Err("cross-mode request".into());
        }
    }
    if mode == "dump" {
        dump(p)?;
    }
    if mode == "stall" {
        p.set_timeout(Duration::from_secs(6))?;
        if line(p)? != "OFFLINE stalled rf=0" {
            return Err("missing offline".into());
        }
        let time = Instant::now();
        while time.elapsed() < Duration::from_secs(2) {
            let row = line(p)?;
            if row.contains("WDT")
                && row.contains("rst:")
                && (800..=1300).contains(&time.elapsed().as_millis())
            {
                println!(
                    "PASS ROM watchdog reset after {} ms",
                    time.elapsed().as_millis()
                );
                return Ok(());
            }
        }
        return Err(io::Error::other("watchdog not confirmed").into());
    }
    run(p, if opt.is_some() { 2048 } else { 32 })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phase_target_retains_the_full_pause() {
        for phase in (0..32).chain([u32::MAX]) {
            let ms = pause_ms(phase);
            assert!((150..=181).contains(&ms));
            assert_eq!((u64::from(phase) + ms) % 32, 4);
        }
    }
    #[test]
    fn distinguish_audit_failures() {
        let start = [32, 2, 1, 0, 1, 32];
        let end = [96, 3, 1, 0, 3, 96];
        assert!(audit(start, end, 2, 33, 32000, 32000).is_empty());
        assert_eq!(audit(start, end, 2, 33, 32000, 132001), ["host span"]);
        assert_eq!(
            audit(start, start, 2, 1, 30000, 30000),
            [
                "board span",
                "LP behind",
                "drained blocks",
                "watchdog progress",
                "digest progress",
                "stale first"
            ]
        );
    }
    #[test]
    fn reject_bad_digital_evidence() {
        let good = "C6D 3 99328 794688 491520 65 1024 0 0 0 0 0 rf=0";
        assert!(!inspect(good, 0).unwrap());
        assert!(inspect(good, 2).is_err());
        for (src, bad) in [
            ("C6D 3", "C6D 2"),
            ("65 ", "2 "),
            ("1024", "1023"),
            ("0 rf=0", "1 rf=0"),
            ("rf=0", "rf=1"),
            ("99328", "99329"),
            ("794688", "0"),
            ("491520", "1"),
            ("0 0 0 0 0", "1 1 0 0 0"),
        ] {
            assert!(inspect(&good.replace(src, bad), 0).is_err());
        }
    }
    #[test]
    fn invalid_blocks_are_never_counted() {
        let b = Block {
            format: Format::Adc12,
            first: 1,
            start_us: 10,
            period_ns: 1_000_000,
            dropped_blocks: 0,
            gaps: 0,
            words: [0; COUNT],
        };
        let valid = Block {
            first: 33,
            start_us: 32010,
            ..b
        };
        check_frame(&valid.encode(), Some(&b)).unwrap();
        let mut bad = valid.encode();
        bad[39] ^= 1;
        assert!(check_frame(&bad, Some(&b)).is_err());
        for v in [
            b,
            Block {
                format: Format::Iq16,
                ..valid
            },
            Block { first: 34, ..valid },
            Block {
                start_us: 33000,
                ..valid
            },
            Block { gaps: 1, ..valid },
            Block {
                dropped_blocks: 1,
                ..valid
            },
        ] {
            assert!(check_frame(&v.encode(), Some(&b)).is_err());
        }
    }
}
