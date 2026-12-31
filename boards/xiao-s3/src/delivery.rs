//! Opt-in, one-shot USB subscription. The sampling loop never waits for credits.
use crate::{UsbSerialJtag, now, port::Progress};
use core::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};
use esp_hal::Blocking;
use slos_ipc::delivery::{CAPACITY, Fifo, Frame, PAIRS, Packet, candidate, endpoint, ready};

const RATE: bool = cfg!(feature = "rate-lab");
#[cfg(feature = "rate-lab")]
#[derive(Default)]
pub(crate) struct Stream {
    filter: slos_rt::decimate::Filter,
    frame: [u32; PAIRS],
}
#[cfg(feature = "rate-lab")]
impl Stream {
    pub(crate) fn consume(
        &mut self,
        n: usize,
        layout: slos_rt::decimate::Layout,
        parts: [[&mut [u32]; 2]; 3],
        fetch: impl FnOnce() -> Option<slos_rt::decimate::PartialSums>,
        mark: u32,
    ) -> Option<u32> {
        use slos_ipc::delivery::{START, STRIDE};
        self.filter.join(layout, parts, mark, fetch, |at, pair| {
            if at >= START && OPEN.load(Acquire) {
                let pos = ((at - START) / STRIDE) as usize % PAIRS;
                self.frame[pos] = pair;
                if pos == PAIRS - 1 {
                    for (slot, v) in TAP[n].iter().zip(self.frame) {
                        slot.store(v, Relaxed);
                    }
                    self.frame = [0; PAIRS];
                }
            }
        })
    }
}

type Usb<'a> = UsbSerialJtag<'a, Blocking>;
static OPEN: AtomicBool = AtomicBool::new(false);
static TAP: [[AtomicU32; PAIRS]; 2] = [const { [const { AtomicU32::new(0) }; PAIRS] }; 2];

/// CPU1 only, protected by the existing READY / DONE_CPU bank handshake.
#[cfg(not(feature = "rate-lab"))]
pub(crate) fn select(n: usize, id: u32, words: &[u32], first: usize) {
    if OPEN.load(Acquire) && id >= 1001 && candidate(id - 1000).is_some() {
        for (i, slot) in TAP[n].iter().enumerate() {
            slot.store(words[(first + i) % words.len()] & 0xfffff, Relaxed);
        }
    }
}
fn take(n: usize) -> [u32; PAIRS] {
    TAP[n].each_ref().map(|w| w.swap(0, Relaxed))
}

#[derive(Default)]
pub(crate) struct Session {
    buf: [u8; 16],
    len: usize,
    first_byte: u32,
    greeted: bool,
    enabled: bool,
    failed: bool,
    credit: u32,
    sent: u32,
    blocked: u32,
    queue: Fifo<RATE>,
}

