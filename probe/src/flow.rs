//! Closed-loop control-plane trial. Admit eight groups at most. Each
//! complete reply returns one credit. A short USB read returns none.
use super::{Result, ask, status};
use std::{
    io::{Read, Write},
    thread::sleep,
    time::{Duration, Instant},
};
fn request(mut index: usize) -> [u8; 8] {
    assert!(index < 26usize.pow(4));
    let mut req = *b"TAGAAAA\n";
    for digit in req[3..7].iter_mut().rev() {
        *digit += (index % 26) as u8;
        index /= 26;
    }
    req
}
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
    fn accept(&mut self, bytes: &[u8]) -> Result<()> {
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
            let line = std::str::from_utf8(&self.partial)?;
            let (tag, n) = line
                .strip_prefix("TAG ")
                .and_then(|s| s.split_once(' '))
                .ok_or("missing ticket")?;
            let seen = n.parse::<u32>()?;
            if tag != self.ack.to_string()
                || n != seen.to_string()
                || self.progress.is_some_and(|last| seen < last)
            {
                return Err(format!("ticket mismatch or regression at {}", self.ack).into());
            }
            self.progress = Some(seen);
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
            let bytes: Vec<u8> = (state.sent..state.sent + grant * GROUP)
                .flat_map(request)
                .collect();
            link.write_all(&bytes)?;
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
        state.accept(&buf[..n])?;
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
        "FLOW tagged={total} groups={groups} sent={} ack={} peak={peak} pauses={pauses} pause_ms=320 elapsed_us={} irq={irq} feeds={feeds} rf=0",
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
    for i in 0..16 {
        w.accept(format!("TAG {i} 10\n").as_bytes()).unwrap();
    }
    w.accept(b"TAG 16 1").unwrap();
    assert_eq!(w.grant(2 * WINDOW), 0);
    w.accept(b"2\n").unwrap();
    assert_eq!(w.grant(2 * WINDOW), 1);
    assert_eq!(w.grant(WINDOW), 0);
    assert_eq!(w.progress, Some(12));
    assert!(w.accept(b"TAG 16 12\n").is_err());
}

#[test]
fn reject_invalid_or_excess_replies() {
    for bad in [
        "id",
        "TAG 0 1",
        "TAG 1 +2",
        "TAG 1 02",
        "TAG 1 4294967296",
        "TAG 1 2\nx",
        "TAG 2 2",
        "TAG 1 1",
        "TAG 01 2",
    ] {
        let mut w = Window {
            sent: 2,
            ack: 1,
            progress: Some(2),
            partial: Vec::new(),
        };
        assert!(w.accept(format!("{bad}\n").as_bytes()).is_err());
    }
    let mut w = Window {
        sent: GROUP,
        ..Default::default()
    };
    assert!(w.accept(&[b'x'; 129]).is_err());
}
#[test]
fn unique_ticket_range() {
    assert_eq!(request(0), *b"TAGAAAA\n");
    assert_eq!(request(26), *b"TAGAABA\n");
    assert_eq!(request(456975), *b"TAGZZZZ\n");
    assert!((1..34816).all(|i| request(i - 1) < request(i)));
}
