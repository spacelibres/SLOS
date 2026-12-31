//! S3 modem wrapper only. Register definitions and sequencing in PORT.md.
//! No PHY binary, analog register writes, calibration tones or packet engine.
use esp32s3::{apb_ctrl, rtc_cntl, timg0};
use slos_rt::{
    phy::{Bootstrap, Failure, trial},
    protection::{Fatal, Resource},
};

const COMMON: u32 = 0x0078_078f;
const RESET: u32 = 0x2a1f;
const XTAL: u32 = 40_000_000;
struct Port {
    apb: &'static apb_ctrl::RegisterBlock,
    rtc: &'static rtc_cntl::RegisterBlock,
    timer: &'static timg0::RegisterBlock,
    initial: u32,
    clocks: u32,
    reset: u32,
    cfg: u32,
    timeout: u32,
    active: u32,
    discard_first: bool,
}

impl Port {
    fn state(&self) -> u32 {
        let power = self.rtc.dig_pwc().read();
        let iso = self.rtc.dig_iso().read();
        let status = self.rtc.low_power_st().read();
        u32::from(power.wifi_force_pd().bit())
            | u32::from(iso.wifi_force_iso().bit()) << 1
            | u32::from(status.xpd_wifi().bit()) << 2
            | u32::from(status.wifi_iso().bit()) << 3
            | u32::from(power.wifi_force_pu().bit()) << 4
            | u32::from(iso.wifi_force_noiso().bit()) << 5
    }
    fn gates(&self, target: u32) -> bool {
        // SAFETY: only S3 common clock bits under exclusive startup ownership.
        self.apb
            .wifi_clk_en()
            .modify(|r, w| unsafe { w.bits((r.bits() & !COMMON) | (target & COMMON)) });
        self.apb.wifi_clk_en().read().bits() == target
    }
    fn resets(&self, target: u32) -> bool {
        // SAFETY: only the S3 power-up reset group. Preserve unrelated bits.
        self.apb
            .wifi_rst_en()
            .modify(|r, w| unsafe { w.bits((r.bits() & !RESET) | (target & RESET)) });
        self.apb.wifi_rst_en().read().bits() == target
    }
    fn cfg(&self) -> u32 {
        self.timer.rtccalicfg().read().bits() & !0x8000 // exclude RDY
    }
}
impl Bootstrap for Port {
    fn idle(&self) -> bool {
        self.initial == 11
            && self.reset & RESET == 0
            && self.cfg & 0x8000_1000 == 0
            && self.rtc.clk_conf().read().ana_clk_rtc_sel().bits() == 0
    }
    fn power(&mut self) -> bool {
        if self.initial == 11 {
            self.rtc
                .dig_pwc()
                .modify(|_, w| w.wifi_force_pd().clear_bit());
            esp_hal::delay::Delay::new().delay_micros(10);
        }
        self.state() == (self.initial & !1 | 4)
    }
    fn clock(&mut self) -> bool {
        self.gates(self.clocks | COMMON)
    }
    fn reset(&mut self) -> bool {
        // This is a dedicated, unused modem at boot. Reset loses modem state.
        self.resets(self.reset | RESET) && self.resets(self.reset)
    }
    fn de_isolate(&mut self) -> bool {
        if self.initial == 11 {
            self.rtc
                .dig_iso()
                .modify(|_, w| w.wifi_force_iso().clear_bit());
            esp_hal::delay::Delay::new().delay_micros(10);
        }
        self.active = self.state();
        self.active == 4
    }
    fn count(&mut self) -> Option<u32> {
        let t = self.timer;
        // SAFETY: TIMG0 calibration unit only. Slow RC, 1024 cycles, one shot.
        t.rtccalicfg2()
            .modify(|_, w| unsafe { w.rtc_cali_timeout_thres().bits(1_200_000) });
        t.rtccalicfg().modify(|_, w| unsafe {
            w.rtc_cali_clk_sel()
                .bits(0)
                .rtc_cali_max()
                .bits(1024)
                .rtc_cali_start()
                .set_bit()
        });
        let start = crate::now();
        let mut busy = false;
        let mut result = None;
        for _ in 0..500_000 {
            let elapsed = crate::now().wrapping_sub(start);
            if elapsed >= 20_000 || t.rtccalicfg2().read().rtc_cali_timeout().bit() {
                break;
            }
            if !t.rtccalicfg().read().rtc_cali_rdy().bit() {
                busy = true
            } else if busy && elapsed >= 4_000 {
                result = Some(t.rtccalicfg1().read().rtc_cali_value().bits());
                break;
            }
        }
        t.rtccalicfg().modify(|_, w| w.rtc_cali_start().clear_bit());
        if result.is_some() && core::mem::take(&mut self.discard_first) {
            return None; // Controlled loss after a complete hardware conversion.
        }
        result
    }
    fn restore(&mut self) -> bool {
        let t = self.timer;
        // SAFETY: saved writable controls, never start or cycle.
        t.rtccalicfg().modify(|_, w| unsafe { w.bits(self.cfg) });
        t.rtccalicfg2()
            .modify(|_, w| unsafe { w.rtc_cali_timeout_thres().bits(self.timeout) });
        let reset_ok = self.resets(self.reset);
        if self.initial == 11 {
            self.rtc
                .dig_iso()
                .modify(|_, w| w.wifi_force_iso().set_bit());
            esp_hal::delay::Delay::new().delay_micros(10);
            if self.rtc.low_power_st().read().wifi_iso().bit() {
                self.rtc
                    .dig_pwc()
                    .modify(|_, w| w.wifi_force_pd().set_bit());
                esp_hal::delay::Delay::new().delay_micros(10);
            }
        }
        let clocks_ok = self.gates(self.clocks);
        reset_ok
            && clocks_ok
            && self.state() == self.initial
            && self.cfg() == self.cfg
            && t.rtccalicfg2().read().rtc_cali_timeout_thres().bits() == self.timeout
    }
}