impl Session {
    fn read(&mut self, usb: &mut Usb<'_>, segment: u32) {
        let mut input = [0; 32];
        let count = usb.read_buffered(&mut input).unwrap_or(0);
        // Discard the entire subscription on an expired fragment. Never
        // splice a stale prefix to a command in a subsequent window.
        if self.len != 0 && segment.saturating_sub(self.first_byte) >= 64 {
            self.failed = true;
            return;
        }
        for &byte in &input[..count] {
            if byte != b'\n' {
                if !byte.is_ascii_uppercase() || self.len >= self.buf.len() {
                    self.failed = true;
                    return;
                }
                if self.len == 0 {
                    self.first_byte = segment;
                }
                self.buf[self.len] = byte;
                self.len += 1;
                continue;
            }
            let key = &self.buf[..self.len];
            self.len = 0;
            match key {
                b"HELLO" if !self.greeted && segment < 1024 => {
                    let id = if RATE {
                        concat!(
                            "SLOS 2 ",
                            env!("CARGO_PKG_VERSION"),
                            " gp=0 period=1000 rf=0 mode=rate\n"
                        )
                    } else {
                        concat!(
                            "SLOS 2 ",
                            env!("CARGO_PKG_VERSION"),
                            " gp=0 period=1000 rf=0 mode=delivery\n"
                        )
                    }
                    .as_bytes();
                    if !usb.write_ready() || usb.write(id) != Ok(id.len()) {
                        self.failed = true;
                        return;
                    }
                    usb.try_flush();
                    self.greeted = true;
                }
                b"IQOPEN" if self.greeted && !self.enabled && segment < 1024 => {
                    self.enabled = true;
                    self.credit = 32;
                    OPEN.store(true, Release);
                }
                b"IQMORE" if self.enabled && self.credit <= 16 => self.credit += 16,
                _ => {
                    self.failed = true;
                    return;
                }
            }
        }
    }
    fn send(&mut self, usb: &mut Usb<'_>) {
        if self.failed || self.credit == 0 || !usb.try_flush() {
            return;
        }
        if let Some(f) = self.queue.pop() {
            let bytes = Packet::Data(f).encode_mode(RATE);
            if usb.write(&bytes) != Ok(bytes.len()) {
                self.failed = true;
                return;
            }
            usb.try_flush();
            self.sent += 1;
            self.credit -= 1;
        }
    }
    pub(crate) fn event(&mut self, usb: &mut Usb<'_>, event: Progress) {
        match event {
            Progress::Feed => unreachable!(),
            Progress::Segment {
                seq,
                total,
                count,
                cut,
            } => {
                if self.failed {
                    // Drain at most one packet per segment. A delayed suffix
                    // must not become a GP command after the experiment.
                    OPEN.store(false, Release);
                    let _ = usb.read_buffered(&mut [0; 32]);
                    return;
                }
                self.read(usb, seq);
                if self.failed {
                    OPEN.store(false, Release);
                }
                if !self.enabled || self.failed {
                    return;
                }
                if let Some(sequence) = if RATE {
                    ready(total, count)
                } else {
                    candidate(seq)
                } {
                    let f = Frame {
                        sequence,
                        segment: seq,
                        first: if RATE {
                            endpoint(sequence).unwrap()
                        } else {
                            total - count + 1
                        },
                        cut_us: cut,
                        dropped: 0,
                        words: take(((seq - 1) % 2) as usize),
                    };
                    if self.queue.offer(f).is_none() {
                        self.failed = true;
                        return;
                    }
                }
                if self.credit == 0 && self.queue.counters()[2] > 0 {
                    self.blocked += 1
                }
                self.send(usb);
            }
            Progress::End {
                total,
                elapsed,
                valid,
            } => {
                OPEN.store(false, Release);
                for n in 0..2 {
                    take(n);
                }
                if self.enabled && !self.failed && valid {
                    // Bounded tail drain after hardware has been stopped and scrubbed.
                    let start = now();
                    while self.queue.counters()[2] > 0 && !self.failed && now() - start < 40_000 {
                        self.read(usb, u32::MAX);
                        self.send(usb);
                    }
                    let [selected, dropped, left, high, first, last, recovery] =
                        self.queue.counters();
                    let end = Packet::End([
                        total,
                        elapsed,
                        selected,
                        dropped,
                        left,
                        high,
                        first,
                        last,
                        recovery,
                        self.sent,
                        self.blocked,
                        CAPACITY as u32,
                        PAIRS as u32,
                    ])
                    .encode_mode(RATE);
                    // One deadline for queued traffic and the final short USB packet.
                    while !self.failed && now() - start < 40_000 {
                        if usb.try_flush() {
                            if usb.write(&end) == Ok(end.len()) {
                                while !usb.try_flush() && now() - start < 40_000 {}
                            }
                            break;
                        }
                    }
                }
                self.queue = Fifo::default();
                core::hint::black_box(&self.queue);
                self.enabled = false;
            }
        }
    }
}
