//! LP owns reply and acknowledgement. HP owns input and request.
//! No HP stack or peripheral access from the LP worker.
use core::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};
use esp_hal::{
    lp_core::{LpCore, LpCoreClockSource, LpCoreWakeupSource},
    peripherals::LP_CORE,
};

#[cfg(feature = "handoff-lab")]
mod relay;
const BASE: usize = 0x5000_3000;
#[repr(C)]
struct Mail {
    request: AtomicU32,
    sample: AtomicU32,
    reply: AtomicU32,
    ack: AtomicU32,
    boot: AtomicU32,
}
const READY: u32 = 0x534c_4f53;
#[inline(always)]
fn mail() -> &'static Mail {
    // SAFETY: fixed, aligned and exclusively reserved LP RAM after LpCore::new.
    unsafe { &*core::ptr::without_provenance::<Mail>(BASE) }
}

// The LP ROM enters at offset 0x80 without a Rust stack. Nothing else runs
// on LP. Its stack grows down from the start of the mailbox.
#[unsafe(export_name = "slos_lp_entry")]
#[unsafe(naked)]
#[unsafe(link_section = ".lp.boot")]
unsafe extern "C" fn reset() -> ! {
    core::arch::naked_asm!("li sp, 0x50003000","j {}",sym worker);
}
#[inline(always)]
fn fold(state: u32, seq: u32, adc: u32) -> u32 {
    state.rotate_left(7).wrapping_add(seq) ^ adc.wrapping_mul(0x10001)
}
#[unsafe(link_section = ".lp.worker")]
unsafe extern "C" fn worker() -> ! {
    let m = mail();
    let mut prev = 0u32;
    let mut state = READY;
    m.boot.store(READY, Release);
    #[cfg(feature = "handoff-lab")]
    relay::consume();
    loop {
        let seq = m.request.load(Acquire);
        if seq == prev {
            continue;
        }
        #[cfg(feature = "stall-lab")]
        if seq == 4000 {
            loop {
                core::hint::spin_loop()
            }
        }
        let adc = m.sample.load(Relaxed);
        if seq != prev.wrapping_add(1) || adc > 4095 {
            m.boot.store(1, Release);
            loop {
                core::hint::spin_loop()
            }
        }
        state = fold(state, seq, adc);
        m.reply.store(state, Relaxed);
        prev = seq;
        m.ack.store(seq, Release);
    }
}

pub struct Peer {
    _core: LpCore<'static>,
    sequence: u32,
    state: u32,
}
impl Peer {
    pub fn start(cpu: LP_CORE<'static>) -> Self {
        let mut core = LpCore::new_with_clock(cpu, LpCoreClockSource::XtalD2Clk);
        unsafe extern "C" {
            static _lp_image: u8;
            static _lp_size: u8;
        }
        // SAFETY: linker checks disjoint SRAM ranges and LP length, core stopped.
        unsafe {
            let n = core::ptr::addr_of!(_lp_size).addr();
            let src = core::ptr::addr_of!(_lp_image);
            let dst = core::ptr::without_provenance_mut::<u8>(0x5000_0080);
            core::ptr::copy_nonoverlapping(src, dst, n);
            for i in 0..n {
                assert_eq!(src.add(i).read_volatile(), dst.add(i).read_volatile());
            }
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        core.run(LpCoreWakeupSource::HpCpu);
        let at = crate::now();
        while mail().boot.load(Acquire) != READY {
            assert!(crate::now() - at < 100_000, "LP startup");
        }
        Self {
            _core: core,
            sequence: 0,
            state: READY,
        }
    }
    pub fn audit(&mut self, adc: u16, start: u64) -> Option<u16> {
        let m = mail();
        let seq = self.sequence.wrapping_add(1);
        m.sample.store(u32::from(adc), Relaxed);
        m.request.store(seq, Release);
        while m.ack.load(Acquire) != seq {
            if crate::now() - start >= 700 {
                return None;
            }
        }
        let expected = fold(self.state, seq, u32::from(adc));
        if m.reply.load(Relaxed) != expected
            || m.boot.load(Acquire) != READY
            || crate::now() - start >= 700
        {
            return None;
        }
        self.state = expected;
        self.sequence = seq;
        Some(adc)
    }
    pub fn count(&self) -> u32 {
        self.sequence
    }
    pub fn digest(&self) -> u32 {
        self.state
    }
}

/// The ROM downloader left SARADC_REG_RST_EN set in the RAM boot path.
/// This must happen before the HAL configures the ADC controller.
pub fn prepare_adc() {
    // SAFETY: unique HP initialization, before timer start or ADC creation.
    let conf = unsafe { &*esp32c6::PCR::ptr() }.saradc_conf();
    conf.modify(|_, w| w.saradc_reg_rst_en().clear_bit());
    assert!(conf.read().saradc_reg_rst_en().bit_is_clear());
}
#[cfg(feature = "dump-lab")]
pub mod dump;

#[cfg(feature = "wifi-lab")]
pub mod wifi;

#[cfg(any(feature = "phy-lab", feature = "bus-lab"))]
mod rx_bus;
#[cfg(feature = "rfsel6-lab")]
pub(super) fn stop_diagnostic(message: [u8; 13]) {
    // SAFETY: terminal panic on the HP core. Bounded, best effort
    // USB diagnostic, no shared RAM access or watchdog feeding.
    unsafe {
        let usb = &*esp32c6::USB_DEVICE::ptr();
        for b in message {
            usb.ep1().write(|w| w.rdwr_byte().bits(b));
        }
        usb.ep1_conf().modify(|_, w| w.wr_done().set_bit());
    }
}