pub(crate) struct Report {
    pub(crate) phy: [u32; 10],
    #[cfg(feature = "dump-lab")]
    pub(crate) dump: [[u32; 11]; super::dump::ROWS],
}
pub(crate) fn run(
    #[cfg(feature = "ring-lab")] progress: &mut dyn FnMut(crate::port::Progress),
) -> Report {
    super::require(Resource::PhyBootstrap);
    // SAFETY: CPU0 only, before CPU1 jobs, no concurrent modem or calibration user.
    // TIMG0 watchdog remains armed and uses disjoint registers.
    let (apb, rtc, timer) = unsafe {
        (
            &*esp32s3::APB_CTRL::ptr(),
            &*esp32s3::RTC_CNTL::ptr(),
            &*esp32s3::TIMG0::ptr(),
        )
    };
    let mut p = Port {
        apb,
        rtc,
        timer,
        initial: 0,
        active: 0,
        discard_first: true,
        clocks: apb.wifi_clk_en().read().bits(),
        reset: apb.wifi_rst_en().read().bits(),
        cfg: 0,
        timeout: timer.rtccalicfg2().read().rtc_cali_timeout_thres().bits(),
    };
    p.initial = p.state();
    p.cfg = p.cfg();
    // A rejected measurement must return to the saved state before retry.
    let rejected = trial(&mut p, XTAL);
    if rejected == Err(Failure::Restore) {
        crate::stop(Fatal::Integrity);
    }
    let injected = rejected == Err(Failure::Counter) && !p.discard_first && p.state() == p.initial;
    #[cfg(feature = "dump-lab")]
    let mut dump = [[0; 11]; super::dump::ROWS];
    let result = if injected {
        p.active = 0;
        slos_rt::phy::trial_with(&mut p, XTAL, || {
            #[cfg(feature = "dump-lab")]
            {
                dump = super::dump::observe(
                    true,
                    #[cfg(feature = "ring-lab")]
                    progress,
                );
            }
        })
        .map(|(reading, ())| reading)
    } else {
        Err(rejected.err().unwrap_or(Failure::Counter))
    };
    #[cfg(feature = "rx-lab")]
    // Distinguish passive settling from a fresh, fully restored power/reset cycle.
    // This second trial cannot issue receiver commands or publish partial evidence.
    if result.is_ok() && dump[5][9..] == [1, 1] {
        match slos_rt::phy::trial_with(&mut p, XTAL, || {
            let check = super::dump::observe(
                false,
                #[cfg(feature = "ring-lab")]
                progress,
            );
            if check[..3]
                .iter()
                .zip([3, 15, 463])
                .all(|(r, flags)| matches!(r,[2,f,65536,1,62..=74,1024,0,0,0,1,0] if *f==flags))
            {
                check[2]
            } else {
                [0; 11]
            }
        }) {
            Ok((_, row)) => dump[5 + 28] = row,
            Err(Failure::Restore) => crate::stop(Fatal::Integrity),
            Err(_) => {}
        }
    }
    let (code, edges, hz) = match result {
        Ok(r) => (0, r.edges, r.slow_hz),
        Err(Failure::Restore) => crate::stop(Fatal::Integrity),
        Err(e) => (e as u32, [0; 3], 0),
    };
    Report {
        #[cfg(feature = "dump-lab")]
        dump,
        phy: [
            code,
            u32::from(injected),
            p.initial,
            p.clocks & COMMON,
            p.active,
            p.state(),
            edges[0],
            edges[1],
            edges[2],
            hz,
        ],
    }
}
