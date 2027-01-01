//! C6 RF synthesizer observations with exclusive startup ownership.
#[cfg(any(feature = "bbadc6-lab", feature = "pace6-lab"))]
pub(super) mod bbadc;
#[cfg(feature = "rfpath6-lab")]
pub(super) mod rfpath;
use super::delay;
use crate::now;
type Ana = esp32c6::i2c_ana_mst::RegisterBlock;
fn power() -> &'static esp32c6::pmu::RegisterBlock {
    // SAFETY: HP exclusively owns PMU until normal startup.
    unsafe { &*esp32c6::PMU::ptr() }
}
fn read(addr: usize) -> u32 {
    // SAFETY: private fixed aligned FE status locations, clocks enabled.
    unsafe { core::ptr::without_provenance::<u32>(addr).read_volatile() }
}
fn byte(bus: &Ana, slave: u8, reg: u8) -> Option<u8> {
    let (mask, master) = match (slave, reg) {
        (0x62, 0 | 5 | 6 | 7 | 11 | 12 | 17) => (5, 1),
        #[cfg(feature = "sync6-lab")]
        (0x62, 1 | 2) => (5, 1),
        #[cfg(feature = "rfpath6-lab")]
        (0x62, 3 | 16) => (5, 1),
        #[cfg(feature = "rfpath6-lab")]
        (0x67, 2 | 3 | 24 | 25) => (2, 1),
        (0x63, 0..=6) => (4, 1),
        #[cfg(any(feature = "bbadc6-lab", feature = "pace6-lab"))]
        (0x66, 8..=10) => (
            7,
            usize::from(!bus.ana_conf2().read().bbpll_mst_sel().bit()),
        ),
        (0x66, 4) => (
            7,
            usize::from(!bus.ana_conf2().read().bbpll_mst_sel().bit()),
        ),
        _ => unreachable!(),
    };
    let ctrl = bus.i2c_ctrl(master);
    if ctrl.read().busy().bit() {
        return None;
    }
    // SAFETY: select one fixed read path, never replay a command.
    bus.ana_conf1()
        .write(|w| unsafe { w.bits(0x00ff_ffff & !(1 << mask)) });
    // SAFETY: fixed board-only slave and register, R/W cleared.
    ctrl.write(|w| unsafe {
        w.slave_addr()
            .bits(slave)
            .slave_reg_addr()
            .bits(reg)
            .read_write()
            .clear_bit()
    });
    let t = now();
    loop {
        let c = ctrl.read();
        if !c.busy().bit() {
            return (!c.read_write().bit()
                && c.slave_addr().bits() == slave
                && c.slave_reg_addr().bits() == reg)
                .then_some(c.data().bits());
        }
        if now() - t >= 100 {
            return None;
        }
    }
}
fn access<T>(op: impl FnOnce(&Ana) -> T) -> T {
    // SAFETY: exclusive HP startup, no concurrent bus or clock users.
    let (lp, bus) = unsafe { (&*esp32c6::MODEM_LPCON::ptr(), &*esp32c6::I2C_ANA_MST::ptr()) };
    let clk = lp.clk_conf();
    let fo = lp.clk_conf_force_on();
    let en = clk.read().clk_i2c_mst_en().bit();
    let forced = fo.read().clk_i2c_mst_fo().bit();
    clk.modify(|_, w| w.clk_i2c_mst_en().set_bit());
    fo.modify(|_, w| w.clk_i2c_mst_fo().set_bit());
    let saved = bus.ana_conf1().read().bits();
    let route = bus.ana_conf2().read().bits();
    let result = op(bus);
    // SAFETY: restore the saved selector mask only, not the command port.
    bus.ana_conf1().write(|w| unsafe { w.bits(saved) });
    assert_eq!(bus.ana_conf1().read().bits(), saved);
    assert_eq!(bus.ana_conf2().read().bits(), route);
    fo.modify(|_, w| w.clk_i2c_mst_fo().bit(forced));
    clk.modify(|_, w| w.clk_i2c_mst_en().bit(en));
    assert_eq!(fo.read().clk_i2c_mst_fo().bit(), forced);
    assert_eq!(clk.read().clk_i2c_mst_en().bit(), en);
    result
}
#[cfg(not(feature = "sdm6-lab"))]
const DEFAULT: u16 = slos_rt::c6_synth::RESET;
const NRX: usize = 0x600a_7848;
fn scale(value: u32) {
    // SAFETY: only the digital NRX ratio and exponent, while MAC RX is stopped.
    // No change to the three unrelated upper bits.
    let word = (read(NRX) & !slos_rt::c6_synth::MASK) | (value & slos_rt::c6_synth::MASK);
    unsafe { core::ptr::without_provenance_mut::<u32>(NRX).write_volatile(word) }
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}
#[cfg(not(feature = "sync6-lab"))]
const TARGET: u16 = slos_rt::c6_synth::CHANNEL6;
#[cfg(feature = "sync6-lab")]
use slos_rt::c6_synth::divider::{TARGET, stable};

