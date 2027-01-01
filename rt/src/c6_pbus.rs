//! C6 receive-only PBUS selection. This module owns no MMIO and never
//! touches the shared gain/sequencer SRAM or the auxiliary power groups.
use crate::{
    c6_gain_plan::{Bank, Route},
    c6_reference::fields,
};

pub const WORDS: usize = 12;
pub const BASE: usize = crate::c6_gain_plan::BASE + crate::c6_gain_plan::WINDOW;
pub const WINDOW: usize = WORDS * crate::c6_live::TICKS.len();
pub type Row = [u32; WORDS];
pub const RX_AUX: u32 = 1 << 9;
pub const fn ranges() -> [u32; 6] {
    let mut registers = [0; 6];
    let mut address = 0;
    let mut i = 0;
    while i < 12 {
        let last = address + [8, 5, 8, 5, 3, 1][i % 6] - 1;
        registers[i / 2] |= (address | (last << 8)) << ((i % 2) * 16);
        address = last + 1;
        i += 1;
    }
    registers
}
/// Inclusive start/end bytes. Reject gaps, reversed rows and wraparound.
/// This describes the address footprint only. It never reads SRAM.
pub fn layout(words: [u32; 6]) -> Option<[u16; 12]> {
    let mut lengths = [0; 12];
    let mut next = 0u16;
    for (i, len) in lengths.iter_mut().enumerate() {
        let pair = (words[i / 2] >> (16 * (i % 2))) as u16;
        let start = pair & 255;
        let end = pair >> 8;
        if start != next || end < start {
            return None;
        }
        next = end + 1;
        *len = next - start;
    }
    Some(lengths)
}

