//! Bounded, reversible C6 receive IQ trials. No register addresses or
//! register values are supplied by USB. The TX half is never selected.
use crate::{c6_digital::Row, c6_reference::fields, c6_rx_iq::Correction};

pub const BASE: usize = crate::c6_digital::BASE + crate::c6_digital::WINDOW;
pub const WORDS: usize = 19;
pub const CONTROL: u32 = 3 << 29;
pub const STEP: u32 = 1 << 16;
pub type Snapshot = [u32; 3]; // BB_CFG, IQ, PA timing word

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trial {
    Baseline,
    Controls,
    Unit,
}
impl Trial {
    pub fn select(step: bool, profile: u32) -> Option<Self> {
        match (step, profile) {
            (false, 23) => Some(Self::Baseline),
            (false, 24) | (true, 23) => Some(Self::Controls),
            (true, 24) => Some(Self::Unit),
            _ => None,
        }
    }
    pub fn stages(self) -> [Snapshot; 3] {
        // Only the reset IQ word and observed stopped controls are accepted.
        let initial = [2, 0, 0x2624_0c02];
        let mut ready = initial;
        if self != Self::Baseline {
            ready[1] |= CONTROL;
        }
        let mut armed = ready;
        if self == Self::Unit {
            armed[1] = Correction::bounded(1, 0).merge(ready[1]);
        }
        [initial, ready, armed]
    }
}

/// Implementations must reject any write with the receiver active, or if
/// ownership, TX power, clocks or the old word no longer agree.
pub trait Stopped {
    fn snapshot(&self) -> Option<Snapshot>;
    fn replace(&mut self, expected: Snapshot, next: Snapshot) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    NotReady,
    Restored,
    RestoreFailed,
}

#[derive(Debug)]
pub struct Session {
    pub before: Snapshot,
    pub controls: Snapshot,
    pub armed: Snapshot,
}
fn transition(p: &mut impl Stopped, from: Snapshot, to: Snapshot) -> bool {
    p.snapshot() == Some(from) && (from == to || p.replace(from, to)) && p.snapshot() == Some(to)
}
impl Session {
    pub fn start(p: &mut impl Stopped, trial: Trial) -> Result<Self, Fault> {
        let [before, controls, armed] = trial.stages();
        if p.snapshot() != Some(before) {
            return Err(Fault::NotReady);
        }
        let session = Self {
            before,
            controls,
            armed,
        };
        if transition(p, before, controls) && transition(p, controls, armed) {
            Ok(session)
        } else {
            session.restore(p)?;
            Err(Fault::Restored)
        }
    }
    /// Re-read after a lost acknowledgement. A failed attempt may have
    /// taken effect. Never roll an unrecognized word into a known value.
    fn restore(&self, p: &mut impl Stopped) -> Result<(), Fault> {
        for _ in 0..4 {
            let Some(word) = p.snapshot() else { continue };
            if word == self.before {
                return Ok(());
            }
            if word == self.armed && self.armed != self.controls {
                p.replace(self.armed, self.controls);
            } else if word == self.controls {
                p.replace(self.controls, self.before);
            } else {
                return Err(Fault::RestoreFailed);
            }
        }
        if p.snapshot() == Some(self.before) {
            Ok(())
        } else {
            Err(Fault::RestoreFailed)
        }
    }
    pub fn finish(self, p: &mut impl Stopped) -> Result<[Snapshot; 3], Fault> {
        let tail = p.snapshot();
        let intermediate = transition(p, self.armed, self.controls).then_some(self.controls);
        self.restore(p)?;
        if tail != Some(self.armed) || intermediate.is_none() || p.snapshot() != Some(self.before) {
            return Err(Fault::Restored);
        }
        Ok([self.armed, self.controls, self.before])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Audit {
    pub stages: [Snapshot; 6],
    pub polls: u32,
}
impl Audit {
    pub fn live(&self, row: Row) -> bool {
        [row[0], row[3], row[6]] == self.stages[2]
    }
}
pub fn verify(line: &str, mode: &str, index: usize) -> Option<Audit> {
    if !(1..=2).contains(&index) || !matches!(mode, "iqctrl6" | "iqstep6") {
        return None;
    }
    let [a, b, c] = Trial::select(mode == "iqstep6", 22 + index as u32)?.stages();
    let values: [u32; WORDS] = fields(line, "RXIQ", index)?;
    let stages = [a, b, c, c, b, a];
    (values[..18] == *stages.as_flattened() && values[18] == 250).then_some(Audit {
        stages,
        polls: values[18],
    })
}
