//! Keep a previously exercised RX-only pair selected until MAC stop.
//! Never issue index, gain-table, TX or calibration commands.
use super::super::{RX_CTL, read as mac};
use super::{AUTO, CLOCK, GAIN, SELECT, change, delay, pair, power, read, sample};

const INHIBIT: u32 = 1 << 29;
const AUTONOMOUS: u32 = 1 << 27;
const RX_CLOCKS: u32 = 0xc000;
pub(in crate::port::wifi) struct HeldRx(Option<[u32; 4]>);

impl HeldRx {
    pub(in crate::port::wifi) fn begin(profile: u32) -> Self {
        let manual = cfg!(feature = "gaincode6-lab");
        if profile != 24 && !(manual && profile == 23) {
            delay(64);
            return Self(None);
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
        let selected = if manual {
            slos_rt::c6_gain_plan::trial((profile - 22) as usize).expect("fixed RX code")
        } else {
            [0x189, 0x100]
        };
        pair(selected);
        delay(50);
        change(CLOCK, RX_CLOCKS, saved[3]);
        let held = Self(Some(saved));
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
