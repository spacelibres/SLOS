//! Opt-in wired replay on the audit task. No radio access or tuning commands.
//! One fixed frame may be outstanding. A broken session needs a fresh RAM boot.
use crate::now;
use core::fmt::Write;
use esp_sync::NonReentrantMutex;
use slos_ipc::iq::{Format, MAX_FRAME};
use slos_rt::iq::{Receiver, Stats};
pub const FORMAT: Format = Format {
    bits: 8,
    decimation: 64,
    shift: 7,
};
const TIMEOUT: u64 = 500_000;
type Bytes = [u8; MAX_FRAME];
static INPUT: NonReentrantMutex<Option<Bytes>> = NonReentrantMutex::new(None);
static OUTPUT: NonReentrantMutex<Option<Option<(Stats, u32)>>> = NonReentrantMutex::new(None);

/// CPU 1. Release the cross-core lock before any decoding.
pub fn step(rx: &mut Receiver) {
    if let Some(bytes) = INPUT.with(|slot| slot.take()) {
        let t = now();
        let result = rx
            .push(&bytes)
            .ok()
            .and_then(|_| rx.stats().ok())
            .filter(Stats::contiguous)
            .map(|s| (s, (now() - t) as u32));
        OUTPUT.with(|slot| *slot = Some(result))
    }
}
enum State {
    Ready,
    Reading(usize),
    Pending,
    Failed,
}
pub struct Upload {
    buf: Bytes,
    state: State,
    started: u64,
}
impl Upload {
    pub fn new() -> Self {
        Self {
            buf: [0; MAX_FRAME],
            state: State::Ready,
            started: 0,
        }
    }
    pub fn start(&mut self, out: &mut impl Write) -> core::fmt::Result {
        if !matches!(self.state, State::Ready) {
            return writeln!(out, "ERR SESSION");
        }
        self.state = State::Reading(0);
        self.started = now();
        writeln!(out, "READY {MAX_FRAME}")
    }
    pub fn poll(&mut self, out: &mut impl Write, live: bool) {
        if !matches!(self.state, State::Reading(_) | State::Pending) {
            return;
        }
        if !live || now() - self.started > TIMEOUT {
            self.state = State::Failed;
            self.buf.fill(0);
            let _ = writeln!(out, "ERR SESSION");
        } else if matches!(self.state, State::Pending) {
            match OUTPUT.with(|slot| slot.take()) {
                None => (),
                Some(None) => {
                    self.state = State::Failed;
                    let _ = writeln!(out, "ERR IQ");
                }
                Some(Some((s, cost))) => {
                    self.state = State::Ready;
                    let _ = writeln!(
                        out,
                        "REPLAY {} {} {} {} {} {cost}",
                        s.frames, s.pairs, s.peaks[0], s.peaks[1], s.rail_components
                    );
                }
            }
        }
    }
    pub fn consume(&mut self, b: u8) -> bool {
        match &mut self.state {
            State::Reading(n) => {
                self.buf[*n] = b;
                *n += 1;
                if *n == MAX_FRAME {
                    INPUT.with(|slot| *slot = Some(self.buf));
                    self.buf.fill(0);
                    self.state = State::Pending;
                }
                true
            }
            State::Pending => true,
            State::Ready | State::Failed => false,
        }
    }
}
