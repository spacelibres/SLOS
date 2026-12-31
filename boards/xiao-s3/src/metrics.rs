//! One writer per counter on CPU 1. USB reads are independent.
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

static SWITCHES: AtomicU32 = AtomicU32::new(0);
static SWITCH_PEAK: AtomicU32 = AtomicU32::new(0);
static SAMPLES: AtomicU32 = AtomicU32::new(0);
static AGE: AtomicU32 = AtomicU32::new(0);
static OVER: AtomicU32 = AtomicU32::new(0);
fn add(c: &AtomicU32) {
    c.store(c.load(Relaxed).wrapping_add(1), Relaxed)
}
fn peak(c: &AtomicU32, n: u32) {
    c.store(c.load(Relaxed).max(n), Relaxed)
}
pub fn switched(start: u64) {
    peak(
        &SWITCH_PEAK,
        crate::now().saturating_sub(start).min(u32::MAX as u64) as u32,
    );
    add(&SWITCHES)
}
pub fn packed(start: u64) {
    let elapsed = crate::now()
        .checked_sub(start)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(u32::MAX);
    peak(&AGE, elapsed);
    if elapsed >= crate::PERIOD.get() {
        add(&OVER)
    }
    add(&SAMPLES)
}
pub fn stats() -> [u32; 5] {
    [&SWITCHES, &SWITCH_PEAK, &SAMPLES, &AGE, &OVER].map(|c| c.load(Relaxed))
}
