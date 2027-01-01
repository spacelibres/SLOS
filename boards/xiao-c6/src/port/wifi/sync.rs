//! C6 only. Reset the digital BB in isolation, never a powered RF path.
//! Counter projections are read-only. Never clear or enable statistics here.
use super::{EVENTS, GATES, READY, RX_BASE, RX_CTL, RX_LAST, RX_NEXT, Row, Sys, delay, read};

fn power() -> u32 {
    // SAFETY: the HP owns PMU exclusively during startup.
    unsafe { (&*esp32c6::PMU::ptr()).rf_pwc().read().bits() >> 28 }
}
fn stopped(sys: &Sys) {
    assert_eq!(power(), 0);
    assert_eq!(sys.modem_rst_conf().read().bits(), 0);
    assert_eq!(sys.clk_conf1().read().bits(), GATES);
    assert_eq!(sys.clk_conf1_force_on().read().bits(), GATES);
    assert_eq!(sys.wifi_bb_cfg().read().bits() & 2, 0);
    assert_eq!(
        [
            read(READY),
            read(RX_CTL),
            read(RX_BASE),
            read(RX_NEXT),
            read(RX_LAST),
            read(EVENTS)
        ],
        [0, 0, 0x800000, 0, 0, 0]
    );
}
pub(super) fn prepare(sys: &Sys, r: &mut Row) {
    stopped(sys);
    let rst = sys.modem_rst_conf();
    let pulse = r[88] == 24;
    r[202] = power();
    if pulse {
        rst.modify(|_, w| w.rst_wifibb().set_bit());
    }
    delay(4);
    r[203] = rst.read().bits();
    if pulse {
        rst.modify(|_, w| w.rst_wifibb().clear_bit());
    }
    delay(20);
    r[204] = power();
    stopped(sys);
    assert_eq!(r[203], u32::from(pulse) << 8);
}

// Fixed selections from the C6 RX statistics getters. The low half
// of 0x30c is the MPDU projection. Its high half is not a packet count.
const OFFSETS: [usize; 10] = [
    0x310, 0x314, 0x318, 0x31c, 0x324, 0x30c, 0x380, 0x358, 0x360, 0x35c,
];
pub(super) fn sample(sys: &Sys, r: &mut Row, tail: bool) {
    let s = usize::from(tail);
    assert_eq!(read(RX_CTL), 0);
    assert_eq!(sys.modem_rst_conf().read().bits(), 0);
    r[205 + s] = power();
    assert_eq!(r[205 + s], 10 * r[20]);
    r[207 + s] = sys.wifi_bb_cfg().read().bits() & 0x802;
    let mut control = (read(0x308) & 3) | ((read(0xc00) >> 16 & 1) << 2);
    for (j, offset) in OFFSETS.into_iter().enumerate() {
        let a = read(offset);
        let b = read(offset);
        if j == 2 {
            control |= ((a >> 16) & 1) << 3;
        }
        let mask = if j < 5 { 0x3ff } else { 0xffff };
        r[211 + 10 * s + j] = (a & mask) | ((b & mask) << 16);
    }
    r[209 + s] = control;
}
