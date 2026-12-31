//! Fixed receive clocks only. No ADC overrides, PBUS programming or TX.
use super::{read, sense, write};
const CLOCK: usize = 0x600a_0910;
const RX: u32 = 3 << 14;

pub(super) struct Receiver(u32);
impl Receiver {
    pub(super) fn start(profile: u32, row: &mut [u32; 17]) -> Self {
        let saved = read(CLOCK);
        assert_eq!(saved & RX, 0, "RX in use");
        let active = matches!(profile, 46 | 47 | 52..=67);
        if active {
            write(CLOCK, saved | RX);
        }
        let current = read(CLOCK);
        assert_eq!(current, if active { saved | RX } else { saved });
        row[12..].copy_from_slice(&sense::measure(profile));
        row[13] |= ((current & RX) >> 14) << 5;
        Self(saved)
    }
    pub(super) fn restore(self) {
        if read(CLOCK) != self.0 {
            write(CLOCK, self.0);
        }
        assert_eq!(read(CLOCK), self.0);
    }
}
