//! C6 receive gain schedule, in register codes, not dB. No MMIO or calibration.
//! A selector is a projection of a row. It cannot recover the gain memory.
use crate::c6_analog;

pub const BASE: usize = crate::c6_digital::BASE + crate::c6_digital::WINDOW;
pub const WORDS: usize = 4;
pub const WINDOW: usize = WORDS * crate::c6_live::TICKS.len();

/// PBUS 0 (RF) brackets PBUS 1 (baseband). Ignore unrelated fields.
/// A changing RF read is legitimate, but never identify a row from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub rf: [u32; 2],
    pub bb: u32,
}
impl Route {
    pub fn parse(line: &str, i: usize, analog: c6_analog::Pair) -> Option<Self> {
        Self::for_mode(line, i, analog, "gaincode6")
    }
    pub fn for_mode(line: &str, i: usize, analog: c6_analog::Pair, mode: &str) -> Option<Self> {
        let [a, b, c, d]: [u32; WORDS] = crate::c6_reference::fields(line, "ROUTE", i)?;
        (i < 20
            && (a | d) <= 0x3ffff
            && b == c
            && b == analog[2]
            && b == analog[6]
            && b == for_window(mode, i / 5).unwrap_or(0))
        .then_some(Self { rf: [a, d], bb: b })
    }
    pub fn candidate(self, bank: Bank) -> Option<u8> {
        if self.rf[0] != self.rf[1] || self.rf[0] > 0x3ffff || self.bb >> 9 != 0x189 {
            return None;
        }
        let mut candidates = bank.candidates((self.bb & 511) as u16).filter(|&a| {
            bank.entry(a)
                .is_some_and(|r| u32::from(r.rf()) == self.rf[0] >> 9)
        });
        let first = candidates.next()?;
        candidates.next().is_none().then_some(first)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bank {
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    bank: Bank,
    address: u8,
    stage: u8,
    step: u8,
}

impl Bank {
    pub const fn addresses(self) -> core::ops::RangeInclusive<u8> {
        match self {
            Self::Primary => 0..=79,
            Self::Secondary => 80..=151,
        }
    }
    /// Each RF stage restarts the baseband ramp. The final stage includes
    /// the first code above the comparison threshold (33 or 28).
    pub const fn entry(self, address: u8) -> Option<Entry> {
        let (first, last, starts): (u8, u8, &[u8]) = match self {
            Self::Primary => (0, 79, &[0, 11, 21, 27, 33, 39, 45, 53]),
            Self::Secondary => (80, 151, &[0, 11, 25, 31, 36, 42, 50]),
        };
        if address < first || address > last {
            return None;
        }
        let index = address - first;
        let mut i = starts.len() - 1;
        while index < starts[i] {
            i -= 1;
        }
        let seed = match (self, i) {
            (Self::Primary, 0) => 3,
            (Self::Secondary, 0 | 1) => 0,
            _ => 8,
        };
        Some(Entry {
            bank: self,
            address,
            stage: i as u8,
            step: seed + index - starts[i],
        })
    }
    pub fn candidates(self, bb: u16) -> impl Iterator<Item = u8> {
        self.addresses()
            .filter(move |&a| self.entry(a).is_some_and(|r| r.bb() == bb))
    }
}

impl Entry {
    pub const fn address(self) -> u8 {
        self.address
    }
    pub const fn stage(self) -> u8 {
        self.stage
    }
    pub const fn step(self) -> u8 {
        self.step
    }
    pub const fn rf(self) -> u8 {
        [0x40, 0x41, 0x43, 0x6b, 0x77, 0x79, 0x7b, 0x7f]
            [self.stage as usize + matches!(self.bank, Bank::Secondary) as usize]
    }
    /// Six steps per coarse level. The coarse field is a thermometer code.
    pub const fn bb(self) -> u16 {
        let coarse = 64 - (64 >> (self.step / 6));
        ((self.step % 6) as u16) * 64 + coarse
    }
    /// Reconstruct a data tuple offline. No write strobe, destination or
    /// default trim. DC offsets must be supplied for this stage and bank.
    pub fn encode(self, trim: Trim) -> Option<[u32; 3]> {
        if trim.bank != self.bank || trim.stage != self.stage || trim.dc.iter().any(|&v| v >= 512) {
            return None;
        }
        let (iq, first, second) = match (self.bank, trim.primary) {
            (Bank::Primary, Some([iq, x, y])) if iq < 8192 && x < 512 && y < 512 => (iq, x, y),
            (Bank::Secondary, None) => (0, 256, 256),
            _ => return None,
        };
        let [x, y] = trim.dc.map(u32::from);
        let bb = u32::from(self.bb());
        let config = u32::from(trim.config);
        let rf = u32::from(self.rf());
        Some([
            u32::from(iq) | (u32::from(second) << 13) | (y << 22) | (u32::from(first & 1) << 31),
            u32::from(first >> 1)
                | (x << 8)
                | (bb >> 6) << 17
                | (bb & 63) << 20
                | (config & 7) << 29,
            config >> 6 | (rf & 63) << 2,
        ])
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trim {
    pub bank: Bank,
    pub stage: u8,
    pub dc: [u16; 2],
    /// Primary-only 13-bit IQ word and two nine-bit values.
    pub primary: Option<[u16; 3]>,
    pub config: u8,
}

/// Only these two preselected baseband codes may enter the RX port.
/// The first selector is the previously tested RX setting, independent of RF stage.
pub const fn trial(window: usize) -> Option<[u32; 2]> {
    let address = match window {
        1 => 50,
        2 => 78,
        _ => return None,
    };
    match Bank::Primary.entry(address) {
        Some(e) => Some([0x189, e.bb() as u32]),
        None => None,
    }
}
pub const fn expected(window: usize) -> Option<u32> {
    match trial(window) {
        Some([hi, lo]) => Some((hi << 9) | lo),
        None => None,
    }
}
pub fn running(line: &str, i: usize) -> Option<c6_analog::Pair> {
    running_mode(line, i, "gaincode6")
}
pub fn for_window(mode: &str, window: usize) -> Option<u32> {
    expected(
        if matches!(
            mode,
            "rfsel6" | "aux6" | "cfg6" | "track6" | "sdm6" | "noise6" | "stream6" | "pace6"
        ) && window == 2
        {
            1
        } else {
            window
        },
    )
}
pub fn running_mode(line: &str, i: usize, mode: &str) -> Option<c6_analog::Pair> {
    let row = c6_analog::pure(line, i)?;
    let selector = for_window(mode, i / 5).unwrap_or(0);
    (row[2] == selector && row[6] == selector).then_some(row)
}
