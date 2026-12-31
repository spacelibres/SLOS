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
// Service-time estimates, not electrical idle or CPU clock gating.
static IRQ_US: AtomicU32 = AtomicU32::new(0);
static RUNTIME: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static DEPTH: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static BUSY: AtomicU32 = AtomicU32::new(0);
static RELEASE: AtomicU32 = AtomicU32::new(0);
static LATENCY: AtomicU32 = AtomicU32::new(0);

pub fn sampled(start: u64, cost: u64) {
    IRQ_US.store(IRQ_US.load(Relaxed).wrapping_add(cost as u32), Relaxed);
    RELEASE.store(start as u32, Relaxed);
}
pub fn dispatched() {
    peak(
        &LATENCY,
        (crate::now() as u32).wrapping_sub(RELEASE.load(Relaxed)),
    )
}
pub struct Load {
    last: u64,
    busy: u64,
    elapsed: u64,
    pub permille: u32,
}
impl Load {
    pub fn new() -> Self {
        Self {
            last: crate::now(),
            busy: 0,
            elapsed: 0,
            permille: 0,
        }
    }
    pub fn record(&mut self, t: u64, idle: u64) {
        let elapsed = t - self.last;
        self.busy += elapsed.saturating_sub(idle);
        self.elapsed += elapsed;
        self.last = t;
        if self.elapsed >= 100_000 {
            self.permille = (self.busy * 1000 / self.elapsed) as u32;
            self.elapsed = 0;
            self.busy = 0;
        }
    }
    pub fn charge(&mut self, old: usize, start: u64, depth: usize) {
        peak(&DEPTH[old], depth as u32);
        let cost = IRQ_US.swap(0, Relaxed) as u64;
        let run = (start - self.last).saturating_sub(cost);
        if old < 2 {
            RUNTIME[old].store(RUNTIME[old].load(Relaxed).wrapping_add(run as u32), Relaxed)
        }
        self.record(crate::now(), if old == 2 { run } else { 0 });
        BUSY.store(self.permille, Relaxed)
    }
}
pub fn profile() -> [u32; 7] {
    [
        &BUSY,
        &RUNTIME[0],
        &RUNTIME[1],
        &DEPTH[0],
        &DEPTH[1],
        &DEPTH[2],
        &LATENCY,
    ]
    .map(|c| c.load(Relaxed))
}
