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
        if active && test {
            routes(sys, r, true);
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
    if r[20] == 1 {
        routes(sys, r, false);
    }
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

// No tuning, descriptors or simultaneous test and baseband bits. Retain a
// single periodic reference locally only until this sweep ends.
fn routes(sys: &Sys, r: &mut Row, test: bool) {
    use slos_rt::c6_tap::{decimation45, lane_stats, path45};
    let mut reference = None;
    let bank = usize::from(!test) * 17;
    let direction = usize::from(r[88] == 5) * 34;
    let expected = if test { 0x23d } else { 0xbd };
    for j in 0..17 {
        let i = direction + bank + j;
        let p = 668 + (bank + j) * 30;
        let (capture, extra) = r[p..p + 30].split_at_mut(22);
        extra[4] = control();
        assert_eq!(extra[4], expected);
        let route = path45(i);
        wifi::tap::observe(sys, capture, Some(route), |words, period, owner| {
            extra[6] = owner;
            extra[7] = words
                .windows(2)
                .filter(|w| {
                    slos_rt::window::signed10(w[0]).abs_diff(slos_rt::window::signed10(w[1])) > 8
                })
                .count() as u32;
            extra[..3].copy_from_slice(&lane_stats(words));
            extra[3] = 64;
            if period == if route.1 == 1 { 32 } else { 64 } {
                let cycle: &[u32; 64] = words[..64].try_into().unwrap();
                if j == 0 {
                    reference = Some(*cycle);
                }
                if let Some(base) = &reference {
                    extra[3] = decimation45(base, cycle, route.1);
                }
            }
        });
        extra[5] = control();
        assert_eq!(extra[5], expected);
    }
    if let Some(base) = &mut reference {
        base.fill(0);
        core::hint::black_box(base);
    }
}
