//! Fixed S3 receive-only startup test. See PORT.md for register provenance.
//! No ROM PHY calls, packet engine, LO programming, or host-directed MMIO.
#[cfg(feature = "rx-lab")]
use super::{MID, measure};
use super::{SLOW, complete, snapshot};
use crate::stop;
use slos_rt::protection::Fatal;
#[cfg(feature = "rx-lab")]
use slos_rt::window::Moments;

#[cfg(feature = "rx-lab")]
mod dc;
#[cfg(feature = "rx-lab")]
mod gain;
#[cfg(feature = "ring-lab")]
pub(crate) mod ring;
const CLOCK: usize = 0x6000_6110;
const BUS: usize = 0x6000_6104;
const ROUTE: usize = 0x6000_610c;
const AUTO: u32 = 1 << 27;
const RX: u32 = 3 << 14;
const TX: u32 = 3 << 16;
const FRONT: u32 = 1 << 24;
// Bit 30 can assert during direct PBUS ownership. Never echo it back.
const PBUS_STATUS: u32 = 1 << 30;
const BUSY: u32 = 1 << 31;
const FIELD: u32 = 0x1fffe;
const SUPPLY: u32 = 1 << 28;
const TX_SUPPLY: u32 = 1 << 27;

// The selector's low nibble is the PBUS device, the high part the register.
// Only the four DC offset and three receiver controls are addressable.
const SELECTORS: [u32; 7] = [0x8008, 0x800c, 0x10008, 0x1000c, 0x8000, 0x8004, 0x10004];
const SETTINGS: [u32; 7] = [256, 256, 256, 256, 388, 393, 1];
#[cfg(feature = "rx-lab")]
type Rows = [[u32; 11]; slos_gp::RX_KEYS.len()];
fn read(addr: usize) -> u32 {
    // SAFETY: only the S3 port calls this with aligned constant addresses.
    unsafe { core::ptr::read_volatile(core::ptr::without_provenance(addr)) }
}
fn write(addr: usize, value: u32) {
    // SAFETY: startup on CPU0 owns the powered wrapper with DMA idle and CPU1 excluded from FE controls.
    // Only the fixed FE control registers below are written.
    unsafe { core::ptr::write_volatile(core::ptr::without_provenance_mut(addr), value) }
}
fn delay(us: u32) {
    esp_hal::delay::Delay::new().delay_micros(us)
}
fn tx_idle() -> bool {
    read(CLOCK) & (TX | BUSY) == 0
        && read(0x6000_6120) & 511 == 0
        && read(0x6000_6124) & 511 == 0
        && read(0x6000_8034) & TX_SUPPLY == 0
}
fn values() -> [u32; 7] {
    let a = read(0x6000_6118);
    let b = read(0x6000_611c);
    let c = read(0x6000_6120);
    [
        b >> 9 & 511,
        c >> 18 & 511,
        b & 511,
        c >> 9 & 511,
        a >> 9 & 511,
        a & 511,
        b >> 18 & 511,
    ]
}
fn command(index: usize, expected: u32) -> bool {
    // Fixed offset envelope and a separate allowlist for the RX gain word.
    if index >= SETTINGS.len()
        || (expected != 0
            && expected != SETTINGS[index]
            && (index >= 4 || !(240..=272).contains(&expected))
            && !(cfg!(feature = "rx-lab") && index == 6 && expected == 33))
    {
        return false;
    }
    if !tx_idle() || read(BUS) & 3 != 1 {
        return false;
    }
    let cmd = (read(BUS) & !FIELD) | SELECTORS[index] | (expected << 6);
    write(BUS, cmd | 2);
    let mut idle = false;
    for _ in 0..4096 {
        if read(CLOCK) & BUSY == 0 {
            idle = true;
            break;
        }
    }
    write(BUS, cmd);
    delay(10);
    idle && read(BUS) == cmd && tx_idle() && values()[index] == expected
}

struct Saved {
    clk: u32,
    bus: u32,
    route: u32,
    power: u32,
}
impl Saved {
    fn capture() -> Option<Self> {
        let s = Self {
            clk: read(CLOCK),
            bus: read(BUS),
            route: read(ROUTE),
            power: read(0x6000_8034),
        };
        (s.clk == 0x50
            && s.bus == 0x5ffe_0000
            && s.route == 0x7fff_9fff
            && s.power & SUPPLY == 0
            && read(0x6002_600c) & 2 == 0
            && tx_idle()
            && values() == [0; 7])
            .then_some(s)
    }
    fn clock(&self, mask: u32) -> bool {
        if !tx_idle() {
            return false;
        }
        write(CLOCK, self.clk | mask);
        delay(25);
        read(CLOCK) & !PBUS_STATUS == self.clk | mask && tx_idle()
    }
    fn verify(&self) -> bool {
        read(CLOCK) == self.clk
            && read(BUS) == self.bus
            && read(ROUTE) == self.route
            && read(0x6000_8034) == self.power
            && values() == [0; 7]
            && tx_idle()
    }
}

