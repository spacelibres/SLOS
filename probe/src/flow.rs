//! Closed-loop control-plane trial. Admit eight groups at most. Each
//! complete reply returns one credit. A short USB read returns none.
use super::{Result, ask, status};
use std::{
    io::{Read, Write},
    thread::sleep,
    time::{Duration, Instant},
};
const GROUP: usize = 17;
const WINDOW: usize = 8 * GROUP;

#[derive(Default)]
struct Window {
    sent: usize,
    ack: usize,
    partial: Vec<u8>,
    progress: Option<u32>,
}
impl Window {
    fn grant(&self, total: usize) -> usize {
        (WINDOW - (self.sent - self.ack)).min(total - self.sent) / GROUP
    }
    fn accept(&mut self, bytes: &[u8], id: &str) -> Result<()> {
        for &b in bytes {
            if self.ack >= self.sent {
                return Err("unsolicited byte".into());
            }
            if b != b'\n' {
                if self.partial.len() >= 128 {
                    return Err("long flow line".into());
                }
                self.partial.push(b);
                continue;
            }
            if (self.ack + 1).is_multiple_of(GROUP) {
                let line = std::str::from_utf8(&self.partial)?;
                let n = line.strip_prefix("PROGRESS ").ok_or("missing barrier")?;
                let seen = n.parse::<u32>()?;
                if n != seen.to_string() || self.progress.is_some_and(|last| seen < last) {
                    return Err("invalid progress".into());
                }
                self.progress = Some(seen);
            } else if self.partial != id.as_bytes() {
                return Err("wrong hello or early barrier".into());
            }
            self.partial.clear();
            self.ack += 1;
        }
        Ok(())
    }
}

pub(super) fn trial(
    mut link: Box<dyn serialport::SerialPort>,
    id: String,
    long: bool,
) -> Result<()> {
    let groups = if long { 2048 } else { 32 };
    let total = groups * GROUP;
    let before = status(&mut link)?;
    let mut batch = b"HELLO\n".repeat(GROUP - 1);
    batch.extend_from_slice(b"HEALTH\n");
    let mut state = Window::default();
    let start = Instant::now();
    let mut drained = start;
    let mut peak = 0;
    let mut pauses = 0;
    let mut buf = [0u8; 512];
    let mut next_pause = 0;
    while state.ack < total {
        if drained.elapsed() > Duration::from_secs(5) || start.elapsed() > Duration::from_secs(300)
        {
            return Err(format!("flow stalled sent={} ack={}", state.sent, state.ack).into());
        }
        let grant = state.grant(total);
        if grant > 0 {
            link.write_all(&batch.repeat(grant))?;
            state.sent += grant * GROUP;
            peak = peak.max(state.sent - state.ack);
        }
        if state.ack >= next_pause {
            sleep(Duration::from_millis(320));
            pauses += 1;
            next_pause += GROUP * 32;
        }
        let size = (link.bytes_to_read()? as usize).clamp(1, buf.len());
        let n = link.read(&mut buf[..size])?;
        if n == 0 {
            return Err("disconnected".into());
        }
        let prev = state.ack;
        state.accept(&buf[..n], &id)?;
        if state.ack != prev {
            drained = Instant::now();
        }
    }
    let after = status(&mut link)?;
    let irq = after[0].checked_sub(before[0]).ok_or("IRQ regression")?;
    let feeds = after[4].checked_sub(before[4]).ok_or("feed regression")?;
    if peak != WINDOW
        || pauses * 32 != groups
        || irq < 300 * pauses as u32
        || feeds == 0
        || ask(&mut link, b"HELLO")? != id
    {
        return Err("flow liveness".into());
    }
    println!(
        "FLOW hello={} barriers={groups} sent={} ack={} peak={peak} pauses={pauses} pause_ms=320 elapsed_us={} irq={irq} feeds={feeds} rf=0",
        groups * 16,
        state.sent,
        state.ack,
        start.elapsed().as_micros()
    );
    Ok(())
}

#[test]
fn fragmented_barriers_and_credits() {
    let mut w = Window::default();
    assert_eq!(w.grant(2048 * GROUP), 8);
    w.sent = WINDOW;
    w.accept(&b"id\n".repeat(16), "id").unwrap();
    w.accept(b"PROGRESS 1", "id").unwrap();
    assert_eq!(w.grant(2 * WINDOW), 0);
    w.accept(b"2\n", "id").unwrap();
    assert_eq!(w.grant(2 * WINDOW), 1);
    assert_eq!(w.grant(WINDOW), 0);
    assert_eq!(w.progress, Some(12));
    assert!(w.accept(b"PROGRESS 15\n", "id").is_err());
}
#[test]
fn reject_invalid_or_excess_replies() {
    for bad in [
        "id",
        "PROGRESS 1",
        "PROGRESS +2",
        "PROGRESS 02",
        "PROGRESS 4294967296",
        "PROGRESS 2\nx",
    ] {
        let mut w = Window {
            sent: GROUP,
            ack: GROUP - 1,
            progress: Some(2),
            partial: Vec::new(),
        };
        assert!(w.accept(format!("{bad}\n").as_bytes(), "id").is_err());
    }
    let mut w = Window {
        sent: GROUP,
        ..Default::default()
    };
    assert!(w.accept(&[b'x'; 129], "id").is_err());
}
