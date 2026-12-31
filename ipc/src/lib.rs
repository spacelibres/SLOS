//! One producer, one consumer, no allocation or blocking in either direction.
#![no_std]
#![forbid(unsafe_code)]

pub mod delivery;
pub mod iq;
pub mod stream;

use core::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};

/// A copy-only record. No pointers, DMA descriptors or device handles cross domains.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Sample {
    pub core: u8,
    pub number: u64,
    pub start_us: u64,
    pub adc: u16,
    pub max_late_us: u32,
    pub missed: u32,
    pub dropped: u32,
}

/// One slot. A full slot keeps the oldest unread sample. No overwrite, even on overload.
#[derive(Default)]
pub struct Channel {
    full: AtomicBool,
    progress: AtomicU32,
    words: [AtomicU32; 8],
}

pub struct Publisher<'a>(&'a Channel);
pub struct Subscriber<'a>(&'a Channel);

impl Channel {
    /// The exclusive borrow prevents creating a second pair for the live channel.
    ///
    /// ```compile_fail
    /// let mut bus = slos_ipc::Channel::default();
    /// let (tx, rx) = bus.split();
    /// let again = bus.split();
    /// drop((tx, rx, again));
    /// ```
    pub fn split(&mut self) -> (Publisher<'_>, Subscriber<'_>) {
        // Reusing storage starts a fresh session; never disclose an old sample.
        *self.full.get_mut() = false;
        *self.progress.get_mut() = 0;
        (Publisher(self), Subscriber(self))
    }
}

impl Publisher<'_> {
    #[must_use]
    pub fn try_publish(&mut self, s: Sample) -> bool {
        // Independent liveness signal, never used to synchronize payload reads.
        self.0.progress.store(s.number as u32, Relaxed);
        if self.0.full.load(Acquire) {
            return false;
        }
        let words = [
            u32::from(s.adc) | (u32::from(s.core) << 16),
            s.number as u32,
            (s.number >> 32) as u32,
            s.start_us as u32,
            (s.start_us >> 32) as u32,
            s.max_late_us,
            s.missed,
            s.dropped,
        ];
        for (slot, word) in self.0.words.iter().zip(words) {
            slot.store(word, Relaxed);
        }
        // Payload precedes publication. There is no other writer until the reader releases.
        self.0.full.store(true, Release);
        true
    }
}

impl Subscriber<'_> {
    /// Low 32 bits of the last acquisition count, including rejected publications.
    pub fn progress(&self) -> u32 {
        self.0.progress.load(Relaxed)
    }

    /// ```compile_fail
    /// let mut bus = slos_ipc::Channel::default();
    /// let (_, mut rx) = bus.split();
    /// fn write(rx: &mut slos_ipc::Subscriber<'_>, s: slos_ipc::Sample) {
    ///     rx.try_publish(s);
    /// }
    /// ```
    pub fn try_take(&mut self) -> Option<Sample> {
        if !self.0.full.load(Acquire) {
            return None;
        }
        let w = self.0.words.each_ref().map(|v| v.load(Relaxed));
        // Complete every read before permitting a new writer.
        self.0.full.store(false, Release);
        let wide = |lo: u32, hi: u32| u64::from(lo) | (u64::from(hi) << 32);
        Some(Sample {
            core: (w[0] >> 16) as u8,
            adc: w[0] as u16,
            number: wide(w[1], w[2]),
            start_us: wide(w[3], w[4]),
            max_late_us: w[5],
            missed: w[6],
            dropped: w[7],
        })
    }
}
