//! Keep a previously exercised RX-only pair selected until MAC stop.
//! Never issue index, gain-table, TX or calibration commands.
use super::super::{RX_CTL, read as mac};
use super::{AUTO, CLOCK, GAIN, SELECT, change, delay, pair, power, read, sample};

const INHIBIT: u32 = 1 << 29;
const AUTONOMOUS: u32 = 1 << 27;
const RX_CLOCKS: u32 = 0xc000;
#[cfg(feature = "rfsel6-lab")]
static ERROR: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub(in crate::port::wifi) struct HeldRx(Option<[u32; 4]>, #[cfg(feature = "rfsel6-lab")] bool);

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
                false,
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
        if profile == 24 {
            let mut attempted = false;
            if let Err(code) = rf::edge(slos_rt::c6_pbus::RfEdge::Enter, &mut attempted) {
                ERROR.store(code, core::sync::atomic::Ordering::Relaxed);
                // Never clear a pre-existing 0.1 value if entry was refused.
                return Self(Some(saved), attempted);
            }
        }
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
            (profile == 24),
        );
        if manual
            && (sample() != (0xf1 | (selected[0] << 18) | (selected[1] << 9)) || mac(RX_CTL) != 0)
        {
            held.release();
            panic!("RX selector readback");
        }
        held
    }

    pub(in crate::port::wifi) fn release(self) {
        let Some([gain, auto, sel, clk]) = self.0 else {
            return;
        };
        assert_eq!(mac(RX_CTL), 0);
        change(CLOCK, RX_CLOCKS, RX_CLOCKS);
        pair([0, 0]);
        #[cfg(feature = "rfsel6-lab")]
        if self.1 {
            let mut attempted = false;
            if let Err(code) = rf::edge(slos_rt::c6_pbus::RfEdge::Leave, &mut attempted) {
                ERROR.fetch_add(100 * code, core::sync::atomic::Ordering::Relaxed);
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
    use slos_rt::c6_pbus::{RfEdge, Selectors};
    fn observe() -> Selectors {
        let [rf, bb, aux] = pbus::selectors();
        Selectors { rf, bb, aux }
    }
    pub(super) fn edge(edge: RfEdge, attempted: &mut bool) -> Result<(), u32> {
        // MAC stopped, TX control supply off, receiver side powered, AGC
        // inhibited and only manual selection active, both BB fields zero.
        if mac(RX_CTL) != 0 || power().rf_pwc().read().bits() >> 28 != 14 {
            return Err(1);
        }
        if sample() & 511 != 0xfd {
            return Err(2);
        }
        let start = crate::now();
        while read(CLOCK) >> 31 != 0 {
            if crate::now() - start >= 50 {
                return Err(3);
            }
        }
        let before = observe();
        if observe() != before {
            return Err(4);
        }
        if before.aux != 0 {
            return Err(5);
        }
        if before.bb != 0 {
            return Err(6);
        }
        if edge == RfEdge::Leave && before.rf == 0 {
            return Err(7);
        }
        let cmd = edge.images(read(SELECT), before).ok_or(8u32)?;
        change(SELECT, u32::MAX, cmd[0]);
        *attempted = true;
        change(SELECT, u32::MAX, cmd[1]);
        delay(2);
        change(SELECT, u32::MAX, cmd[2]);
        delay(5);
        let start = crate::now();
        while read(CLOCK) >> 31 != 0 {
            if crate::now() - start >= 50 {
                return Err(3);
            }
        }
        if read(SELECT) != cmd[2] {
            return Err(9);
        }
        for _ in 0..2 {
            let seen = observe();
            if seen.rf != edge.expected().rf {
                return Err(10);
            }
            if seen.bb != 0 {
                return Err(11);
            }
            if seen.aux != 0 {
                return Err(12);
            }
        }
        Ok(())
    }
}
