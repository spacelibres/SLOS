//! Hardware auto-reload clock measured by a separate microsecond clock.
//! Reject invalid arrivals before acquiring a sample. Keep original timestamps.
use super::{Event, Executive, Fault};

pub struct ExternalTimer<'a> {
    exec: Executive<'a>,
    first: Option<u64>,
}
impl<'a> ExternalTimer<'a> {
    pub fn new(exec: Executive<'a>) -> Self {
        Self { exec, first: None }
    }
    /// The admission bounds are engineering tolerances, not clock calibration.
    /// Require each interval within 5% and the entire span within 100 ppm
    /// plus a single jitter allowance. Never insert samples or change their time.
    pub fn on_interrupt(&mut self, now: u64, acquire: impl FnOnce() -> Option<u16>) -> Event {
        let e = &mut self.exec;
        if let Some(f) = e.fault {
            return Event::Halted(f);
        }
        if let Some(origin) = self.first {
            let p = u64::from(e.period.get());
            let jitter = p / 20;
            let Some(expected) = e.number.checked_mul(p) else {
                return e.halt(Fault::Exhausted);
            };
            if now <= e.last
                || (now - e.last).abs_diff(p) > jitter
                || (now - origin).abs_diff(expected) > jitter + expected / 10_000
            {
                return e.halt(Fault::Clock);
            }
            let Some(due) = e.last.checked_add(p) else {
                return e.halt(Fault::Exhausted);
            };
            e.next = due;
        } else {
            if e.started || e.number != 0 || e.retries != 0 {
                return e.halt(Fault::Clock);
            }
            self.first = Some(now)
        }
        e.on_interrupt(now, acquire)
    }
    pub fn span_us(&self) -> u64 {
        self.first
            .map_or(0, |first| self.exec.last.saturating_sub(first))
    }
}
