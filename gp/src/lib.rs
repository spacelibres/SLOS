//! Cooperative service executive. The console has read-only authority on one channel.
#![no_std]
#![forbid(unsafe_code)]
use slos_ipc::{Sample, Subscriber};

pub mod console;
pub mod direct;
pub mod radio;
pub mod station;
pub mod watchdog;
pub const ABI: u8 = 2;
pub const MAX_LINE: usize = 16;
#[cfg(feature = "delivery-lab")]
pub const RING_KEYS: [&str; 6] = [
    "RGPATH",
    "RGLONG",
    "RGLONGTIME",
    "RGLONGEDGE",
    "RGCOUNTS",
    "RGSTAMPS",
];
#[cfg(all(feature = "ring-lab", not(feature = "delivery-lab")))]
pub const RING_KEYS: [&str; 43] = [
    "RGPATH",
    "RGTIME",
    "RGFIRST",
    "RGSECOND",
    "RGRUN",
    "RGTHIRD",
    "RGFOURTH",
    "RGREPEAT",
    "RGBENCH",
    "RGFAST",
    "RGSEGA",
    "RGSEGB",
    "RGSEGC",
    "RGSEGD",
    "RGSEGE",
    "RGSEGF",
    "RGSEGG",
    "RGSEGH",
    "RGSEGI",
    "RGSEGJ",
    "RGSEGK",
    "RGSEGL",
    "RGSEGM",
    "RGSEGN",
    "RGSEGO",
    "RGSEGP",
    "RGLATE",
    "RGSLOWA",
    "RGSLOWB",
    "RGLONG",
    "RGLONGTIME",
    "RGLONGEDGE",
    "RGNEAR",
    "RGNEARTIME",
    "RGNEAREDGE",
    "RGMISS",
    "RGMISSTIME",
    "RGMISSEDGE",
    "RGBACK",
    "RGBACKTIME",
    "RGBACKEDGE",
    "RGCOUNTS",
    "RGSTAMPS",
];
#[cfg(all(feature = "ring-lab", feature = "rx-lab"))]
pub const RING_BASE: usize = 5 + RX_KEYS.len();
#[cfg(all(feature = "ring-lab", not(feature = "rx-lab")))]
pub const RING_BASE: usize = 5;
#[cfg(feature = "rx-lab")]
pub const RX_KEYS: [&str; 47] = [
    "RXPATH",
    "RXBASE",
    "RXCLOCK",
    "RXPBUS",
    "RXON",
    "RXOFF",
    "RXAGAIN",
    "RXNEXT",
    "RXLAST",
    "RXMID",
    "RXFAST",
    "RXBACK",
    "RXSTATS",
    "RXDAL",
    "RXDAH",
    "RXDBL",
    "RXDBH",
    "RXDCL",
    "RXDCH",
    "RXDDL",
    "RXDDH",
    "RXDREF",
    "RXDSTEP",
    "RXDFIT",
    "RXDTEST",
    "RXDRETURN",
    "RXDSET",
    "RXDELAY",
    "RXREBOOT",
    "RXHLOW",
    "RXHLSTART",
    "RXHLFIX",
    "RXHHIGH",
    "RXHHSTART",
    "RXHHFIX",
    "RXGA",
    "RXGB",
    "RXGC",
    "RXGD",
    "RXGE",
    "RXGF",
    "RXGG",
    "RXGEND",
    "RXGSET",
    "RXGLEN",
    "RXLONG",
    "RXLONGIQ",
];

#[derive(Debug, Eq, PartialEq, Clone, Copy)]
pub enum Reply {
    Hello,
    /// Fixed 4-digit base-26 ticket and current GP progress.
    Ticket(u32, u32),
    Data(Sample),
    Empty,
    Denied,
    Stale,
    Invalid,
    Progress(u32),
    Offline,
    Frame,
    Status,
    Kernel,
    Fault,
    Bench,
    Objects,
    Capture,
    Profile,
    Timing,
    #[cfg(feature = "iq-lab")]
    IqTest,
    #[cfg(feature = "phy-lab")]
    Phy,
    #[cfg(feature = "dump-lab")]
    Dump(usize),
}

pub struct Service<'a> {
    rx: Subscriber<'a>,
    expected_core: u8,
    ttl_us: u32,
    buf: [u8; MAX_LINE],
    len: usize,
    reject: bool,
    previous: u64,
    seen: u32,
    last_progress: u64,
    last_poll: u64,
    offline: bool,
    timeout_us: u32,
}

