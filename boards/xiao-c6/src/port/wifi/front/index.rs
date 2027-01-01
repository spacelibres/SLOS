//! Change only the RX index while stopped. No rising edge on the force
//! bit, table port access or modification of the second FE boundary.
use super::super::{RX_CTL, Row, read as mac};
use super::{GAIN, LATCH, change, delay, power, read};
use slos_rt::c6_index::{MASK, WORDS, armed};
const FE: usize = 0x600a0958;
const INHIBIT: u32 = 1 << 29;
pub(in crate::port::wifi) const BASE: usize = 383;
const _: () = assert!(BASE + WORDS == super::super::DETAIL);

fn boundary(value: u32) -> u32 {
    (value >> 4) & 65535
}

pub(in crate::port::wifi) struct Index {
    original: u32,
    target: u32,
    fe: u32,
    gain: u32,
}
impl Index {
    fn program(&self, word: u32) -> bool {
        assert_eq!(mac(RX_CTL), 0);
        assert_eq!(power().rf_pwc().read().bits() >> 28, 10);
        change(GAIN, INHIBIT, INHIBIT);
        delay(4);
        let inhibited = read(GAIN) == self.gain | INHIBIT;
        let safe = inhibited && (read(LATCH) & !MASK) == (self.original & !MASK);
        if safe {
            change(LATCH, MASK, word);
        }
        delay(4);
        change(GAIN, INHIBIT, self.gain);
        delay(20);
        safe && read(LATCH) == word && read(GAIN) == self.gain && read(FE) == self.fe
    }
    pub(in crate::port::wifi) fn enter(r: &mut Row) -> Option<Self> {
        let w = match r[88] {
            23 => 1,
            24 => 2,
            255 => return None,
            _ => unreachable!(),
        };
        let original = read(LATCH);
        let fe = read(FE);
        let gain = read(GAIN);
        assert_eq!(gain & INHIBIT, 0);
        let mode = if cfg!(feature = "reverse6-lab") {
            "reverse6"
        } else {
            "index6"
        };
        let target = armed(mode, w, original, boundary(fe)).expect("unrecognized gain state");
        let guard = Self {
            original,
            target,
            fe,
            gain,
        };
        if !guard.program(target) {
            assert!(guard.program(original));
            panic!("RX index readback");
        }
        r[BASE] = original;
        r[BASE + 1] = read(LATCH);
        r[BASE + 4] = boundary(fe);
        Some(guard)
    }
    pub(in crate::port::wifi) fn poll(&self, r: &mut Row) -> bool {
        let ok = read(LATCH) == self.target && read(FE) == self.fe && read(GAIN) == self.gain;
        r[BASE + 6] += u32::from(ok);
        ok
    }
    pub(in crate::port::wifi) fn restore(self, r: &mut Row) {
        r[BASE + 2] = read(LATCH);
        assert!(self.program(self.original));
        r[BASE + 3] = read(LATCH);
        r[BASE + 5] = boundary(read(FE));
        assert_eq!(r[BASE + 2], self.target);
        assert_eq!(r[BASE + 3], self.original);
    }
}
