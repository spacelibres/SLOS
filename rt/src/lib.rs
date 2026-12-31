//! Periodic real-time executive. One statically bound job, no USB or allocator.
#![no_std]
#![forbid(unsafe_code)]

use core::num::NonZeroU32;
use slos_ipc::{Publisher, Sample};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Clock,
    Exhausted,
    Acquisition,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Idle,
    Published,
    Full,
    Halted(Fault),
}

pub struct Executive<'a> {
    tx: Publisher<'a>,
    core: u8,
    period: NonZeroU32,
    next: u64,
    last: u64,
    number: u64,
    max_late: u32,
    missed: u32,
    dropped: u32,
    fault: Option<Fault>,
}

fn saturate(t: u64) -> u32 {
    u32::try_from(t).unwrap_or(u32::MAX)
}

impl<'a> Executive<'a> {
    pub fn new(tx: Publisher<'a>, core: u8, first: u64, period_us: NonZeroU32) -> Self {
        Self {
            tx,
            core,
            period: period_us,
            next: first,
            last: 0,
            number: 0,
            max_late: 0,
            missed: 0,
            dropped: 0,
            fault: None,
        }
    }

    fn halt(&mut self, why: Fault) -> Event {
        self.fault = Some(why);
        Event::Halted(why)
    }

    /// Run at most once. The BSP must bound the duration of its acquisition callback.
    /// Missed periods are counted and skipped without changing the original phase.
    pub fn poll(&mut self, now: u64, acquire: impl FnOnce() -> Option<u16>) -> Event {
        if let Some(f) = self.fault {
            return Event::Halted(f);
        }
        if now < self.last {
            return self.halt(Fault::Clock);
        }
        self.last = now;
        let Some(late) = now.checked_sub(self.next) else {
            return Event::Idle;
        };
        let p = u64::from(self.period.get());
        let Some(next) = now.checked_add(p - late % p) else {
            return self.halt(Fault::Exhausted);
        };
        let Some(number) = self.number.checked_add(1) else {
            return self.halt(Fault::Exhausted);
        };
        let Some(adc) = acquire() else {
            return self.halt(Fault::Acquisition);
        };
        self.number = number;
        self.next = next;
        self.max_late = self.max_late.max(saturate(late));
        self.missed = self.missed.saturating_add(saturate(late / p));
        let s = Sample {
            core: self.core,
            number,
            start_us: now,
            adc,
            max_late_us: self.max_late,
            missed: self.missed,
            dropped: self.dropped,
        };
        if self.tx.try_publish(s) {
            Event::Published
        } else {
            self.dropped = self.dropped.saturating_add(1);
            Event::Full
        }
    }
}
