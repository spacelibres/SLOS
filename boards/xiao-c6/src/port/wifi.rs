//! Exclusive C6 HP startup. Digital MAC clocks only. No TX, tuning or RF calibration.
mod rx;
use crate::now;
use core::sync::atomic::{Ordering::SeqCst, fence};

const MAC: usize = 0x600a_4000;
const READY: usize = 0xddc;
const EVENTS: usize = 0xc48;
const RX_CTL: usize = 0x080;
const RX_BASE: usize = 0x084;
const RX_NEXT: usize = 0x088;
const RX_LAST: usize = 0x08c;
const LAST_FULL: usize = 0xc70;
const GATES: u32 = 0x00f9_ffff;
fn read(off: usize) -> u32 {
    // SAFETY: fixed aligned offsets with MAC and APB clocks running.
    unsafe { core::ptr::without_provenance::<u32>(MAC + off).read_volatile() }
}
fn write(off: usize, v: u32) {
    // SAFETY: private controls only. Never use an address from USB.
    unsafe { core::ptr::without_provenance_mut::<u32>(MAC + off).write_volatile(v) }
    fence(SeqCst);
}
fn delay(us: u64) {
    let t = now();
    while now() - t < us {
        core::hint::spin_loop()
    }
}
fn pulse(sys: &esp32c6::modem_syscon::RegisterBlock) -> bool {
    let rst = sys.modem_rst_conf();
    let old = rst.read().bits();
    rst.modify(|_, w| w.rst_wifimac().set_bit());
    let held = rst.read().rst_wifimac().bit();
    delay(4);
    rst.modify(|_, w| w.rst_wifimac().clear_bit());
    delay(20);
    held && rst.read().bits() == old
}

type Sys = esp32c6::modem_syscon::RegisterBlock;
type Row = [u32; 20];
fn idle() -> bool {
    read(READY) == 0
        && read(RX_CTL) == 0x8000_0000
        && read(RX_BASE) == 0x800000
        && read(RX_NEXT) == 0
        && read(RX_LAST) == 0
        && read(LAST_FULL) == 0x40800000
        && read(EVENTS) == 0
}
fn run(sys: &Sys, bank: usize, r: &mut Row) {
    if !pulse(sys) || !idle() {
        return;
    }
    // RX defaults to enabled on reset. Stop before preparing or publishing memory.
    write(RX_CTL, 0);
    if read(RX_CTL) != 0 {
        return;
    }
    r[3] = 1;
    let chain = rx::Chain::prepare(bank);
    write(READY, 2);
    let t = now();
    while read(READY) & 1 == 0 && now() - t < 1000 {
        core::hint::spin_loop();
    }
    r[4] = read(READY);
    r[5] = (now() - t) as u32;
    if r[4] == 1 && read(RX_NEXT) == 0 && read(EVENTS) == 0 {
        let ptr = chain.address() & 0xfffff;
        write(RX_BASE, 0x800000 | ptr);
        r[6] = read(RX_BASE);
        delay(5);
        r[7] = read(RX_NEXT);
        if r[6] == 0x800000 | ptr && (r[7] == 0 || r[7] == ptr) {
            write(RX_CTL, 1);
            delay(10);
            if read(RX_CTL) == 0 {
                write(RX_CTL, 0x80000000);
            }
            delay(10);
            r[8] = read(RX_CTL);
            r[9] = read(RX_NEXT);
            if r[8] == 0x80000000 && r[9] == ptr {
                let start = now();
                while now() - start < 250_000 {
                    r[11] |= read(EVENTS);
                    if r[11] & (1 << 7) != 0 {
                        break;
                    }
                }
                r[10] = (now() - start) as u32;
                r[11] |= read(EVENTS);
                r[12] = read(RX_NEXT);
                r[13] = read(RX_LAST);
                r[14] = read(LAST_FULL);
            }
        }
    }
    // READY stays asserted after withdrawing the request. Reset MAC and
    // verify the empty descriptor registers before accessing the buffers.
    write(RX_CTL, 0);
    delay(10);
    if read(RX_CTL) == 0 {
        r[3] |= 2;
    }
    write(READY, 0);
    delay(10);
    if !pulse(sys) || !idle() {
        return;
    }
    write(RX_CTL, 0);
    if read(RX_CTL) != 0 {
        return;
    }
    r[15] = 1;
    r[16..19].copy_from_slice(&chain.retire());
}
pub fn start(mut feed: impl FnMut()) -> [Row; 2] {
    // SAFETY: exclusive startup before LP, ADC or timer initialization.
    let (sys, lp, pmu, hp) = unsafe {
        (
            &*esp32c6::MODEM_SYSCON::ptr(),
            &*esp32c6::MODEM_LPCON::ptr(),
            &*esp32c6::PMU::ptr(),
            &*esp32c6::HP_SYS::ptr(),
        )
    };
    let mut rows = [[0; 20]; 2];
    let clk = sys.clk_conf1();
    let force = sys.clk_conf1_force_on();
    let initial = clk.read().bits();
    let fo = force.read().bits();
    let map = sys.clk_conf_power_st().read().bits();
    let state = lp.clk_conf_power_st().read().bits();
    let pwr = lp.clk_conf().read().clk_wifipwr_en().bit();
    let reset = sys.modem_rst_conf().read().bits();
    let radio = pmu.rf_pwc().read().bits();
    let owner = hp.sram_usage_conf().read().bits();
    if initial != 0xf9fdff
        || fo != 0xf97dff
        || reset != 0
        || radio & 0x3000_0000 != 0
        || owner != 0
        || map & 0x4040_4000 != 0x4040_4000
        || state & 0x4004_0000 != 0x4004_0000
        || !pwr
        || lp.wifi_lp_clk_conf().read().bits() != 1
    {
        return rows;
    }
    for (i, r) in rows.iter_mut().enumerate() {
        r[0] = i as u32;
        // SAFETY: retain the existing FE and baseband gates. Add MAC
        // enable and force the corresponding digital gates for this run.
        unsafe {
            clk.modify(|_, w| w.bits(initial | GATES));
            force.modify(|_, w| w.bits(fo | GATES));
        }
        delay(20);
        r[1] = clk.read().bits();
        r[2] = force.read().bits();
        if r[1] == GATES && r[2] == GATES {
            run(sys, i, r);
        }
        // SAFETY: exact restoration of the two exclusively owned clock words.
        unsafe {
            force.modify(|_, w| w.bits(fo));
            clk.modify(|_, w| w.bits(initial));
        }
        r[19] = u32::from(
            clk.read().bits() == initial
                && force.read().bits() == fo
                && lp.clk_conf().read().clk_wifipwr_en().bit() == pwr
                && sys.modem_rst_conf().read().bits() == reset
                && pmu.rf_pwc().read().bits() == radio
                && hp.sram_usage_conf().read().bits() == owner,
        );
        if r[15] != 1 || r[18] != 0 || r[19] != 1 {
            break;
        }
        feed();
    }
    rows
}
