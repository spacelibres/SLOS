//! Only the exclusive HP startup path owns the bus. No write command.
use super::super::{RX_CTL, Row, read};
use super::{access, byte, delay, power};
use slos_rt::c6_rfpath::{Capture, WORDS};

const BASE: usize = 383;
const _: () = assert!(BASE + 2 * WORDS == super::super::DETAIL);

fn capture(expected: u32) -> Option<Capture> {
    let power_ok = || power().rf_pwc().read().bits() == expected && expected & (1 << 28) == 0;
    if !power_ok() {
        return None;
    }
    let data = access(|bus| {
        let b = |s, r| byte(bus, s, r);
        let set = || {
            Some([
                u32::from_le_bytes([b(0x62, 0)?, b(0x62, 3)?, b(0x62, 16)?, b(0x63, 1)?]),
                u32::from_le_bytes([b(0x63, 2)?, b(0x67, 2)?, b(0x67, 24)?, b(0x67, 25)?]),
                u32::from_le_bytes([b(0x62, 1)?, b(0x62, 2)?, b(0x62, 12)?, b(0x67, 3)?]),
                u32::from_le_bytes([b(0x62, 5)?, b(0x62, 6)?, b(0x62, 7)?, b(0x66, 4)?]),
            ])
        };
        let [a, b, c, d] = set()?;
        let [e, f, g, h] = set()?;
        Some([a, b, c, d, e, f, g, h])
    })?;
    power_ok().then_some(data)
}

// Before modem startup. Only power the PLL control bus, restore even on timeout.
// No Wi-Fi MAC register access while its clock is gated.
pub(crate) fn initial() -> Option<Capture> {
    let rf = power().rf_pwc();
    let saved = rf.read().bits();
    if saved != 0x0c00_0000 {
        return None;
    }
    rf.modify(|_, w| w.xpd_pll_i2c().set_bit());
    delay(100);
    let raw = capture(saved | 1 << 31);
    rf.modify(|_, w| w.xpd_pll_i2c().clear_bit());
    delay(100);
    if rf.read().bits() != saved {
        return None;
    }
    raw
}

pub(in crate::port::wifi) fn observe(r: &mut Row, tail: bool) {
    if r[20] == 0 {
        return;
    }
    // Always allow the outer cleanup to complete, even after a failed read.
    let saved = power().rf_pwc().read().bits();
    if saved >> 28 != 14 || read(RX_CTL) != 0 {
        return;
    }
    if let Some(data) = capture(saved)
        && read(RX_CTL) == 0
    {
        let offset = BASE + usize::from(tail) * WORDS;
        r[offset..offset + WORDS].copy_from_slice(&data);
    }
}
