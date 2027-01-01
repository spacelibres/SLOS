//! Exclusive XIAO C6 startup. Fixed controls only, no TX, tuning or calibration.
use super::{Sys, delay};
use crate::port::rx_bus::pair;
use core::sync::atomic::{Ordering::SeqCst, fence};

#[cfg(feature = "edge6-lab")]
pub(super) mod edge;
#[cfg(feature = "gain-lab")]
pub(super) mod gain;
#[cfg(feature = "index6-lab")]
pub(super) mod index;

#[cfg(feature = "meter6-lab")]
pub(super) mod meter;
#[cfg(feature = "noise6-lab")]
pub(super) mod noise;
#[cfg(feature = "cold6-lab")]
pub(super) mod path;
#[cfg(feature = "split6-lab")]
pub(super) mod split;

#[cfg(any(feature = "hold6-lab", feature = "gaincode6-lab"))]
mod held;
#[cfg(any(feature = "hold6-lab", feature = "gaincode6-lab"))]
pub(super) use held::HeldRx;
const SELECT: usize = 0x600a_0904;
const AUTO: usize = 0x600a_090c;
const CLOCK: usize = 0x600a_0910;
const FIELDS: usize = 0x600a_0914;
const LATCH: usize = 0x600a_702c;
const GAIN: usize = 0x600a_7030;
const WIFI: usize = 0x600a_981c;
pub(super) fn read(addr: usize) -> u32 {
    // SAFETY: private fixed aligned modem offsets with digital clocks running.
    unsafe { core::ptr::without_provenance::<u32>(addr).read_volatile() }
}
fn change(addr: usize, mask: u32, bits: u32) {
    let value = read(addr) & !mask | bits & mask;
    // SAFETY: HP is the only modem user. No values come from USB.
    unsafe { core::ptr::without_provenance_mut::<u32>(addr).write_volatile(value) }
    fence(SeqCst);
}
fn power() -> &'static esp32c6::pmu::RegisterBlock {
    // SAFETY: exclusive PMU access during HP startup.
    unsafe { &*esp32c6::PMU::ptr() }
}
// PMU RX/TX, RX clocks, manual selector, automatic path inhibited,
// AGC inhibit, Wi-Fi gate, gain latch and the two FE selector readbacks.
pub(super) fn sample() -> u32 {
    (power().rf_pwc().read().bits() >> 29 & 1)
        | ((power().rf_pwc().read().bits() >> 28 & 1) << 1)
        | ((read(CLOCK) >> 14 & 3) << 2)
        | ((read(SELECT) & 1) << 4)
        | ((!read(AUTO) >> 27 & 1) << 5)
        | ((read(GAIN) >> 29 & 1) << 6)
        | ((read(WIFI) >> 1 & 1) << 7)
        | ((read(LATCH) >> 23 & 1) << 8)
        | ((read(FIELDS) & 0x3ffff) << 9)
}
pub(super) struct Front {
    #[cfg(feature = "direct6-lab")]
    pub(super) setup: [u32; 3],
    #[cfg(feature = "auto6-lab")]
    pub(super) gates: [u32; 3],
    initial: [u32; 6],
    active: bool,
}
impl Front {
    pub(super) fn start(sys: &Sys, active: bool, pulse: bool) -> Self {
        let rf = power().rf_pwc();
        assert_eq!(rf.read().bits() & 0x3000_0000, 0);
        let rst = sys.modem_rst_conf();
        assert_eq!(rst.read().bits(), 0);
        rst.modify(|_, w| w.rst_fe().set_bit());
        assert!(rst.read().rst_fe().bit());
        delay(3);
        rst.modify(|_, w| w.rst_fe().clear_bit());
        delay(20);
        assert_eq!(rst.read().bits(), 0);
        let initial = [SELECT, AUTO, CLOCK, LATCH, GAIN, WIFI].map(read);
        assert_eq!(initial[0] & 3, 0);
        assert_eq!(initial[1] >> 27 & 1, 1);
        assert_eq!(initial[2] & 0x8000_c000, 0);
        assert_eq!(initial[3] & (1 << 23), 0);
        assert_eq!(read(FIELDS) & 0x3ffff, 0);
        #[cfg(feature = "direct6-lab")]
        let mut setup = [0; 3];
        #[cfg(feature = "auto6-lab")]
        let mut gates = [sample() & 0x1ff, 0, 0];
        if active {
            rf.modify(|_, w| w.xpd_rfrx_pbus().set_bit());
            delay(50);
            #[cfg(feature = "auto6-lab")]
            {
                // The first active window uses bank 1. Never issue a selector pair.
                let manual =
                    !cfg!(feature = "beacon6-lab") && (pulse ^ cfg!(feature = "swap6-lab"));
                assert_eq!(gates[0], 0);
                gates[1] = sample() & 0x1ff;
                setup[0] = u32::from(manual);
                setup[1] = read(FIELDS) & 0x3ffff;
                if manual {
                    change(GAIN, 1 << 29, 1 << 29);
                }
                change(CLOCK, 0xc000, 0xc000);
                if manual {
                    change(AUTO, 1 << 27, 0);
                    change(SELECT, 1, 1);
                }
                delay(64);
                gates[2] = sample() & 0x1ff;
                setup[2] = read(FIELDS) & 0x3ffff;
                if manual {
                    change(GAIN, 1 << 29, 0);
                }
            }
            #[cfg(not(feature = "auto6-lab"))]
            {
                change(GAIN, 1 << 29, 1 << 29);
                assert_ne!(read(GAIN) & (1 << 29), 0);
                change(CLOCK, 0xc000, 0xc000);
                change(AUTO, 1 << 27, 0);
                change(SELECT, 1, 1);
                #[cfg(feature = "direct6-lab")]
                {
                    // bank 1 is the first active window. Only this write differs.
                    let preset = pulse ^ cfg!(feature = "preset6-lab");
                    setup[0] = u32::from(preset);
                    setup[1] = read(FIELDS) & 0x3ffff;
                    if preset {
                        pair([0x189, 0x100]);
                    } else {
                        delay(14);
                    }
                    delay(50);
                    setup[2] = read(FIELDS) & 0x3ffff;
                }
                #[cfg(not(feature = "direct6-lab"))]
                {
                    pair([0x189, 0x100]);
                    delay(50);
                }
                change(GAIN, 1 << 29, 0);
                if !cfg!(feature = "direct6-lab") && (!cfg!(feature = "quiet6-lab") || pulse) {
                    change(LATCH, 1 << 23, 1 << 23);
                    assert_ne!(read(LATCH) & (1 << 23), 0);
                    change(LATCH, 1 << 23, 0);
                }
            }
            change(WIFI, 2, 2);
            delay(100);
        }
        Self {
            initial,
            active,
            #[cfg(feature = "direct6-lab")]
            setup,
            #[cfg(feature = "auto6-lab")]
            gates,
        }
    }
    pub(super) fn stop(self) -> bool {
        let [sel, auto, clk, latch, gain, wifi] = self.initial;
        if self.active {
            change(WIFI, 2, wifi);
            // The automatic path can leave a nonzero selection. Only after
            // RX stops, clear it with the existing shutdown protocol.
            change(GAIN, 1 << 29, gain);
            pair([0, 0]);
            change(SELECT, u32::MAX, sel);
            change(AUTO, 1 << 27, auto);
            change(CLOCK, 0xc000, clk);
            power()
                .rf_pwc()
                .modify(|_, w| w.xpd_rfrx_pbus().clear_bit());
            delay(50);
        }
        read(SELECT) == sel
            && read(AUTO) == auto
            && read(CLOCK) == clk
            && read(LATCH) == latch
            && read(GAIN) == gain
            && read(WIFI) == wifi
            && read(FIELDS) & 0x3ffff == 0
            && power().rf_pwc().read().bits() & 0x3000_0000 == 0
    }
}

