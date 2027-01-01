//! Change the digital clock overrides only while RX is stopped.
//! Ordinary FE APB, Wi-Fi APB, FE 80/160 MHz and BB enables stay on.
//! No clock-source, PMU, PLL, calibration or transmitter writes.
use super::{GATES, RX_CTL, Row, Sys, delay, read};
const BASE: usize = 330;
const _: () = assert!(
    super::DETAIL
        == BASE
            + slos_rt::c6_clock::WORDS
            + (cfg!(feature = "analog6-lab") as usize) * slos_rt::c6_analog::WINDOW
            + (cfg!(feature = "index6-lab") as usize) * slos_rt::c6_index::WORDS
            + (cfg!(any(feature = "bbadc6-lab", feature = "pace6-lab")) as usize)
                * slos_rt::c6_bbadc::WORDS
            + (cfg!(feature = "rfpath6-lab") as usize) * 2 * slos_rt::c6_rfpath::WORDS
            + (cfg!(feature = "bbseq6-lab") as usize) * slos_rt::c6_bbseq::WORDS
            + (cfg!(feature = "bbread6-lab") as usize) * slos_rt::c6_digital::WINDOW
            + (cfg!(feature = "iqctrl6-lab") as usize) * slos_rt::c6_iq_trial::WORDS
            + (cfg!(feature = "gaincode6-lab") as usize) * slos_rt::c6_gain_plan::WINDOW
            + (cfg!(feature = "pbus6-lab") as usize) * slos_rt::c6_pbus::WINDOW
            + (cfg!(feature = "track6-lab") as usize) * slos_rt::c6_agc_watch::WORDS
            + (cfg!(feature = "sdm6-lab") as usize) * slos_rt::c6_synth::sdm::WORDS
            + (cfg!(feature = "noise6-lab") as usize) * slos_rt::c6_noise::WORDS
            + (cfg!(any(
                feature = "stream6-lab",
                feature = "speed6-lab",
                feature = "edge6-lab"
            )) as usize)
                * slos_rt::c6_stream::WORDS
            + (cfg!(feature = "edge6-lab") as usize) * slos_rt::c6_edge::WORDS
);
const LOW_FORCE: u32 = 0x17dff;
const FE: u32 = 0x1800;
fn pair(sys: &Sys) -> [u32; 2] {
    [
        sys.clk_conf1().read().bits(),
        sys.clk_conf1_force_on().read().bits(),
    ]
}
fn record(sys: &Sys, r: &mut Row, stage: usize) -> [u32; 2] {
    let p = BASE + 2 * stage;
    let state = pair(sys);
    r[p..p + 2].copy_from_slice(&state);
    state
}
pub(super) struct Override {
    original: [u32; 2],
    pub(super) expected: [u32; 2],
}
impl Override {
    pub(super) fn enter(sys: &Sys, r: &mut Row) -> Self {
        assert_eq!(read(RX_CTL), 0);
        let live = matches!(r[88], 23 | 24);
        let release = live && (cfg!(feature = "fe6-lab") || r[88] == 24);
        let trim = cfg!(feature = "fe6-lab")
            && (r[88] == 24 || (cfg!(feature = "analog6-lab") && r[88] == 23));
        let original = record(sys, r, 0);
        assert_eq!(
            original,
            [GATES, if live { GATES & !0x8200 } else { GATES }]
        );
        let expected = [
            if trim { GATES & !FE } else { GATES },
            if release {
                original[1] & !LOW_FORCE
            } else {
                original[1]
            },
        ];
        let guard = Self { original, expected };
        if release {
            // SAFETY: HP is the sole modem owner. Remove only the existing
            // low Wi-Fi/FE overrides, preserving unrelated domains.
            sys.clk_conf1_force_on()
                .modify(|s, w| unsafe { w.bits(s.bits() & !LOW_FORCE) });
        }
        delay(20);
        if record(sys, r, 1) != [original[0], expected[1]] {
            guard.revert(sys);
            panic!("force readback");
        }
        if trim {
            sys.clk_conf1()
                .modify(|_, w| w.clk_fe_20m_en().clear_bit().clk_fe_40m_en().clear_bit());
        }
        delay(20);
        if record(sys, r, 2) != expected {
            guard.revert(sys);
            panic!("enable readback");
        }
        guard
    }
    pub(super) fn poll(&self, sys: &Sys, r: &mut Row) -> bool {
        if pair(sys) != self.expected {
            return false;
        }
        r[BASE + 12] += 1;
        true
    }
    fn enable(&self, sys: &Sys) {
        if self.expected[0] != self.original[0] {
            sys.clk_conf1()
                .modify(|_, w| w.clk_fe_20m_en().set_bit().clk_fe_40m_en().set_bit());
        }
        delay(20);
    }
    fn force(&self, sys: &Sys) {
        if self.expected[1] != self.original[1] {
            // SAFETY: restore only the low overrides captured before entry.
            sys.clk_conf1_force_on().modify(|s, w| unsafe {
                w.bits((s.bits() & !LOW_FORCE) | (self.original[1] & LOW_FORCE))
            });
        }
        delay(20);
    }
    fn revert(&self, sys: &Sys) {
        self.enable(sys);
        self.force(sys);
        assert_eq!(pair(sys), self.original);
    }
    pub(super) fn restore(self, sys: &Sys, r: &mut Row) {
        assert_eq!(read(RX_CTL), 0);
        let tail = record(sys, r, 3);
        self.enable(sys);
        let restored = record(sys, r, 4);
        self.force(sys);
        assert_eq!(record(sys, r, 5), self.original);
        assert_eq!(restored, [self.original[0], self.expected[1]]);
        assert_eq!(tail, self.expected);
    }
}