const CLEAR: [usize; 7] = [4, 5, 6, 0, 1, 2, 3];
fn reset(writes: usize) -> bool {
    let mut ok = true;
    for index in CLEAR {
        if index < writes {
            ok &= command(index, 0);
        }
    }
    ok && values() == [0; 7]
}

fn prepare(s: &Saved, clock_row: &mut [u32; 11]) -> bool {
    if !s.clock(RX) {
        return false;
    }
    *clock_row = snapshot(SLOW);
    if !complete(clock_row) || !tx_idle() {
        return false;
    }
    // SAFETY: only RFRX_PBUS_PU. Never set TXRF_I2C_PU.
    unsafe { &*esp32s3::RTC_CNTL::ptr() }
        .ana_conf()
        .modify(|_, w| w.rfrx_pbus_pu().set_bit());
    delay(25);
    if read(0x6000_8034) != s.power | SUPPLY {
        return false;
    }
    write(ROUTE, s.route & !AUTO);
    write(BUS, s.bus | 1);
    read(ROUTE) == s.route & !AUTO && read(BUS) == s.bus | 1
}
#[cfg(feature = "rx-lab")]
fn observe(s: &Saved, rows: &mut Rows, writes: &mut usize) -> bool {
    if !prepare(s, &mut rows[2]) {
        return false;
    }
    let mut stats = Moments::default();
    let mut changes = [0; 2];
    for (index, row) in rows.iter_mut().enumerate().take(11).skip(3) {
        let enabled = !matches!(index, 3 | 5);
        // PBUS shadows alone can report success without an active path.
        // Hold bit 24 high across both active runs and their zero-control interval.
        let mask = if index == 3 { RX } else { RX | FRONT };
        if matches!(index, 4 | 5) {
            if !reset(*writes) {
                return false;
            }
            *writes = 0;
        }
        if matches!(index, 3 | 4 | 6) {
            if !s.clock(mask) {
                return false;
            }
            for (n, setting) in SETTINGS.into_iter().enumerate() {
                *writes = n + 1;
                if !command(n, setting) {
                    return false;
                }
            }
            // A midpoint written while RX is off may only update the shadow.
            if enabled && !gain::center() {
                return false;
            }
        }
        let expected = if index == 5 { [0; 7] } else { SETTINGS };
        delay(3000);
        if !tx_idle() || values() != expected || read(CLOCK) & !PBUS_STATUS != s.clk | mask {
            return false;
        }
        let rate = match index {
            9 => MID,
            10 => 0,
            _ => SLOW,
        };
        let collect = enabled && rate == SLOW;
        *row = measure(rate, collect.then_some(&mut stats));
        if !complete(row) || !tx_idle() || values() != expected {
            return false;
        }
        if collect {
            changes[0] += row[6];
            changes[1] += row[7];
        }
    }
    let Some([[il, ih, is, ii], [ql, qh, qs, qq]]) = stats.finish() else {
        return false;
    };
    rows[12] = [4096, il, ih, is, ii, ql, qh, qs, qq, changes[0], changes[1]];
    let [_, _, _, _, a, b, c] = values();
    rows[0] = [
        1,
        s.clk,
        s.clk | RX,
        s.clk | RX | FRONT,
        *writes as u32,
        a,
        b,
        c,
        SETTINGS[0],
        0,
        0,
    ];
    dc::run(s, rows) && gain::run(s, rows)
}
fn restore(s: &Saved, writes: usize) {
    // Return receiver controls to zero before disabling the command path.
    let mut ok = reset(writes);
    write(BUS, s.bus);
    write(ROUTE, s.route);
    // SAFETY: initial power bit was checked clear.
    unsafe { &*esp32s3::RTC_CNTL::ptr() }
        .ana_conf()
        .modify(|_, w| w.rfrx_pbus_pu().clear_bit());
    ok &= s.clock(0);
    if !ok || !s.verify() {
        stop(Fatal::Integrity)
    }
}
#[cfg(feature = "rx-lab")]
pub(super) fn run() -> Rows {
    let mut rows = [[0; 11]; slos_gp::RX_KEYS.len()];
    let Some(s) = Saved::capture() else {
        return rows;
    };
    rows[1] = snapshot(SLOW);
    if !complete(&rows[1]) || !s.verify() {
        return rows;
    }
    let mut writes = 0;
    let success = observe(&s, &mut rows, &mut writes);
    restore(&s, writes);
    rows[11] = snapshot(SLOW);
    delay(10000);
    rows[27] = snapshot(SLOW);
    if !s.verify() {
        stop(Fatal::Integrity)
    }
    rows[0][9] = u32::from(success);
    rows[0][10] = u32::from(complete(&rows[11]) && complete(&rows[27]));
    rows
}
