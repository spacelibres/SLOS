//! C6 modem digital gate, never the TX supply. Only the known Wi-Fi
//! enable bit can be pulsed. No new analog bus accesses.
use super::{RX_CTL, Row, Sys, delay, read};
use core::sync::atomic::{Ordering::SeqCst, fence};
use slos_rt::c6_bbseq::{self as model, ENABLE, GATE_WORDS, INPUTS};
const BASE: usize = 383;
const _: () = assert!(BASE + model::WORDS == super::DETAIL);
const REG: [usize; INPUTS] = [
    0x600a0414, 0x600a044c, 0x600a0450, 0x600a0468, 0x600a046c, 0x600a08f8, 0x600a7400, 0x600a7428,
];

pub(super) fn capture(sys: &Sys, r: &mut Row, slot: usize) {
    r[BASE + slot] = sys.wifi_bb_cfg().read().bits();
}
fn inputs(r: &mut Row, tail: bool) {
    let p = BASE + GATE_WORDS + usize::from(tail) * INPUTS;
    r[p..p + INPUTS].copy_from_slice(&REG.map(|addr| {
        // SAFETY: fixed aligned FE and BB configuration registers. The
        // peripheral clocks remain enabled and the HP owns the modem.
        unsafe { core::ptr::without_provenance::<u32>(addr).read_volatile() }
    }));
}
fn enable(sys: &Sys, enabled: bool) {
    // SAFETY: read-modify-write bit 1 only while stopped. All other bits,
    // especially 11 and 28, retain their previous value.
    sys.wifi_bb_cfg()
        .modify(|v, w| unsafe { w.bits((v.bits() & !ENABLE) | if enabled { ENABLE } else { 0 }) });
    fence(SeqCst);
}
pub(super) fn prepare(sys: &Sys, r: &mut Row) -> bool {
    let active = r[20] == 1;
    let edge = model::edge(cfg!(feature = "bbrev6-lab"), r[88]);
    let safe = || {
        // SAFETY: exclusive read, no PMU writes.
        let pmu = unsafe { &*esp32c6::PMU::ptr() };
        read(RX_CTL) == 0
            && sys.modem_rst_conf().read().bits() == 0
            && pmu.rf_pwc().read().bits() >> 28 == if active { 14 } else { 0 }
    };
    if !safe() || (edge && !active) {
        return false;
    }
    inputs(r, false);
    capture(sys, r, 3);
    let saved = r[BASE + 3];
    if saved != r[BASE + 2] || saved & ENABLE != ENABLE * u32::from(active) {
        return false;
    }
    if edge {
        enable(sys, false);
    }
    delay(4);
    capture(sys, r, 4);
    // Restore the original enable bit even if its low readback failed.
    if edge {
        enable(sys, true);
    }
    delay(100);
    capture(sys, r, 5);
    r[BASE + 4] == if edge { saved & !ENABLE } else { saved } && r[BASE + 5] == saved && safe()
}
pub(super) fn poll(sys: &Sys, r: &mut Row) -> bool {
    let word = sys.wifi_bb_cfg().read().bits();
    if word != r[BASE + 5] {
        return false;
    }
    if let Some(j) = slos_rt::c6_live::TICKS
        .iter()
        .position(|&tick| tick == r[25])
    {
        r[BASE + 6 + j] = word;
    }
    r[BASE + 13] += 1;
    true
}
pub(super) fn tail(sys: &Sys, r: &mut Row) {
    if read(RX_CTL) == 0 {
        capture(sys, r, 11);
        inputs(r, true);
    }
}
