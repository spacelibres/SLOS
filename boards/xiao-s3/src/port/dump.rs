//! Dedicated S3 only. Fixed snapshots, with a separate bounded ring experiment.
//! Empirical S3 dump register interface from ESPARGOS/esp-sdr, see PORT.md.
use crate::{now, stop};
use core::ptr::{read_volatile, write_volatile};
use slos_rt::{
    protection::{Fatal, Resource},
    window::Window,
};
#[cfg(any(feature = "rx-lab", feature = "ring-lab"))]
mod rx;
#[cfg(feature = "ring-lab")]
pub(crate) use rx::ring::{resume_jobs, worker};
#[cfg(all(feature = "ring-lab", not(feature = "rx-lab")))]
pub(super) const ROWS: usize = 5 + slos_gp::RING_KEYS.len();
#[cfg(feature = "rx-lab")]
pub(super) const ROWS: usize = 5 + slos_gp::RX_KEYS.len();
#[cfg(not(any(feature = "rx-lab", feature = "ring-lab")))]
pub(super) const ROWS: usize = 5;

const COUNT: usize = 1024;
const LONG: usize = 4096;
const TAIL: usize = 16;
const MARK: u32 = 0xd96a_99c3;
const DONE: u32 = 1 << 18;
const TRIGGER: u32 = 1 << 19;
const CTRL: *mut u32 = core::ptr::without_provenance_mut(0x6003_3d5c);
const LANES: *mut u32 = core::ptr::without_provenance_mut(0x6003_3d90);
const SELECT: u32 = (1 << 6) | (2 << 12) | (3 << 18);
const SLOW: u32 = 1 << 16;
const MID: u32 = 1 << 15;
unsafe extern "C" {
    static mut _dump_start: [u32; LONG + TAIL];
}

