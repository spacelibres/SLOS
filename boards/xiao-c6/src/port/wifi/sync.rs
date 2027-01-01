//! C6 only. Reset the digital BB in isolation, never a powered RF path.
//! Counter projections are read-only. Never clear or enable statistics here.
use super::{EVENTS, GATES, READY, RX_BASE, RX_CTL, RX_LAST, RX_NEXT, Row, Sys, delay, read};

fn power() -> u32 {
    // SAFETY: the HP owns PMU exclusively during startup.
    unsafe { (&*esp32c6::PMU::ptr()).rf_pwc().read().bits() >> 28 }
}
fn stopped(sys: &Sys) {
    assert_eq!(power(), 0);
    assert_eq!(sys.modem_rst_conf().read().bits(), 0);
    assert_eq!(sys.clk_conf1().read().bits(), GATES);
    assert_eq!(sys.clk_conf1_force_on().read().bits(), GATES);
    assert_eq!(sys.wifi_bb_cfg().read().bits() & 2, 0);
    assert_eq!(
        [
            read(READY),
            read(RX_CTL),
            read(RX_BASE),
            read(RX_NEXT),
            read(RX_LAST),
            read(EVENTS)
        ],
        [0, 0, 0x800000, 0, 0, 0]
    );
}
pub(super) fn prepare(sys: &Sys, r: &mut Row) {
    stopped(sys);
    let rst = sys.modem_rst_conf();
    let pulse = (!cfg!(feature = "ckgen6-lab") && r[88] == 24)
        || (cfg!(feature = "bbseq6-lab") && r[20] == 0 && r[0] == 0);
    r[202] = power();
    if pulse {
        rst.modify(|_, w| w.rst_wifibb().set_bit());
    }
    delay(4);
    r[203] = rst.read().bits();
    if pulse {
        rst.modify(|_, w| w.rst_wifibb().clear_bit());
    }
    delay(20);
    r[204] = power();
    stopped(sys);
    assert_eq!(r[203], u32::from(pulse) << 8);
}

// CKGEN I2C power is on in RX window 2, and also in window 1 for hold6 and live6.
// No transactions to CKGEN. BOOT and post-divider baseline are unchanged.
#[cfg(feature = "ckgen6-lab")]
pub(super) struct Clock {
    saved: u32,
    expected: u32,
}
#[cfg(feature = "ckgen6-lab")]
impl Clock {
    fn pmu() -> &'static esp32c6::pmu::RegisterBlock {
        // SAFETY: only HP accesses the PMU in this startup-only interval.
        unsafe { &*esp32c6::PMU::ptr() }
    }
    pub(super) fn enter(r: &mut Row) -> Self {
        let rf = Self::pmu().rf_pwc();
        let saved = rf.read().bits();
        assert_eq!(read(RX_CTL), 0);
        let selected =
            r[88] == 24 || (cfg!(any(feature = "hold6-lab", feature = "live6-lab")) && r[88] == 23);
        assert_eq!(saved >> 28, if matches!(r[88], 23 | 24) { 10 } else { 0 });
        r[240] = saved >> 28;
        let expected = saved | (u32::from(selected) << 30);
        if selected {
            rf.modify(|_, w| w.xpd_ckgen_i2c().set_bit());
        }
        delay(100);
        let value = rf.read().bits();
        r[241] = value >> 28;
        if value != expected {
            if selected {
                rf.modify(|_, w| w.xpd_ckgen_i2c().clear_bit());
            }
            panic!("CKGEN refused");
        }
        Self { saved, expected }
    }
    pub(super) fn observe(&self, r: &mut Row) -> bool {
        if Self::pmu().rf_pwc().read().bits() != self.expected {
            return false;
        }
        r[244] += 1;
        true
    }
    pub(super) fn restore(self, r: &mut Row) {
        let rf = Self::pmu().rf_pwc();
        let tail = rf.read().bits();
        r[242] = tail >> 28;
        if self.saved != self.expected {
            rf.modify(|_, w| w.xpd_ckgen_i2c().clear_bit());
        }
        delay(100);
        let after = rf.read().bits();
        r[243] = after >> 28;
        assert_eq!(after, self.saved);
        assert_eq!(tail, self.expected);
    }
}

pub(super) fn sample(sys: &Sys, r: &mut Row, tail: bool) {
    let s = usize::from(tail);
    assert_eq!(read(RX_CTL), 0);
    assert_eq!(sys.modem_rst_conf().read().bits(), 0);
    r[205 + s] = power();
    #[cfg(not(feature = "ckgen6-lab"))]
    assert_eq!(r[205 + s], 10 * r[20]);
    r[207 + s] = sys.wifi_bb_cfg().read().bits() & 0x802;
    let (ctrl, values) = super::counters::project(read);
    r[209 + s] = ctrl;
    r[211 + 10 * s..221 + 10 * s].copy_from_slice(&values);
}
