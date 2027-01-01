//! Fixed receive-only profiles. Gating always precedes queue publication.
//! Do not touch TX, gain RAM, CCA configuration or calibration commands.
use super::{CLOCK, FIELDS, GAIN, LATCH, Sys, change, delay, read};
use slos_rt::c6_bank::{self, MASKS};
const LIMITS: [usize; 4] = [LATCH, 0x600a713c, 0x600a7094, 0x600a0958];
const SAT: usize = 0x600a7068;
const INHIBIT: u32 = 1 << 29;
const FULL: u32 = super::super::GATES;
pub(in crate::port::wifi) struct Path {
    prior: [u32; 4],
    gain: u32,
    clock: u32,
    first: u32,
    profile: u32,
}
fn set(values: [u32; 4], sat: u32, gain: u32) {
    change(GAIN, INHIBIT, INHIBIT);
    for i in 0..4 {
        change(LIMITS[i], MASKS[i], values[i]);
    }
    change(SAT, 0xffff, sat);
    change(GAIN, INHIBIT, gain);
    delay(20);
}
impl Path {
    pub(in crate::port::wifi) fn apply(sys: &Sys, profile: u32) -> Self {
        let prior = LIMITS.map(read);
        let gain = read(GAIN);
        let clock = read(CLOCK);
        assert_eq!(c6_bank::unpack(prior), c6_bank::BASE);
        assert_eq!(read(SAT), 0);
        assert_eq!(gain & INHIBIT, 0);
        assert_eq!(sys.clk_conf1_force_on().read().bits(), FULL);
        if profile != 255 {
            assert!(profile <= 5);
            if profile >= 4 {
                set(
                    c6_bank::adjusted(prior),
                    if profile == 5 { 0x404 } else { 0 },
                    gain,
                );
            }
            if profile >= 3 {
                change(CLOCK, 0xc000, 0);
            }
            if profile >= 1 {
                sys.clk_conf1_force_on()
                    .modify(|_, w| w.clk_fe_cal_160m_fo().clear_bit());
            }
            if profile >= 2 {
                sys.clk_conf1_force_on()
                    .modify(|_, w| w.clk_wifimac_fo().clear_bit());
            }
            delay(20);
        }
        Self {
            prior,
            gain,
            clock,
            first: read(FIELDS) & 0x3ffff,
            profile,
        }
    }
    pub(in crate::port::wifi) fn observe(
        &self,
        sys: &Sys,
        r: &mut [u32],
        #[cfg(feature = "free6-lab")] expected: [u32; 2],
    ) {
        let p = self.profile;
        #[cfg(not(feature = "free6-lab"))]
        let mask = match p {
            0 | 255 => 0,
            1 => 0x8000,
            _ => 0x8200,
        };
        let limits = if matches!(p, 4 | 5) {
            c6_bank::LIMITS
        } else {
            c6_bank::BASE
        };
        #[cfg(not(feature = "free6-lab"))]
        let expected = [FULL, FULL & !mask];
        let ok = sys.clk_conf1_force_on().read().bits() == expected[1]
            && sys.clk_conf1().read().bits() == expected[0]
            && read(SAT) == if p == 5 { 0x404 } else { 0 }
            && c6_bank::unpack(LIMITS.map(read)) == limits;
        // Signed raw CCA field biased by 128. Units and calibration unknown.
        let cca = (read(0x600a701c) & 255) ^ 128;
        r[1] = if r[0] == 0 { cca } else { r[1].min(cca) };
        r[2] = r[2].max(cca);
        r[3] += u32::from(read(FIELDS) & 0x3ffff != self.first);
        r[0] += u32::from(ok);
    }
    pub(in crate::port::wifi) fn restore(self, sys: &Sys) -> bool {
        if self.profile != 255 {
            sys.clk_conf1_force_on()
                .modify(|_, w| w.clk_wifimac_fo().set_bit().clk_fe_cal_160m_fo().set_bit());
            delay(10);
            if self.profile >= 3 {
                change(CLOCK, 0xc000, self.clock);
            }
            if self.profile >= 4 {
                set(self.prior, 0, self.gain);
            }
        }
        sys.clk_conf1_force_on().read().bits() == FULL
            && read(CLOCK) == self.clock
            && read(GAIN) == self.gain
            && read(SAT) == 0
            && LIMITS.map(read) == self.prior
    }
}