/// Repeat just three fixed selector points from the previous experiment.
/// No staging or table command. Release back to zero before the RX window.
#[cfg(all(feature = "ref6-lab", not(feature = "direct6-lab")))]
pub(super) fn reference(out: &mut [u32]) {
    let saved = read(LATCH);
    let gain = read(GAIN);
    assert_eq!(saved & (1 << 23), 0);
    assert_eq!(gain & (1 << 29), 0);
    change(GAIN, 1 << 29, 1 << 29);
    change(SELECT, 1, 0);
    change(AUTO, 1 << 27, 1 << 27);
    delay(50);
    for (v, i) in out.iter_mut().zip([0u32, 50, 78, 0]) {
        change(LATCH, 0xff80_0000, i << 24);
        delay(4);
        change(LATCH, 1 << 23, 1 << 23);
        delay(36);
        *v = read(FIELDS) & 0x3ffff;
    }
    change(LATCH, 1 << 23, 0);
    delay(4);
    change(LATCH, 0xff00_0000, saved);
    change(GAIN, 1 << 29, gain);
    delay(50);
    assert_eq!(read(LATCH), saved);
    assert_eq!(read(GAIN), gain);
}
#[cfg(feature = "ref6-lab")]
pub(super) fn end_reference() {
    change(AUTO, 1 << 27, 0);
    change(SELECT, 1, 1);
    delay(5);
    if !cfg!(feature = "direct6-lab") {
        pair([0x189, 0x100]);
        delay(20);
        assert_eq!(sample(), slos_rt::c6_wifi::RX_ACTIVE);
    }
}

/// Switch the existing RX controls to automatic without selecting an index.
/// On this image the full diagnostic sweep is deferred until RX has stopped.
#[cfg(feature = "quiet6-lab")]
pub(super) fn automatic(r: &mut [u32], pulse: bool, untouched: bool) {
    let gain = read(GAIN);
    let latch = read(LATCH);
    assert_eq!(latch & (1 << 23) | gain & (1 << 29), 0);
    r[0] = u32::from(pulse);
    r[1] = read(FIELDS) & 0x3ffff;
    if !untouched {
        change(GAIN, 1 << 29, 1 << 29);
        change(SELECT, 1, 0);
        change(AUTO, 1 << 27, 1 << 27);
    }
    delay(50);
    r[2] = read(FIELDS) & 0x3ffff;
    #[cfg(feature = "auto6-lab")]
    {
        r[3] = sample() & 0x1ff;
    }
    if !untouched {
        change(GAIN, 1 << 29, gain);
    }
    delay(50);
    r[5] = read(FIELDS) & 0x3ffff;
    assert_eq!(read(LATCH), latch);
    r[6] = sample() & 0x1ff;
    r[7] = u32::from(read(GAIN) == gain);
}
