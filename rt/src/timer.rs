//! Absolute microsecond deadlines. One bounded scan per expiry batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Full,
    Stale,
    Clock,
    Overflow,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    slot: usize,
    serial: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fire {
    pub token: Token,
    pub scheduled: u64,
    pub skipped: u64,
}
#[derive(Clone, Copy)]
struct Timer {
    token: Token,
    due: u64,
    period: Option<core::num::NonZeroU64>,
}
pub struct Timers<const N: usize> {
    slots: [Option<Timer>; N],
    last: u64,
    serial: u64,
}
impl<const N: usize> Timers<N> {
    pub const fn new(now: u64) -> Self {
        Self {
            slots: [None; N],
            last: now,
            serial: 0,
        }
    }
    pub fn arm(&mut self, due: u64, period: Option<core::num::NonZeroU64>) -> Result<Token, Error> {
        if due < self.last {
            return Err(Error::Invalid);
        }
        let slot = self
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or(Error::Full)?;
        self.serial = self.serial.checked_add(1).ok_or(Error::Overflow)?;
        let token = Token {
            slot,
            serial: self.serial,
        };
        self.slots[slot] = Some(Timer { token, due, period });
        Ok(token)
    }
    pub fn cancel(&mut self, token: Token) -> Result<(), Error> {
        if self
            .slots
            .get(token.slot)
            .copied()
            .flatten()
            .is_none_or(|t| t.token != token)
        {
            return Err(Error::Stale);
        }
        self.slots[token.slot] = None;
        Ok(())
    }
    pub fn next_due(&self) -> Option<u64> {
        self.slots.iter().flatten().map(|t| t.due).min()
    }
    /// No partial update if any new deadline overflows.
    pub fn poll(&mut self, now: u64) -> Result<[Option<Fire>; N], Error> {
        if now < self.last {
            return Err(Error::Clock);
        }
        let mut next = self.slots;
        let mut fired = [None; N];
        for (i, slot) in next.iter_mut().enumerate() {
            let Some(t) = *slot else { continue };
            if t.due > now {
                continue;
            }
            let late = now - t.due;
            let mut skipped = 0;
            *slot = if let Some(p) = t.period {
                skipped = late / p.get();
                Some(Timer {
                    due: now
                        .checked_add(p.get() - late % p.get())
                        .ok_or(Error::Overflow)?,
                    ..t
                })
            } else {
                None
            };
            fired[i] = Some(Fire {
                token: t.token,
                scheduled: t.due,
                skipped,
            });
        }
        self.slots = next;
        self.last = now;
        Ok(fired)
    }
}
