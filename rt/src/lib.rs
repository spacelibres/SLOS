//! Periodic executive. Independent diagnostic and background consumers.
#![no_std]
#![forbid(unsafe_code)]

pub mod beacon;
pub mod c6_agc_watch;
pub mod c6_analog;
pub mod c6_bank;
pub mod c6_bbadc;
pub mod c6_bbseq;
pub mod c6_clock;
pub mod c6_cold;
pub mod c6_digital;
pub mod c6_domain;
pub mod c6_edge;
pub mod c6_gain;
pub mod c6_gain_plan;
pub mod c6_index;
pub mod c6_iq_trial;
pub mod c6_live;
pub mod c6_meter;
pub mod c6_noise;
pub mod c6_path;
pub mod c6_pbus;
pub mod c6_queue;
pub mod c6_reference;
pub mod c6_rfpath;
pub mod c6_rx_iq;
pub mod c6_rx_switch;
pub mod c6_signal;
pub mod c6_stream;
pub mod c6_sync;
pub mod c6_synth;
pub mod c6_tap;
pub mod c6_wifi;
pub mod dc;
pub mod decimate;
pub mod device;
pub mod dsss;
pub mod external_timer;
pub mod hal;
pub mod handoff;
pub mod iq;
pub mod objects;
pub mod packet;
pub mod phy;
pub mod pool;
pub mod prefilter;
pub mod protection;
pub mod relay;
pub mod ring;
pub mod scheduler;
pub mod timer;
pub mod wifi;
pub mod window;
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
    Retry,
    Halted(Fault),
}

pub struct Executive<'a> {
    tx: Publisher<'a>,
    tap: Option<Publisher<'a>>,
    retries: u8,
    remaining: u8,
    started: bool,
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
            tap: None,
            retries: 0,
            remaining: 0,
            started: false,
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

    /// The first hardware edge establishes phase. Only this path allows a
    /// bounded recovery on the next tick. A failed tick produces no sample.
    pub fn with_background(mut self, tap: Publisher<'a>, retries: u8) -> Self {
        self.tap = Some(tap);
        self.retries = retries;
        self.remaining = retries;
        self
    }

    pub fn on_interrupt(&mut self, now: u64, acquire: impl FnOnce() -> Option<u16>) -> Event {
        if !self.started {
            self.next = now;
            self.started = true;
        }
        self.dispatch(now, true, acquire)
    }

    fn halt(&mut self, why: Fault) -> Event {
        self.fault = Some(why);
        Event::Halted(why)
    }

    /// Run at most once. The BSP must bound the duration of its acquisition callback.
    /// Missed periods are counted and skipped without changing the original phase.
    pub fn poll(&mut self, now: u64, acquire: impl FnOnce() -> Option<u16>) -> Event {
        self.dispatch(now, false, acquire)
    }

    fn dispatch(&mut self, now: u64, edge: bool, acquire: impl FnOnce() -> Option<u16>) -> Event {
        if let Some(f) = self.fault {
            return Event::Halted(f);
        }
        if now < self.last {
            return self.halt(Fault::Clock);
        }
        self.last = now;
        let p = u64::from(self.period.get());
        // An early interrupt can follow a late first edge. Accept at most
        // half a period of lead. Skip missed slots without catch-up bursts.
        if now < self.next && (!edge || self.next - now > p / 2) {
            return Event::Idle;
        }
        let late = now.saturating_sub(self.next);
        // Interrupt delivery jitter may put a missing edge just short of a
        // whole period. Match hardware edges to the nearest slot. Polling
        // keeps its original floor rule and never runs ahead of a deadline.
        let round_up = u64::from(edge && late % p > p / 2);
        let skipped = late / p + round_up;
        let advance = (p - late % p) + p * round_up;
        let Some(next) = now.max(self.next).checked_add(advance) else {
            return self.halt(Fault::Exhausted);
        };
        let Some(number) = self.number.checked_add(1) else {
            return self.halt(Fault::Exhausted);
        };
        self.next = next;
        self.max_late = self.max_late.max(saturate(late));
        self.missed = self.missed.saturating_add(saturate(skipped));
        let Some(adc) = acquire() else {
            self.missed = self.missed.saturating_add(1);
            if edge && self.remaining > 0 {
                self.remaining -= 1;
                return Event::Retry;
            }
            return self.halt(Fault::Acquisition);
        };
        self.remaining = self.retries;
        self.number = number;

        let s = Sample {
            core: self.core,
            number,
            start_us: now,
            adc,
            max_late_us: self.max_late,
            missed: self.missed,
            dropped: self.dropped,
        };
        if let Some(tap) = self.tap.as_mut() {
            let _ = tap.try_publish(s);
        }
        if self.tx.try_publish(s) {
            Event::Published
        } else {
            self.dropped = self.dropped.saturating_add(1);
            Event::Full
        }
    }
}
