//! Fixed C6 RX correction experiment. No analogue commands or tone source.
use super::{RX_CTL, Row, Sys, delay, digital, read};
use core::sync::atomic::{Ordering::SeqCst, fence};
use slos_rt::c6_iq_trial::{BASE, CONTROL, STEP, Session, Snapshot, Stopped, Trial, WORDS};

const _: () = assert!(BASE + WORDS == super::DETAIL);
struct Port<'a>(&'a Sys);
fn sample() -> Snapshot {
    let row = digital::sample();
    [row[0], row[3], row[6]]
}
impl Port<'_> {
    fn idle(&self) -> bool {
        // SAFETY: HP is the only owner during startup. Read only.
        let pmu = unsafe { &*esp32c6::PMU::ptr() };
        self.0.modem_rst_conf().read().bits() == 0
            && self.0.clk_conf1().read().bits() & 0x1ffff == 0x1e7ff
            && self.0.clk_conf1_force_on().read().bits() & 0x1ffff == 0
            && pmu.rf_pwc().read().bits() >> 28 == 14
            && read(RX_CTL) == 0
    }
}
impl Stopped for Port<'_> {
    fn snapshot(&self) -> Option<Snapshot> {
        if !self.idle() {
            return None;
        }
        let a = sample();
        (a == sample() && self.idle()).then_some(a)
    }
    fn replace(&mut self, expected: Snapshot, next: Snapshot) -> bool {
        let delta = expected[1] ^ next[1];
        if expected[0] != next[0]
            || expected[2] != next[2]
            || self.snapshot() != Some(expected)
            || !matches!((expected[1], next[1]), (0, CONTROL) | (CONTROL, 0))
                && !(cfg!(feature = "iqstep6-lab")
                    && delta == STEP
                    && (expected[1] & !STEP) == CONTROL)
        {
            return false;
        }
        // SAFETY: fixed aligned FE word with clocks enabled, RX stopped, TX
        // unpowered. Only the two RX control bits or the narrow LSB differ.
        unsafe { core::ptr::without_provenance_mut::<u32>(0x600a0450).write_volatile(next[1]) }
        fence(SeqCst);
        true
    }
}

pub(super) struct Receiver(Session);
impl Receiver {
    pub(super) fn enter(sys: &Sys, r: &mut Row) -> Option<Self> {
        if r[20] == 0 {
            return None;
        }
        let trial = Trial::select(cfg!(feature = "iqstep6-lab"), r[88]).expect("RX IQ profile");
        let s = Session::start(&mut Port(sys), trial).expect("RX IQ start");
        r[BASE..BASE + 9].copy_from_slice([s.before, s.controls, s.armed].as_flattened());
        delay(100);
        Some(Self(s))
    }
    pub(super) fn poll(&self, r: &mut Row) -> bool {
        let same = sample() == self.0.armed;
        r[BASE + 18] += u32::from(same);
        same
    }
    pub(super) fn finish(self, sys: &Sys, r: &mut Row) {
        let end = self.0.finish(&mut Port(sys)).expect("RX IQ restoration");
        r[BASE + 9..BASE + 18].copy_from_slice(end.as_flattened());
    }
}