#[cfg(feature = "sync6-lab")]
fn coarse() -> u32 {
    if power().rf_pwc().read().bits() >> 28 != 10 || super::read(super::RX_CTL) != 0 {
        return u32::MAX;
    }
    access(|bus| {
        let pair = || {
            Some(u16::from_le_bytes([
                byte(bus, 0x62, 1)?,
                byte(bus, 0x62, 2)?,
            ]))
        };
        match (pair(), pair()) {
            (Some(a), Some(b)) => u32::from(a) | (u32::from(b) << 16),
            _ => u32::MAX,
        }
    })
}
// The caller passes row[26..]. Only sync6 reserves these four words.
#[cfg(feature = "sync6-lab")]
const CODE: usize = 236 - 26;
#[cfg(feature = "sdm6-lab")]
mod sdm;
#[cfg(not(feature = "sdm6-lab"))]
fn program(value: u16) -> bool {
    // Only changed fractional bytes. No analog gain, calibration or TX commands.
    assert!(matches!(value, DEFAULT | TARGET));
    if power().rf_pwc().read().bits() >> 28 != 10 || super::read(super::RX_CTL) != 0 {
        return false;
    }
    access(|bus| {
        let ctrl = bus.i2c_ctrl(1);
        if ctrl.read().busy().bit() {
            return false;
        }
        // SAFETY: fixed C6 synthesizer bank 0x63, selector bit 4.
        bus.ana_conf1().write(|w| unsafe { w.bits(0x00ff_ffef) });
        let changes = if cfg!(feature = "sync6-lab") { 1 } else { 2 };
        for (reg, data) in [4u8, 5].into_iter().zip(value.to_be_bytes()).take(changes) {
            // SAFETY: no externally supplied values or addressing.
            ctrl.write(|w| unsafe {
                w.slave_addr()
                    .bits(0x63)
                    .slave_reg_addr()
                    .bits(reg)
                    .data()
                    .bits(data)
                    .read_write()
                    .set_bit()
            });
            let t = now();
            while ctrl.read().busy().bit() {
                if now() - t >= 100 {
                    return false;
                }
            }
        }
        delay(250);
        true
    })
}
fn snapshot() -> [u32; 5] {
    access(|bus| {
        let sample = || -> Option<[u32; 4]> {
            let b = |s, r| byte(bus, s, r);
            let a = u32::from_le_bytes([b(0x66, 4)?, b(0x62, 7)?, b(0x62, 0)?, b(0x63, 0)?]);
            let word = u32::from_be_bytes([b(0x63, 3)?, b(0x63, 4)?, b(0x63, 5)?, b(0x63, 6)?]);
            let status = u32::from_le_bytes([b(0x62, 5)?, b(0x62, 6)?, b(0x62, 12)?, b(0x62, 17)?]);
            let config = u32::from_le_bytes([
                b(0x62, 11)?,
                b(0x63, 1)?,
                b(0x63, 2)?,
                (bus.ana_conf0().read().bits() >> 27 & 1) as u8,
            ]);
            Some([a, word, status, config])
        };
        let (Some(v), Some(other)) = (sample(), sample()) else {
            return [u32::MAX; 5];
        };
        // 0x62.5 and .17 are live indicators, not configuration bytes.
        let stable = v[0] == other[0]
            && v[1] == other[1]
            && v[3] == other[3]
            && ((v[2] ^ other[2]) & 0xffff00) == 0;
        let state = (power().rf_pwc().read().bits() >> 28)
            | ((read(0x600a00cc) >> 8 & 1) << 4)
            | (u32::from(stable) << 5);
        [v[0], v[1], state, v[2], v[3]]
    })
}
const OFF: [u32; 5] = [99, 0, 32, 0, 0];
fn baseline(v: [u32; 5], reference: u32) -> bool {
    v[0] == (0x5b700300 | reference) && v[1] == 0x08dd_dd07 && v[2] == 42 && v[4] == 0x0100ab24
}
pub(super) struct Radio {
    active: bool,
    original: u32,
    reference: u32,
}
impl Radio {
    pub(super) fn enter(active: bool, row: &mut [u32], reference: u32) -> Self {
        let rf = power().rf_pwc();
        let original = rf.read().bits();
        let rx = u32::from(active) * 2;
        assert_eq!(original >> 28, rx);
        let mut off = OFF;
        off[0] = reference;
        off[2] |= rx;
        assert_eq!(snapshot(), off);
        if active {
            rf.modify(|_, w| w.xpd_pll_i2c().set_bit());
            delay(100);
        }
        let prior = snapshot();
        row[20] = read(NRX);
        row[..5].copy_from_slice(&prior);
        if active {
            if !baseline(prior, reference) || prior[3] & 0xffff00 != 0xc00 {
                rf.modify(|_, w| w.xpd_pll_i2c().clear_bit());
                panic!("unrecognized reset state")
            }
            #[cfg(feature = "sync6-lab")]
            {
                row[CODE] = coarse();
                if stable(row[CODE]).is_none() {
                    rf.modify(|_, w| w.xpd_pll_i2c().clear_bit());
                    panic!("unstable coarse control")
                }
            }
            #[cfg(not(feature = "sdm6-lab"))]
            let changed = program(TARGET);
            #[cfg(feature = "sdm6-lab")]
            let changed = sdm::apply(row, false);
            let check = snapshot();
            row[5..10].copy_from_slice(&check);
            #[cfg(feature = "sdm6-lab")]
            let applied = changed;
            #[cfg(feature = "sync6-lab")]
            let changed = {
                row[CODE + 1] = coarse();
                changed && row[CODE + 1] == row[CODE]
            };
            if !changed
                || check[1] != 0x08000007 | (u32::from(TARGET) << 8)
                || check[2] & 0x2f != 42
            {
                #[cfg(not(feature = "sdm6-lab"))]
                let recovered = program(DEFAULT) && baseline(snapshot(), reference);
                #[cfg(feature = "sdm6-lab")]
                let recovered =
                    (!applied || sdm::apply(row, true)) && baseline(snapshot(), reference);
                rf.modify(|_, w| w.xpd_pll_i2c().clear_bit());
                assert!(recovered, "divider restore");
                panic!("divider write")
            }
        } else {
            row[5..10].copy_from_slice(&snapshot());
        }
        if active {
            scale(slos_rt::c6_synth::NRX6);
        }
        row[21] = read(NRX);
        Self {
            active,
            original,
            reference,
        }
    }
    pub(super) fn exit(self, row: &mut [u32]) {
        row[22] = read(NRX);
        if self.active {
            scale(row[20]);
        }
        row[23] = read(NRX);
        row[10..15].copy_from_slice(&snapshot());
        let rf = power().rf_pwc();
        let mut restored = !self.active;
        #[cfg(feature = "sync6-lab")]
        if self.active {
            row[CODE + 2] = coarse();
        }
        #[cfg(feature = "sdm6-lab")]
        if self.active {
            restored = sdm::apply(row, true) && baseline(snapshot(), self.reference);
        }
        #[cfg(not(feature = "sdm6-lab"))]
        if self.active {
            for _ in 0..2 {
                if program(DEFAULT) && baseline(snapshot(), self.reference) {
                    restored = true;
                    break;
                }
            }
        }
        let final_state = snapshot();
        #[cfg(feature = "sync6-lab")]
        if self.active {
            row[CODE + 3] = coarse();
        }
        row[15..20].copy_from_slice(&final_state);
        rf.modify(|_, w| w.xpd_pll_i2c().clear_bit());
        delay(100);
        assert_eq!(rf.read().bits(), self.original);
        #[cfg(feature = "sync6-lab")]
        assert_eq!(
            row[CODE..CODE + 4],
            [row[CODE]; 4],
            "coarse control changed"
        );
        let mut off = OFF;
        off[0] = self.reference;
        off[2] |= self.original >> 28;
        assert_eq!(snapshot(), off);
        assert!(
            restored
                && (!self.active || baseline(final_state, self.reference))
                && row[23] == row[20]
        );
    }
}

/// Window comparator, not a frequency counter or a PLL lock bit.
#[cfg(feature = "gain-lab")]
pub(super) fn window() -> usize {
    if power().rf_pwc().read().bits() >> 28 != 10 {
        return 4;
    }
    access(|bus| {
        if byte(bus, 0x66, 4) != Some(99) || byte(bus, 0x62, 7) != Some(3) {
            return 4;
        }
        byte(bus, 0x62, 12).map_or(4, |x| usize::from((x >> 2) & 3))
    })
}
