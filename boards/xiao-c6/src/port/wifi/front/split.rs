//! Fixed startup sequence. No live descriptors, test bit never combined with tuning.
use super::{
    AUTO, CLOCK, FIELDS, Front, SELECT, Sys, WIFI, change, delay, pair, power, read, sample,
};
use crate::port::wifi::{self, Row};
const TEST: u32 = 1 << 20;
fn control() -> u32 {
    assert_eq!(
        [wifi::RX_CTL, wifi::RX_NEXT, wifi::RX_LAST].map(wifi::read),
        [0; 3]
    );
    let state = sample() & 0x1ff;
    assert_eq!(state & 2, 0);
    state | (((read(FIELDS) & TEST) >> 20) << 9) | ((wifi::read(wifi::READY) & 1) << 10)
}
pub(in crate::port::wifi) fn record(sys: &Sys, r: &mut Row, j: usize) {
    let p = 236 + j * 24;
    r[p + 22] = control();
    wifi::tap::survey(
        sys,
        &mut r[p..p + 22],
        Some(slos_rt::c6_tap::split_source(j)),
    );
    r[p + 23] = control();
}

pub(in crate::port::wifi) fn untuned(sys: &Sys, r: &mut Row) {
    // Repeat the old 77 / 80 / 77 pulse sequence with identical RX fields.
    // Each group starts from an independent digital FE reset.
    for (first, end, test) in [(0, 1, false), (1, 4, true), (4, 5, false)] {
        let reset = Front::start(sys, false);
        let active = r[20] == 1;
        let saved = [SELECT, AUTO, CLOCK, FIELDS].map(read);
        assert_eq!(saved[3] & TEST, 0);
        let rf = power().rf_pwc();
        if active {
            rf.modify(|_, w| w.xpd_rfrx_pbus().set_bit());
            delay(50);
            change(CLOCK, 0xc000, 0xc000);
            if test {
                change(FIELDS, TEST, TEST);
            }
            change(AUTO, 1 << 27, 0);
            change(SELECT, 1, 1);
            pair([0x189, 0x100]);
            delay(50);
            assert_eq!(read(FIELDS) & 0x3ffff, 0x189 << 9 | 0x100);
        }
        for j in first..end {
            record(sys, r, j);
        }
        if active {
            pair([0, 0]);
            change(SELECT, u32::MAX, saved[0]);
            change(AUTO, 1 << 27, saved[1]);
            if test {
                change(FIELDS, TEST, 0);
            }
            change(CLOCK, 0xc000, saved[2]);
            rf.modify(|_, w| w.xpd_rfrx_pbus().clear_bit());
            delay(50);
        }
        assert_eq!(read(FIELDS) & TEST, 0);
        assert!(reset.stop());
    }
}
pub(in crate::port::wifi) fn gate(sys: &Sys, r: &mut Row) {
    assert_eq!(read(FIELDS) & TEST, 0);
    let old = read(WIFI);
    record(sys, r, 5);
    if r[20] == 1 {
        change(WIFI, 2, 0);
        delay(100);
    }
    record(sys, r, 6);
    if r[20] == 1 {
        change(WIFI, 2, old);
        delay(100);
    }
    assert_eq!(read(WIFI), old);
    record(sys, r, 7);
}
pub(in crate::port::wifi) fn clock(sys: &Sys, r: &mut Row) {
    let saved = read(CLOCK);
    record(sys, r, 10);
    if r[20] == 1 {
        change(CLOCK, 0xc000, 0xc000);
        delay(20);
    }
    record(sys, r, 11);
    if r[20] == 1 {
        change(CLOCK, 0xc000, saved);
        delay(20);
    }
    assert_eq!(read(CLOCK), saved);
    for j in 12..15 {
        record(sys, r, j);
    }
}
