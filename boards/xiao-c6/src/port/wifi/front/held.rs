//! Keep a previously exercised RX-only pair selected until MAC stop.
//! Never issue index, gain-table, TX or calibration commands.
use super::super::{RX_CTL, read as mac};
use super::{AUTO, CLOCK, GAIN, SELECT, change, delay, pair, power, read, sample};

const INHIBIT: u32 = 1 << 29;
const AUTONOMOUS: u32 = 1 << 27;
const RX_CLOCKS: u32 = 0xc000;
#[cfg(feature = "rfsel6-lab")]
static ERROR: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub(in crate::port::wifi) struct HeldRx(
    Option<[u32; 4]>,
    #[cfg(feature = "rfsel6-lab")] Option<slos_rt::c6_rx_switch::Lease>,
);

impl HeldRx {
    #[cfg(feature = "rfsel6-lab")]
    pub(in crate::port::wifi) fn fault() -> u32 {
        ERROR.load(core::sync::atomic::Ordering::Relaxed)
    }
    pub(in crate::port::wifi) fn begin(profile: u32) -> Self {
        let manual = cfg!(feature = "gaincode6-lab");
        if profile != 24 && !(manual && profile == 23) {
            delay(64);
            return Self(
                None,
                #[cfg(feature = "rfsel6-lab")]
                None,
            );
        }
        assert_eq!(mac(RX_CTL), 0);
        assert_eq!(power().rf_pwc().read().bits() >> 28, 14);
        assert_eq!(sample() & 0x1ff, 0x81);
        let saved = [GAIN, AUTO, SELECT, CLOCK].map(read);
        assert_eq!(saved[2] & 3, 0);
        change(GAIN, INHIBIT, INHIBIT);
        change(CLOCK, RX_CLOCKS, RX_CLOCKS);
        change(AUTO, AUTONOMOUS, 0);
        change(SELECT, 1, 1);
        // Switching to manual selection can expose a nonzero PBUS 1 pair
        // even after FE reset. Deselect it in BOTH stopped windows first.
        #[cfg(feature = "rfsel6-lab")]
        {
            pair([0, 0]);
            delay(50);
        }

        #[cfg(feature = "rfsel6-lab")]
        let lease = if let Some(plan) =
            slos_rt::c6_rx_switch::Profile::from_window(crate::MODE, (profile - 22) as usize)
        {
            match slos_rt::c6_rx_switch::Lease::enter(&mut rf::Stopped, plan) {
                Ok(owned) => Some(owned),
                Err(failure) => {
                    ERROR.store(rf::code(failure), core::sync::atomic::Ordering::Relaxed);
                    return Self(Some(saved), None);
                }
            }
        } else {
            None
        };
        let selected = if cfg!(feature = "rfsel6-lab") {
            slos_rt::c6_gain_plan::trial(1).expect("matched BB")
        } else if manual {
            slos_rt::c6_gain_plan::trial((profile - 22) as usize).expect("fixed RX code")
        } else {
            [0x189, 0x100]
        };
        pair(selected);
        delay(50);
        change(CLOCK, RX_CLOCKS, saved[3]);
        let held = Self(
            Some(saved),
            #[cfg(feature = "rfsel6-lab")]
            lease,
        );
        if manual
            && (sample() != (0xf1 | (selected[0] << 18) | (selected[1] << 9)) || mac(RX_CTL) != 0)
        {
            held.release();
            panic!("RX selector readback");
        }
        #[cfg(feature = "track6-lab")]
        if slos_rt::c6_agc_watch::release(crate::MODE, profile) {
            // Match only the inhibit field. Keep PBUS under manual ownership.
            let stopped = || {
                mac(RX_CTL) == 0
                    && power().rf_pwc().read().bits() >> 28 == 14
                    && read(super::LATCH) & (1 << 23) == 0
            };
            if stopped() && held.1.is_some() {
                change(GAIN, INHIBIT, 0);
                delay(5);
            }
            if !stopped()
                || held.1.is_none()
                || sample()
                    != (slos_rt::c6_agc_watch::gate(true)
                        | (selected[0] << 18)
                        | (selected[1] << 9))
            {
                change(GAIN, INHIBIT, INHIBIT);
                ERROR.store(24, core::sync::atomic::Ordering::Relaxed);
            }
        }
        held
    }

    pub(in crate::port::wifi) fn release(self) {
        let Some([gain, auto, sel, clk]) = self.0 else {
            return;
        };
        assert_eq!(mac(RX_CTL), 0);
        #[cfg(feature = "track6-lab")]
        {
            change(GAIN, INHIBIT, INHIBIT);
            delay(5);
            assert_ne!(read(GAIN) & INHIBIT, 0);
        }
        change(CLOCK, RX_CLOCKS, RX_CLOCKS);
        pair([0, 0]);
        #[cfg(feature = "rfsel6-lab")]
        if let Some(lease) = self.1 {
            if let Err(e) = lease.release(&mut rf::Stopped) {
                ERROR.store(100 * rf::code(e), core::sync::atomic::Ordering::Relaxed);
            }
        }
        change(SELECT, u32::MAX, sel);
        change(AUTO, AUTONOMOUS, auto);
        change(CLOCK, RX_CLOCKS, clk);
        change(GAIN, INHIBIT, gain);
        assert_eq!(
            [GAIN, AUTO, SELECT, CLOCK].map(read),
            [gain, auto, sel, clk]
        );
    }
}

#[cfg(feature = "rfsel6-lab")]
mod rf {
    use super::*;
    use crate::port::wifi::pbus;
    use slos_rt::{
        c6_pbus::Selectors,
        c6_rx_switch::{Error, Outcome, Port, Step},
    };
    pub(super) fn code(e: Error) -> u32 {
        match e {
            Error::Refused => 21,
            Error::Restored => 22,
            Error::Uncertain => 23,
        }
    }
    pub(super) struct Stopped;
    fn idle() -> bool {
        let start = crate::now();
        while read(CLOCK) >> 31 != 0 {
            if crate::now() - start >= 50 {
                return false;
            }
        }
        true
    }
    fn ready() -> bool {
        mac(RX_CTL) == 0 && power().rf_pwc().read().bits() >> 28 == 14 && sample() == 0xfd && idle()
    }
    impl Port for Stopped {
        fn read(&mut self) -> Option<Selectors> {
            if !ready() {
                return None;
            }
            let [rf, bb, aux] = pbus::selectors();
            Some(Selectors { rf, bb, aux })
        }
        fn pulse(&mut self, step: Step) -> Outcome {
            let (Some(a), Some(b)) = (self.read(), self.read()) else {
                return Outcome::Rejected;
            };
            let Some(cmd) = step.images(read(SELECT), a, b) else {
                return Outcome::Rejected;
            };
            if !ready() {
                return Outcome::Rejected;
            }
            change(SELECT, u32::MAX, cmd[0]);
            if read(SELECT) != cmd[0] || self.read() != Some(a) {
                return Outcome::Rejected;
            }
            change(SELECT, u32::MAX, cmd[1]);
            delay(2);
            change(SELECT, u32::MAX, cmd[2]);
            delay(5);
            if idle() && read(SELECT) == cmd[2] {
                Outcome::Applied
            } else {
                Outcome::Uncertain
            }
        }
    }
}