/// Decode a full nine-bit selection from an offline sequencer word.
/// Reject partial masks, special opcodes and unobserved register groups.
/// Not a PBUS command. No low-level write path accepts this type.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Selection {
    pub port: u8,
    pub sub: u8,
    pub value: u16,
}
impl Selection {
    pub fn decode(word: u32) -> Option<Self> {
        let port = (word >> 20) as u8;
        let sub = (word >> 18 & 3) as u8;
        if word >> 24 != 0
            || word & 511 != 511
            || !matches!((port, sub), (0 | 1 | 4, 1 | 2) | (5, 1))
        {
            return None;
        }
        Some(Self {
            port,
            sub,
            value: ((word >> 9) & 511) as u16,
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Selectors {
    pub rf: u32,
    pub bb: u32,
    /// PBUS 4.1, 4.2, 5.1 in increasing significance, nine bits each.
    pub aux: u32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub before: Selectors,
    pub after: Selectors,
    pub bounds: [u32; 6],
}
impl Sample {
    pub fn parse(line: &str, tag: &str, i: usize) -> Option<Self> {
        let row: Row = fields(line, tag, i)?;
        let read = |j: usize| {
            let (rf, bb, aux) = (row[j], row[j + 1], row[j + 2]);
            ((rf | bb) < 1 << 18 && aux < 1 << 27).then_some(Selectors { rf, bb, aux })
        };
        Some(Self {
            before: read(0)?,
            after: read(3)?,
            bounds: row[6..].try_into().ok()?,
        })
    }
    pub fn stable(self) -> Option<Selectors> {
        (self.before == self.after).then_some(self.before)
    }
    /// Range equality is not sequencer memory verification.
    pub fn bound_matches(self) -> u8 {
        self.bounds
            .iter()
            .zip(ranges())
            .enumerate()
            .fold(0, |m, (i, (&a, b))| m | u8::from(a == b) << i)
    }
    pub fn candidate(self, bank: Bank) -> Option<u8> {
        let s = self.stable()?;
        Route {
            rf: [s.rf; 2],
            bb: s.bb,
        }
        .candidate(bank)
    }
    /// The second active window adds only RX 0.1. Require both the
    /// independent ROUTE brackets and the full selector sweep to agree.
    pub fn rf_window(line: &str, i: usize, route: Route) -> Option<Self> {
        let s = Self::passive(line, i, route)?;
        let rf = if i / 5 == 2 { 64 << 9 } else { 0 };
        let bb = crate::c6_gain_plan::for_window("rfsel6", i / 5).unwrap_or(0);
        (route.rf == [rf; 2] && s.stable() == Some(Selectors { rf, bb, aux: 0 })).then_some(s)
    }

    pub fn passive(line: &str, i: usize, route: Route) -> Option<Self> {
        let sample = Self::parse(line, "PBUS", i)?;
        (i < 20 && sample.before.bb == route.bb && sample.after.bb == route.bb).then_some(sample)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Capture {
    pub timed: [Sample; 4],
    callbacks: [Sample; crate::c6_digital::LIMIT],
    used: usize,
}
impl Capture {
    pub(crate) fn read_calls(
        &mut self,
        lines: &mut core::str::Lines<'_>,
        count: u32,
    ) -> Option<()> {
        self.used = (count as usize).min(self.callbacks.len());
        for (i, s) in self.callbacks[..self.used].iter_mut().enumerate() {
            *s = Sample::parse(lines.next()?, "RXBUS", i)?;
        }
        Some(())
    }
    pub fn calls(&self) -> &[Sample] {
        &self.callbacks[..self.used]
    }
}

/// The caller owns the bus, inhibits automatic changes, verifies clocks,
/// MAC stop and TX power off for every operation. Failure is fail-closed.
pub trait Stopped {
    fn snapshot(&mut self) -> Option<Selectors>;
    fn apply(&mut self, expected: Selectors, command: Command) -> bool;
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    slot: u8,
    value: u16,
}
impl Command {
    /// Rising strobe image. Caller must wait for idle and clear bit 1.
    pub fn pulse(self, idle: u32) -> Option<u32> {
        if idle & 3 != 1 {
            return None;
        }
        let port = u32::from(self.slot / 2);
        let sub = u32::from(self.slot % 2 + 1);
        Some((idle & !0x1fffe) | (sub << 15) | (u32::from(self.value) << 6) | (port << 2) | 2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    NotReady,
    Restored,
    Uncertain,
}

/// A stopped transaction always starts with RF and BB deselected.
/// Recover only from prefixes actually attempted, even on lost ACK.
#[must_use = "call finish after stopping the receiver"]
pub struct Session {
    states: [Selectors; 5],
    attempted: usize,
}
impl Session {
    pub fn start(port: &mut impl Stopped, index: u8, config: u8) -> Result<Self, Fault> {
        let row = Bank::Primary.entry(index).ok_or(Fault::NotReady)?;
        let idle = Selectors {
            rf: 0,
            bb: 0,
            aux: RX_AUX,
        };
        if port.snapshot() != Some(idle) || port.snapshot() != Some(idle) {
            return Err(Fault::NotReady);
        }
        let mut s = Self {
            states: [idle; 5],
            attempted: 0,
        };
        let values = [u16::from(row.rf()), u16::from(config), 393, row.bb()];
        for (i, value) in values.into_iter().enumerate() {
            let old = s.states[i];
            let mut next = old;
            let word = if i < 2 { &mut next.rf } else { &mut next.bb };
            *word |= u32::from(value) << if i % 2 == 0 { 9 } else { 0 };
            s.states[i + 1] = next;
            if port.snapshot() != Some(old) {
                s.restore(port)?;
                return Err(Fault::Restored);
            }
            s.attempted = i + 1;
            if (old != next
                && !port.apply(
                    old,
                    Command {
                        slot: i as u8,
                        value,
                    },
                ))
                || port.snapshot() != Some(next)
            {
                s.restore(port)?;
                return Err(Fault::Restored);
            }
        }
        Ok(s)
    }
    pub fn selected(&self) -> Selectors {
        self.states[4]
    }
    fn restore(&mut self, port: &mut impl Stopped) -> Result<(), Fault> {
        for _ in 0..10 {
            let Some(now) = port.snapshot() else { continue };
            let Some(n) = self.states[..=self.attempted]
                .iter()
                .position(|&s| s == now)
            else {
                return Err(Fault::Uncertain);
            };
            if n == 0 {
                if port.snapshot() == Some(now) {
                    return Ok(());
                }
                continue;
            }
            self.attempted = n;
            let _ = port.apply(
                now,
                Command {
                    slot: (n - 1) as u8,
                    value: 0,
                },
            );
        }
        Err(Fault::Uncertain)
    }
    pub fn finish(mut self, port: &mut impl Stopped) -> Result<(), Fault> {
        let ok = port.snapshot() == Some(self.selected());
        self.restore(port)?;
        if ok { Ok(()) } else { Err(Fault::Restored) }
    }
}

/// ROM and RAM RX-on agree on PBUS 0.1. Only a zero baseline may be
/// entered and no other slot or data value is exposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RfEdge {
    Enter,
    Leave,
}
impl RfEdge {
    pub fn images(self, idle: u32, before: Selectors) -> Option<[u32; 3]> {
        let (old, value) = match self {
            Self::Enter => (0, 64),
            Self::Leave => (64, 0),
        };
        if before
            != (Selectors {
                rf: old << 9,
                bb: 0,
                aux: 0,
            })
        {
            return None;
        }
        let high = Command { slot: 0, value }.pulse(idle)?;
        Some([high & !2, high, high & !2])
    }
    pub const fn expected(self) -> Selectors {
        Selectors {
            rf: match self {
                Self::Enter => 64 << 9,
                Self::Leave => 0,
            },
            bb: 0,
            aux: 0,
        }
    }
}
