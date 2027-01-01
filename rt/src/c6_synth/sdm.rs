//! C6 channel 6 only. Stopped divider transaction. No write to the coarse,
//! search, calibration, sequencer or transmitter registers.
use super::{RESET, divider::TARGET};
use crate::c6_agc_watch;

pub const BASE: usize = c6_agc_watch::BASE + c6_agc_watch::WORDS;
pub const WORDS: usize = 8;
pub type Trace = [u32; WORDS];
const ON: u8 = 0x5b;
const LOW: u8 = ON & !8;
const ORIGINAL: u8 = RESET.to_be_bytes()[0];
const CHANNEL: u8 = TARGET.to_be_bytes()[0];

/// Four bytes in order: 63.0, 63.4, 62.7, 62.12. Last pair is
/// observation only. No status value here is a lock or calibration result.
pub trait Port {
    /// Read while MAC stopped and RX/TX PBUS power off, or return None.
    fn sample(&mut self) -> Option<u32>;
    /// Recheck stopped state and expected controls immediately before writing.
    /// False also includes lost acknowledgements after a possible write.
    fn issue(&mut self, step: Step) -> bool;
}

#[derive(Clone, Copy, Debug)]
pub struct Step {
    before: [u8; 2],
    after: [u8; 2],
}
impl Step {
    pub fn command(self, controls: [u8; 2]) -> Option<(u8, u8)> {
        if controls != self.before {
            return None;
        }
        match (self.before, self.after) {
            ([a, x], [b, y]) if a == b && x != y => Some((4, y)),
            ([a, x], [b, y]) if x == y && a ^ b == 8 => Some((0, b)),
            _ => None,
        }
    }
}

fn controls(value: u32) -> [u8; 2] {
    let [a, b, _, _] = value.to_be_bytes();
    [a, b]
}
fn sequence(switched: bool, restore: bool) -> [[u8; 2]; 4] {
    let (from, to) = if restore {
        (CHANNEL, ORIGINAL)
    } else {
        (ORIGINAL, CHANNEL)
    };
    let gate = if switched { LOW } else { ON };
    [[ON, from], [gate, from], [gate, to], [ON, to]]
}
fn paired(bus: &mut impl Port) -> Option<u32> {
    let a = bus.sample()?;
    let b = bus.sample()?;
    (controls(a) == controls(b)).then_some(b)
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    Refused,
    Recovered,
    Uncertain,
}

/// After a lost acknowledgement work only from a freshly observed known
/// prefix. Restore the fraction before raising the gate. Never replay
/// a command while the bus is busy or in an unknown state.
fn recover(bus: &mut impl Port, switched: bool) -> Error {
    for _ in 0..7 {
        let Some(v) = paired(bus) else { continue };
        let before = controls(v);
        let after = match before {
            [ON, ORIGINAL] => return Error::Recovered,
            [ON, CHANNEL] if switched => [LOW, CHANNEL],
            [ON, CHANNEL] => [ON, ORIGINAL],
            [LOW, CHANNEL] if switched => [LOW, ORIGINAL],
            [LOW, ORIGINAL] if switched => [ON, ORIGINAL],
            _ => return Error::Uncertain,
        };
        bus.issue(Step { before, after });
    }
    Error::Uncertain
}

/// The result is accepted only after all four paired observations.
/// A failed transaction is never retried as a successful experiment.
pub fn change(bus: &mut impl Port, switched: bool, restore: bool) -> Result<[u32; 4], Error> {
    let expected = sequence(switched, restore);
    let mut trace = [0; 4];
    let Some(initial) = paired(bus).filter(|&v| controls(v) == expected[0]) else {
        return Err(if restore {
            recover(bus, switched)
        } else {
            Error::Refused
        });
    };
    trace[0] = initial;
    for k in 1..4 {
        let before = expected[k - 1];
        let after = expected[k];
        if before != after && !bus.issue(Step { before, after }) {
            return Err(recover(bus, switched));
        }
        let Some(v) = paired(bus).filter(|&v| controls(v) == after) else {
            return Err(recover(bus, switched));
        };
        trace[k] = v;
    }
    Ok(trace)
}

pub fn parse(line: &str, i: usize) -> Option<Trace> {
    let trace: Trace = crate::c6_reference::fields(line, "SDM", i)?;
    if !matches!(i, 1 | 2) {
        return None;
    }
    for (j, chunk) in trace.as_chunks::<4>().0.iter().enumerate() {
        if !chunk
            .iter()
            .copied()
            .map(controls)
            .eq(sequence(i == 2, j == 1))
        {
            return None;
        }
    }
    Some(trace)
}