impl<'a> Service<'a> {
    pub fn new(
        rx: Subscriber<'a>,
        expected_core: u8,
        ttl_us: u32,
        start: u64,
        timeout_us: u32,
    ) -> Self {
        Self {
            rx,
            expected_core,
            ttl_us,
            buf: [0; MAX_LINE],
            len: 0,
            reject: false,
            previous: 0,
            seen: 0,
            last_progress: start,
            last_poll: start,
            offline: false,
            timeout_us,
        }
    }
    /// Poll before serving each I/O batch, even when the console is idle.
    /// A detected stall or clock regression requires trusted reinitialization.
    pub fn supervise(&mut self, now: u64) {
        if self.offline {
            return;
        }
        if now < self.last_poll || now - self.last_progress >= u64::from(self.timeout_us) {
            self.offline = true;
            return;
        }
        self.last_poll = now;
        let progress = self.rx.progress();
        if self.seen != progress {
            self.seen = progress;
            self.last_progress = now;
        }
    }
    pub fn live(&self) -> bool {
        !self.offline
    }
    /// One bounded work unit. Reject the entire line until LF after any error.
    pub fn dispatch(&mut self, b: u8, clock: impl FnOnce() -> u64) -> Option<Reply> {
        if b != b'\n' {
            if self.len == MAX_LINE || !b.is_ascii_uppercase() {
                self.reject = true;
            } else if !self.reject {
                self.buf[self.len] = b;
                self.len += 1;
            }
            return None;
        }
        let len = core::mem::take(&mut self.len);
        if core::mem::take(&mut self.reject) {
            return Some(Reply::Denied);
        }
        Some(match &self.buf[..len] {
            #[cfg(feature = "iq-lab")]
            b"IQTEST" => {
                if self.offline {
                    Reply::Offline
                } else {
                    Reply::IqTest
                }
            }
            #[cfg(feature = "phy-lab")]
            b"PHY" => {
                if self.offline {
                    Reply::Offline
                } else {
                    Reply::Phy
                }
            }
            #[cfg(feature = "dump-lab")]
            key @ (b"DUMP" | b"DUMPBUS" | b"DUMPMEM" | b"DUMPMID" | b"DUMPFAST") => {
                if self.offline {
                    Reply::Offline
                } else {
                    Reply::Dump(match key {
                        b"DUMP" => 0,
                        b"DUMPBUS" => 1,
                        b"DUMPMEM" => 2,
                        b"DUMPMID" => 3,
                        _ => 4,
                    })
                }
            }
            #[cfg(feature = "ring-lab")]
            key if key.starts_with(b"RG") => {
                match RING_KEYS.iter().position(|k| k.as_bytes() == key) {
                    Some(_) if self.offline => Reply::Offline,
                    Some(i) => Reply::Dump(RING_BASE + i),
                    None => Reply::Denied,
                }
            }
            #[cfg(feature = "rx-lab")]
            key if key.starts_with(b"RX") => match RX_KEYS.iter().position(|k| k.as_bytes() == key)
            {
                Some(_) if self.offline => Reply::Offline,
                Some(index) => Reply::Dump(5 + index),
                None => Reply::Denied,
            },
            b"HELLO" => Reply::Hello,
            [b'T', b'A', b'G', code @ ..] if code.len() == 4 => {
                if self.offline {
                    Reply::Offline
                } else {
                    // Only A-Z can reach this point. 26^4 fits u32.
                    let tag = code.iter().fold(0u32, |n, b| n * 26 + u32::from(*b - b'A'));
                    Reply::Ticket(tag, self.seen)
                }
            }
            b"FAULT" => Reply::Fault,
            b"READ" | b"HEALTH" | b"FRAME" | b"KERNEL" | b"BENCH" | b"OBJECTS" | b"CAPTURE"
            | b"PROFILE" | b"TIMING" | b"STATUS"
                if self.offline =>
            {
                Reply::Offline
            }
            b"FRAME" => Reply::Frame,
            b"STATUS" => Reply::Status,
            b"KERNEL" => Reply::Kernel,
            b"BENCH" => Reply::Bench,
            b"OBJECTS" => Reply::Objects,
            b"CAPTURE" => Reply::Capture,
            b"PROFILE" => Reply::Profile,
            b"TIMING" => Reply::Timing,
            b"HEALTH" => Reply::Progress(self.seen),
            b"READ" => self.read(clock),
            _ => Reply::Denied,
        })
    }
    fn read(&mut self, clock: impl FnOnce() -> u64) -> Reply {
        let Some(s) = self.rx.try_take() else {
            return Reply::Empty;
        };
        if s.core != self.expected_core || s.number <= self.previous {
            return Reply::Invalid;
        }
        let Some(age) = clock().checked_sub(s.start_us) else {
            return Reply::Invalid;
        };
        self.previous = s.number;
        if age > u64::from(self.ttl_us) {
            return Reply::Stale;
        }
        Reply::Data(s)
    }
}