pub(super) fn observe(
    full: bool,
    #[cfg(feature = "ring-lab")] progress: &mut dyn FnMut(crate::port::Progress),
) -> [[u32; 11]; ROWS] {
    super::require(Resource::PhyBootstrap);
    // SAFETY: dedicated startup. Only the Wi-Fi register clock and two analog
    // control bus power gates, then AGC, DC and PBUS memory. Only rx-lab and ring-lab issue fixed PBUS commands. No TXRF gate.
    let (rtc, apb) = unsafe { (&*esp32s3::RTC_CNTL::ptr(), &*esp32s3::APB_CTRL::ptr()) };
    let a = rtc.ana_conf().read();
    let gates = apb.wifi_clk_en();
    let old = gates.read().bits();
    const WIFI: u32 = 1 << 6;
    let mut shots = [[0; 11]; ROWS];
    if a.txrf_i2c_pu().bit() || a.ckgen_i2c_pu().bit() || a.pll_i2c_pu().bit() || old & WIFI != 0 {
        return shots;
    }
    // SAFETY: S3 Wi-Fi gate, preserve all other clocks.
    gates.modify(|r, w| unsafe { w.bits(r.bits() | WIFI) });
    if gates.read().bits() == (old | WIFI) {
        shots[0] = snapshot(SLOW);
    }
    if !complete(&shots[0]) {
        // SAFETY: undo only the Wi-Fi clock bit set above.
        gates.modify(|r, w| unsafe { w.bits(r.bits() & !WIFI) });
        if gates.read().bits() != old {
            stop(Fatal::Integrity)
        }
        return shots;
    }
    rtc.ana_conf()
        .modify(|_, w| w.ckgen_i2c_pu().set_bit().pll_i2c_pu().set_bit());
    esp_hal::delay::Delay::new().delay_micros(10);
    let now = rtc.ana_conf().read();
    if gates.read().bits() == (old | WIFI)
        && now.ckgen_i2c_pu().bit()
        && now.pll_i2c_pu().bit()
        && now.txrf_i2c_pu().bit() == a.txrf_i2c_pu().bit()
    {
        shots[1] = snapshot(SLOW);
        if complete(&shots[1]) {
            let mem = apb.front_end_mem_pd();
            let saved = mem.read();
            if !saved.agc_mem_force_pd().bit()
                && !saved.dc_mem_force_pd().bit()
                && !saved.pbus_mem_force_pd().bit()
            {
                mem.modify(|_, w| {
                    w.agc_mem_force_pu()
                        .set_bit()
                        .dc_mem_force_pu()
                        .set_bit()
                        .pbus_mem_force_pu()
                        .set_bit()
                });
                let on = mem.read();
                if on.agc_mem_force_pu().bit()
                    && on.dc_mem_force_pu().bit()
                    && on.pbus_mem_force_pu().bit()
                {
                    // A post-power-cycle check only needs the slow baseline.
                    let end = if full { 5 } else { 3 };
                    for (dst, rate) in shots[2..end].iter_mut().zip([SLOW, MID, 0]) {
                        *dst = snapshot(rate);
                        if !complete(dst) {
                            break;
                        }
                    }
                }
                #[cfg(feature = "rx-lab")]
                if full && shots[..5].iter().all(complete) {
                    shots[5..].copy_from_slice(&rx::run());
                }
                #[cfg(feature = "ring-lab")]
                if full && shots[..5].iter().all(complete) {
                    shots[5..].copy_from_slice(&rx::ring::run(progress));
                }
                mem.modify(|_, w| {
                    w.agc_mem_force_pu()
                        .bit(saved.agc_mem_force_pu().bit())
                        .dc_mem_force_pu()
                        .bit(saved.dc_mem_force_pu().bit())
                        .pbus_mem_force_pu()
                        .bit(saved.pbus_mem_force_pu().bit())
                });
                if mem.read().bits() != saved.bits() {
                    stop(Fatal::Integrity)
                }
            }
        }
    }
    rtc.ana_conf().modify(|_, w| {
        w.ckgen_i2c_pu()
            .bit(a.ckgen_i2c_pu().bit())
            .pll_i2c_pu()
            .bit(a.pll_i2c_pu().bit())
    });
    // SAFETY: restore just the gate owned above.
    gates.modify(|r, w| unsafe { w.bits((r.bits() & !WIFI) | (old & WIFI)) });
    if gates.read().bits() != old || rtc.ana_conf().read().bits() != a.bits() {
        stop(Fatal::Integrity)
    }
    shots
}
fn complete(s: &[u32; 11]) -> bool {
    s[0] == 2 && s[3] == 1 && s[5] == COUNT as u32 && s[9] == 1
}

