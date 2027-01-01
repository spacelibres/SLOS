//! Bounded, stopped C6 RX selection. No writable tables or caller-supplied codes.
//! PBUS 1 is cleared and restored separately by the baseband driver.
use crate::{
    c6_gain_plan::Route,
    c6_pbus::{RX_AUX, Sample, Selectors},
};

const AUX: u8 = 1;
const RF: u8 = 2;
const CONFIG: u8 = 4;
/// Static receiver parameter in the inspected images, not a measured trim.
const RX_PARAMETER: u32 = 0xbf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Base,
    Auxiliary,
    Configured,
}
impl Profile {
    pub fn from_window(mode: &str, i: usize) -> Option<Self> {
        match (mode, i) {
            ("rfsel6", 2) | ("aux6", 1) => Some(Self::Base),
            ("aux6", 2) | ("cfg6", 1) => Some(Self::Auxiliary),
            ("cfg6", 2) | ("track6" | "sdm6" | "noise6" | "stream6" | "pace6", 1 | 2) => {
                Some(Self::Configured)
            }
            _ => None,
        }
    }
    fn mask(self) -> u8 {
        match self {
            Self::Base => RF,
            Self::Auxiliary => AUX | RF,
            Self::Configured => AUX | RF | CONFIG,
        }
    }
}

fn projection(mask: u8) -> Selectors {
    let mut s = Selectors::default();
    if mask & AUX != 0 {
        s.aux = RX_AUX;
    }
    if mask & RF != 0 {
        s.rf = 64 << 9;
    }
    if mask & CONFIG != 0 {
        s.rf |= RX_PARAMETER;
    }
    s
}

pub fn window(mode: &str, line: &str, i: usize, route: Route) -> Option<Sample> {
    if !matches!(
        mode,
        "rfsel6" | "aux6" | "cfg6" | "track6" | "sdm6" | "noise6" | "stream6" | "pace6"
    ) {
        return None;
    }
    let s = Sample::passive(line, i, route)?;
    let mut expected = projection(Profile::from_window(mode, i / 5).map_or(0, Profile::mask));
    if matches!(i / 5, 1 | 2) {
        expected.bb = 393 * 512 + 112;
    }
    (s.stable() == Some(expected) && route.rf == [expected.rf; 2]).then_some(s)
}

/// Implementations must check exclusive ownership, idle bus, stopped MAC,
/// TX disabled, RX clocks and manual hold immediately before every pulse.
pub trait Port {
    fn read(&mut self) -> Option<Selectors>;
    fn pulse(&mut self, step: Step) -> Outcome;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Rejected,
    Uncertain,
    Applied,
}

#[derive(Clone, Copy, Debug)]
pub struct Step {
    from: u8,
    field: u8,
}
impl Step {
    /// Both snapshots must match and the command strobe must start low.
    pub fn images(self, idle: u32, a: Selectors, b: Selectors) -> Option<[u32; 3]> {
        if idle & 3 != 1 || a != b || a != projection(self.from) {
            return None;
        }
        let (port, sub, on) = match self.field {
            AUX => (4, 2, 1),
            RF => (0, 1, 64),
            CONFIG => (0, 2, RX_PARAMETER),
            _ => return None,
        };
        let value = if self.from & self.field == 0 { on } else { 0 };
        let low = (idle & !0x1fffe) | (sub << 15) | (value << 6) | (port << 2);
        Some([low, low | 2, low])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Refused,
    Restored,
    Uncertain,
}

/// Only slots whose strobe was actually attempted may be undone.
#[must_use = "stop MAC and deselect PBUS 1 before calling release"]
pub struct Lease {
    mask: u8,
}
impl Lease {
    pub fn enter(port: &mut impl Port, profile: Profile) -> Result<Self, Error> {
        let mut mask = 0;
        for field in [AUX, RF, CONFIG] {
            if profile.mask() & field == 0 {
                continue;
            }
            let step = Step { from: mask, field };
            let result = port.pulse(step);
            if result != Outcome::Rejected {
                mask |= field;
            }
            if result != Outcome::Applied || !matches_twice(port, mask) {
                if mask == 0 {
                    return Err(Error::Refused);
                }
                // A missing acknowledgement may mean the last strobe was ignored.
                if result != Outcome::Rejected && matches_twice(port, mask ^ field) {
                    mask ^= field;
                }
                Self { mask }.release(port)?;
                return Err(Error::Restored);
            }
        }
        Ok(Self { mask })
    }
    /// RX off order from the matching sequencer. Clear 0.1 first so the
    /// parameter and auxiliary control change with the RF stage deselected.
    pub fn release(mut self, port: &mut impl Port) -> Result<(), Error> {
        for field in [RF, CONFIG, AUX] {
            if self.mask & field == 0 {
                continue;
            }
            let next = self.mask ^ field;
            for _ in 0..2 {
                if !matches_twice(port, self.mask) {
                    return Err(Error::Uncertain);
                }
                let result = port.pulse(Step {
                    from: self.mask,
                    field,
                });
                if result != Outcome::Rejected && matches_twice(port, next) {
                    self.mask = next;
                    break;
                }
            }
            if self.mask != next {
                return Err(Error::Uncertain);
            }
        }
        if matches_twice(port, 0) {
            Ok(())
        } else {
            Err(Error::Uncertain)
        }
    }
}
fn matches_twice(port: &mut impl Port, mask: u8) -> bool {
    let expected = Some(projection(mask));
    port.read() == expected && port.read() == expected
}
