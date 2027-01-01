//! Only noise-floor control bits, under the same exclusive stopped RX guard.
use super::super::{RX_CTL, Row, read as mac};
use super::{change, delay, power, read};
use slos_rt::c6_noise::{BASE, FIRST, SECOND, stages};

pub(super) const CTRL: usize = 0x600a7018;
fn stopped() -> bool {
    mac(RX_CTL) == 0 && power().rf_pwc().read().bits() >> 28 == 14
}

fn set(mask: u32, value: u32) -> bool {
    if !stopped() {
        return false;
    }
    if (read(CTRL) ^ value) & mask != 0 {
        change(CTRL, mask, value);
        delay(2);
    }
    stopped() && (read(CTRL) ^ value) & mask == 0
}

pub(in crate::port::wifi) fn start(r: &mut Row, owned: &mut u32) -> bool {
    let enable = r[88] == 24;
    let initial = read(CTRL);
    let expected = stages(initial, enable);
    r[BASE] = initial;
    if read(CTRL) != initial {
        return false;
    }
    if enable {
        if !stopped() {
            return false;
        }
        *owned = FIRST & !initial;
        if !set(FIRST, expected[1]) {
            return false;
        }
    }
    r[BASE + 1] = read(CTRL);
    if r[BASE + 1] != expected[1] {
        return false;
    }
    if enable {
        *owned |= SECOND & !initial;
        if !set(SECOND, expected[2]) {
            return false;
        }
    }
    r[BASE + 2] = read(CTRL);
    r[BASE + 2] == expected[2]
}

pub(in crate::port::wifi) fn finish(r: &mut Row, owned: u32) {
    r[BASE + 3] = read(CTRL);
    let initial = r[BASE];
    if r[88] == 24 {
        let second = owned & SECOND == 0 || set(SECOND, initial);
        let first = owned & FIRST == 0 || set(FIRST, initial);
        if !second || !first {
            r[BASE + 11] = u32::MAX;
        }
    }
    r[BASE + 4] = read(CTRL);
}