fn snapshot(rate: u32) -> [u32; 11] {
    measure(rate, None)
}
fn measure(rate: u32, moments: Option<&mut slos_rt::window::Moments>) -> [u32; 11] {
    capture(rate, COUNT, moments)
}
fn capture(rate: u32, count: usize, moments: Option<&mut slos_rt::window::Moments>) -> [u32; 11] {
    timed(rate, count, moments, &mut [0; 2])
}
fn timed(
    rate: u32,
    count: usize,
    mut moments: Option<&mut slos_rt::window::Moments>,
    times: &mut [u64; 2],
) -> [u32; 11] {
    if !matches!((count, rate), (COUNT, SLOW | MID | 0) | (LONG, SLOW)) {
        return [0; 11];
    }
    let command = (1 << 31) | rate | count as u32;
    super::require(Resource::PhyBootstrap);
    // SAFETY: exclusive startup transaction, modem wrapper already up, CPU1
    // cannot access this bank and DMA has not started. Never use the analog flags as RF lock.
    let (bus, ana, rtc, apb, fe) = unsafe {
        (
            &*esp32s3::SENSITIVE::ptr(),
            &*esp32s3::I2C_ANA_MST::ptr(),
            &*esp32s3::RTC_CNTL::ptr(),
            &*esp32s3::APB_CTRL::ptr(),
            &*esp32s3::FE::ptr(),
        )
    };
    let a = rtc.ana_conf().read();
    let iq = fe.gen_ctrl().read();
    let mem = apb.front_end_mem_pd().read();
    let flags = u32::from(apb.wifi_clk_en().read().i2c_clk_en().bit())
        | u32::from(ana.ana_conf0().read().bbpll_cal_done().bit()) << 1
        | u32::from(a.ckgen_i2c_pu().bit()) << 2
        | u32::from(a.pll_i2c_pu().bit()) << 3
        | u32::from(iq.iq_est_force_pd().bit()) << 4
        | u32::from(iq.iq_est_force_pu().bit()) << 5
        | u32::from(mem.agc_mem_force_pu().bit()) << 6
        | u32::from(mem.dc_mem_force_pu().bit()) << 7
        | u32::from(mem.pbus_mem_force_pu().bit()) << 8;
    let reg = bus.internal_sram_usage_3();
    let saved = reg.read().bits();
    let ptr = (&raw mut _dump_start).cast::<u32>();
    // SAFETY: aligned fixed S3 MMIO. Control must be idle and bank CPU-owned.
    let (ctrl, lanes) = unsafe { (read_volatile(CTRL), read_volatile(LANES)) };
    if saved & 15 != 0 || ctrl & !DONE != 0 || ptr.addr() != 0x3fcd_0000 {
        return [1, flags, ctrl, 0, 0, 0, 0, 0, 0, 0, 0];
    }
    // SAFETY: private linker-reserved window. Access it only with CPU ownership.
    // No reference survives a hand-off. Disable the engine before returning the bank.
    unsafe {
        for i in 0..count + TAIL {
            write_volatile(ptr.add(i), MARK)
        }
        if (0..count + TAIL).any(|i| read_volatile(ptr.add(i)) != MARK) {
            stop(Fatal::Integrity)
        }
        write_volatile(CTRL, 0);
        write_volatile(LANES, SELECT);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        reg.modify(|_, w| w.internal_sram_mac_dump_usage().bits(4));
        let owner = reg.read().bits();
        let routing = read_volatile(LANES);
        let armed = owner == (saved | 4) && routing == SELECT && read_volatile(CTRL) & DONE == 0;
        let start = now();
        let mut done = false;
        if armed {
            write_volatile(CTRL, command);
            if read_volatile(CTRL) == command {
                write_volatile(CTRL, command | TRIGGER);
                write_volatile(CTRL, command);
                for _ in 0..500_000 {
                    if now().wrapping_sub(start) >= 20_000 {
                        break;
                    }
                    if read_volatile(CTRL) & DONE != 0 {
                        done = true;
                        break;
                    }
                }
            }
        }
        let end = now();
        *times = [start, end];
        let elapsed = end.wrapping_sub(start) as u32;
        write_volatile(CTRL, 0);
        if read_volatile(CTRL) & ((1 << 31) | TRIGGER) != 0 {
            stop(Fatal::Integrity)
        }
        reg.modify(|_, w| w.internal_sram_mac_dump_usage().bits(0));
        write_volatile(LANES, lanes);
        write_volatile(CTRL, 0);
        if reg.read().bits() != saved
            || read_volatile(LANES) != lanes
            || (read_volatile(CTRL) ^ ctrl) & !DONE != 0
        {
            stop(Fatal::Integrity)
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        let mut window = Window::default();
        for i in 0..count {
            let bits = read_volatile(ptr.add(i));
            if bits != MARK
                && let Some(m) = moments.as_mut()
            {
                m.push(bits);
            }
            window.push(
                (bits != MARK).then(|| {
                    (
                        slos_rt::window::signed10(bits),
                        slos_rt::window::signed10(bits >> 10),
                    )
                }),
                -512,
                511,
            );
        }
        let guard = (count..count + TAIL).all(|i| read_volatile(ptr.add(i)) == MARK);
        for i in 0..count + TAIL {
            write_volatile(ptr.add(i), 0)
        }
        if !guard || (0..count + TAIL).any(|i| read_volatile(ptr.add(i)) != 0) {
            stop(Fatal::Integrity)
        }
        [
            if armed { 2 } else { 0x100 | (owner & 15) },
            flags,
            if armed { rate } else { routing },
            u32::from(done),
            elapsed,
            window.written,
            window.changes[0],
            window.changes[1],
            window.rails,
            u32::from(guard),
            window.nonzero,
        ]
    }
}
