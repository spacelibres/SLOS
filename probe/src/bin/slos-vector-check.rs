//! Receive the synthetic RAM harness transcript. Never send a command.
use slos_vectors::{OUTPUTS, SEGMENTS, TONES, run};
use std::io::{self, BufRead, Read};
use std::time::Duration;

fn line(reader: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    reader.take(400).read_line(&mut line)?;
    if !line.ends_with('\n') {
        return Err(io::Error::other("truncated record"));
    }
    Ok(line.trim_end().to_owned())
}

fn verify(mut reader: impl BufRead) -> Result<(), Box<dyn std::error::Error>> {
    let id = line(&mut reader)?;
    if id != format!("SLOS {} synthetic rf=0", env!("CARGO_PKG_VERSION")) {
        return Err("unexpected harness".into());
    }
    println!("{id}");
    let mut bank = [0; 16384];
    let mut maximum = 0;
    let mut misses = 0;
    for tick in 1..=TONES {
        let record = line(&mut reader)?;
        let mut fields = record.split_whitespace();
        if fields.next() != Some("VECTOR") || fields.next() != Some(&tick.to_string()) {
            return Err("unexpected tone".into());
        }
        for (index, word) in run(tick, &mut bank).iter().enumerate() {
            if fields.next() != Some(&format!("{word:08x}")) {
                return Err(format!("mismatch at tone {tick} position {index}").into());
            }
        }
        if fields.next().is_some() {
            return Err("trailing data".into());
        }
        let cost = line(&mut reader)?;
        let (peak, late) = cost
            .strip_prefix(&format!("COST tick={tick} peak_us="))
            .and_then(|s| s.split_once(" late="))
            .ok_or("invalid timing")?;
        let peak = peak.parse::<u32>()?;
        let late = late.parse::<usize>()?;
        if peak == 0 || late > SEGMENTS || (peak >= 640) != (late > 0) {
            return Err("inconsistent timing".into());
        }
        maximum = maximum.max(peak);
        misses += late;
        println!("{record}\n{cost}");
    }
    let total = TONES as usize * SEGMENTS;
    if line(&mut reader)? != format!("END segments={total}") {
        return Err("missing terminal".into());
    }
    if misses != 0 {
        return Err(format!("late segments={misses} peak_us={maximum}").into());
    }
    println!(
        "PASS synthetic tones={TONES} pairs={} segments={total} peak_us={maximum} late={misses} rf=0",
        TONES as usize * OUTPUTS
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = std::env::args().nth(1).ok_or("expected serial port")?;
    let io = serialport::new(port, 921600)
        .timeout(Duration::from_secs(3))
        .open()?;
    verify(io::BufReader::new(io))
}
