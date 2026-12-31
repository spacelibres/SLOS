//! SYSTIMER alarm 1 releases the self-test between acquisition ticks.
use crate::{now, port::context, stop};
use core::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};
use esp_hal::{Blocking, handler, interrupt::Priority, time::Duration, timer::OneShotTimer};
use esp_sync::NonReentrantMutex;
use slos_rt::{
    protection::Fatal,
    timer::{Timers, Token},
};

struct Service {
    hw: OneShotTimer<'static, Blocking>,
    timers: Timers<2>,
    once: Token,
}
static SERVICE: NonReentrantMutex<Option<Service>> = NonReentrantMutex::new(None);
static PENDING: AtomicBool = AtomicBool::new(false);
static REQUEST: AtomicBool = AtomicBool::new(false);
static DUE: AtomicU32 = AtomicU32::new(0);
static ONCE: AtomicU32 = AtomicU32::new(0);
static REPEATS: AtomicU32 = AtomicU32::new(0);
static WAKES: AtomicU32 = AtomicU32::new(0);
static PEAK: AtomicU32 = AtomicU32::new(0);

pub fn install(mut hw: OneShotTimer<'static, Blocking>) {
    hw.set_interrupt_handler(alarm);
    let mut timers = Timers::new(0);
    let once = timers.arm(0, None).unwrap();
    SERVICE.with(|s| *s = Some(Service { hw, timers, once }));
}
fn reload(s: &mut Service) {
    let delay = s.timers.next_due().unwrap().saturating_sub(now()).max(2);
    s.hw.schedule(Duration::from_micros(delay)).unwrap();
}
pub fn start() {
    SERVICE.with(|s| {
        let s = s.as_mut().unwrap();
        let t = now();
        s.timers = Timers::new(t);
        s.once = s.timers.arm(t + 2500, None).unwrap();
        s.timers
            .arm(t + 4500, core::num::NonZeroU64::new(8000))
            .unwrap();
        reload(s);
        s.hw.listen()
    })
}
#[handler(priority=Priority::Priority2)]
fn alarm() {
    SERVICE.with(|s| {
        let s = s.as_mut().unwrap();
        s.hw.clear_interrupt();
        for fire in s.timers.poll(now()).unwrap().into_iter().flatten() {
            if fire.skipped != 0 || PENDING.load(Acquire) {
                stop(Fatal::Schedule)
            }
            let counter = if fire.token == s.once {
                &ONCE
            } else {
                &REPEATS
            };
            counter.store(counter.load(Relaxed).wrapping_add(1), Relaxed);
            DUE.store(fire.scheduled as u32, Relaxed);
            PENDING.store(true, Release);
            REQUEST.store(true, Release);
            context::request_wake();
        }
        reload(s)
    })
}
pub fn wake() -> Option<usize> {
    REQUEST.swap(false, Acquire).then_some(1)
}
pub fn entered() {
    if PENDING.swap(false, Acquire) {
        let latency = (now() as u32).wrapping_sub(DUE.load(Relaxed));
        PEAK.store(PEAK.load(Relaxed).max(latency), Relaxed);
        WAKES.store(WAKES.load(Relaxed).wrapping_add(1), Relaxed)
    }
}
pub fn stats() -> [u32; 4] {
    [&ONCE, &REPEATS, &WAKES, &PEAK].map(|n| n.load(Relaxed))
}
