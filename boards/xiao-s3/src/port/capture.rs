//! XIAO S3 ADC1 channel 0 -> GDMA input 1. Fixed internal SRAM only.
use crate::{now, stop};
use core::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Relaxed, Release, SeqCst},
    fence,
};
use esp_hal::{peripherals::DMA_CH1, system::Cpu};
use slos_rt::protection::{Resource, Role};

// This fixed service runs only on the CPU1 boot stack with both task banks closed.
fn require_input() {
    if Cpu::current() != Cpu::AppCpu
        || super::pms::active() != Role::Idle
        || !Role::Capture.permits(Resource::AdcDma)
    {
        stop(Fatal::Authority)
    }
}
use slos_rt::{hal::contained, protection::Fatal};
const WORDS: usize = 40;
const SIZE: u32 = WORDS as u32 * 4;
const HALF: u32 = SIZE / 2;
const OWN: u32 = 1 << 31;
const EOF: u32 = 1 << 30;
#[repr(C, align(16))]
struct Storage {
    desc: [[u32; 3]; 4],
    data: [[u32; WORDS]; 2],
}
static mut RING: Storage = Storage {
    desc: [[0; 3]; 4],
    data: [[0; WORDS]; 2],
};
static BANKS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static SEQ: AtomicU32 = AtomicU32::new(0);
static BLOCKS: AtomicU32 = AtomicU32::new(0);
static DT: AtomicU32 = AtomicU32::new(0);
static PEAK: AtomicU32 = AtomicU32::new(0);
static MIN: AtomicU32 = AtomicU32::new(4095);
static MAX: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU32 = AtomicU32::new(u32::MAX);

pub(crate) struct Ring {
    _channel: DMA_CH1<'static>,
    next: usize,
    count: u32,
    first: u64,
    last: u64,
}
pub(crate) fn latest() -> Option<u16> {
    u16::try_from(LAST.swap(u32::MAX, Acquire)).ok()
}
pub(crate) fn stats() -> Option<[u32; 7]> {
    for _ in 0..64 {
        let seq = SEQ.load(SeqCst);
        if seq & 1 != 0 {
            continue;
        }
        let result =
            [&BLOCKS, &BANKS[0], &BANKS[1], &DT, &PEAK, &MIN, &MAX].map(|n| n.load(SeqCst));
        if SEQ.load(SeqCst) == seq {
            return Some(result);
        }
    }
    // A preempted writer is not a peripheral fault. Let the caller retry.
    None
}
fn desc(i: usize) -> *mut u32 {
    // SAFETY: private cursor alternates between four descriptors, two per buffer.
    unsafe { (&raw mut RING.desc[i]).cast() }
}
fn data(i: usize) -> *mut u32 {
    // SAFETY: each bank contains one fixed WORDS-element array.
    unsafe { (&raw mut RING.data[i]).cast() }
}
pub(crate) fn start(dma: DMA_CH1<'static>) -> Ring {
    require_input();
    let origin = (&raw mut RING).addr();
    assert!(contained(
        super::pms::common(),
        super::pms::common_end(),
        origin,
        size_of::<Storage>()
    ));
    // SAFETY: the application transfers DMA_CH1 once. ADC1 and GPIO1 were
    // powered and configured on this core by esp-hal. No oneshot access in
    // this build. CPU 0 uses only CH0. Interrupts do not touch these registers.
    unsafe {
        let sys = &*esp32s3::SYSTEM::ptr();
        sys.perip_clk_en0()
            .modify(|_, w| w.apb_saradc_clk_en().set_bit());
        sys.perip_rst_en0()
            .modify(|_, w| w.apb_saradc_rst().clear_bit());
        let adc = &*esp32s3::APB_SARADC::ptr();
        let sens = &*esp32s3::SENS::ptr();
        sens.sar_meas1_mux()
            .modify(|_, w| w.sar1_dig_force().set_bit());
        adc.ctrl2().modify(|_, w| {
            w.timer_en()
                .clear_bit()
                .timer_sel()
                .set_bit()
                .timer_target()
                .bits(50)
                .meas_num_limit()
                .clear_bit()
                .sar1_inv()
                .clear_bit()
        });
        adc.clkm_conf().modify(|_, w| {
            w.clk_sel()
                .bits(2)
                .clk_en()
                .set_bit()
                .clkm_div_num()
                .bits(15)
                .clkm_div_a()
                .bits(0)
                .clkm_div_b()
                .bits(1)
        });
        adc.fsm_wait().modify(|_, w| {
            w.xpd_wait()
                .bits(5)
                .rstb_wait()
                .bits(8)
                .standby_wait()
                .bits(100)
        });
        adc.ctrl().modify(|_, w| {
            w.work_mode()
                .bits(0)
                .sar_sel()
                .clear_bit()
                .sar_clk_gated()
                .set_bit()
                .sar_clk_div()
                .bits(1)
                .sar1_patt_len()
                .bits(0)
                .sar1_patt_p_clear()
                .set_bit()
        });
        adc.ctrl().modify(|_, w| w.sar1_patt_p_clear().clear_bit());
        adc.sar1_patt_tab1()
            .write(|w| w.sar1_patt_tab1().bits(3 << 18));
        adc.dma_conf()
            .modify(|_, w| w.adc_trans().clear_bit().adc_reset_fsm().set_bit());
        adc.dma_conf().modify(|_, w| {
            w.adc_eof_num()
                .bits(WORDS as u16)
                .adc_reset_fsm()
                .clear_bit()
        });
        let ch = (&*esp32s3::DMA::ptr()).ch(1);
        ch.in_conf0().write(|w| w.in_rst().set_bit());
        ch.in_conf0().write(|w| w.in_rst().clear_bit());
        ch.in_conf1().modify(|_, w| w.in_check_owner().set_bit());
        ch.in_peri_sel().write(|w| w.peri_in_sel().bits(8));
        ch.in_int().clr().write(|w| w.bits(0x3ff));
        for i in 0..4 {
            let d = desc(i);
            d.add(1)
                .write_volatile(data(i / 2).add(i % 2 * (WORDS / 2)).addr() as u32);
            d.add(2).write_volatile(desc((i + 1) % 4).addr() as u32);
            d.write_volatile(OWN | HALF);
        }
        fence(SeqCst);
        ch.in_link().write(|w| {
            w.inlink_addr()
                .bits(desc(0).addr() as u32 & 0xfffff)
                .inlink_start()
                .set_bit()
        });
        adc.dma_conf().modify(|_, w| w.adc_trans().set_bit());
        adc.ctrl2().modify(|_, w| w.timer_en().set_bit());
    }
    Ring {
        _channel: dma,
        next: 0,
        count: 0,
        first: 0,
        last: now(),
    }
}
impl Ring {
    pub(crate) fn poll(&mut self) {
        let d = desc(self.next * 2 + 1);
        // SAFETY: check hardware ownership before touching data. GDMA owner
        // checking prevents reuse until the CPU publishes the descriptor.
        unsafe {
            let ch = (&*esp32s3::DMA::ptr()).ch(1);
            let raw = ch.in_int().raw().read().bits();
            if raw & 0x3dc != 0 {
                stop(Fatal::Dma)
            }
            let flags = d.read_volatile();
            if flags & OWN != 0 {
                if now().wrapping_sub(self.last) > 4000 {
                    stop(Fatal::Dma)
                }
                return;
            }
            require_input();
            fence(SeqCst);
            if flags & (EOF | 0xffffff) != EOF | (HALF << 12) | HALF {
                stop(Fatal::Integrity)
            }
            let head = desc(self.next * 2);
            if head.read_volatile() & (OWN | EOF | 0xffffff) != (HALF << 12) | HALF {
                stop(Fatal::Integrity)
            }
            let t = now();
            let mut lo = MIN.load(Relaxed);
            let mut hi = MAX.load(Relaxed);
            let mut last = 0;
            for i in 0..WORDS {
                let value = data(self.next).add(i).read_volatile();
                if value & 0x3e000 != 0 {
                    stop(Fatal::Integrity)
                }
                last = value & 4095;
                lo = lo.min(last);
                hi = hi.max(last);
            }
            fence(SeqCst);
            d.write_volatile(OWN | HALF);
            fence(SeqCst);
            head.write_volatile(OWN | HALF);
            let seq = SEQ.load(SeqCst);
            SEQ.store(seq.wrapping_add(1), SeqCst);
            let bank = &BANKS[self.next];
            bank.store(bank.load(Relaxed).wrapping_add(1), Relaxed);
            self.next ^= 1;
            if self.count == 0 {
                self.first = t
            } else {
                PEAK.store(
                    PEAK.load(Relaxed).max(t.wrapping_sub(self.last) as u32),
                    Relaxed,
                )
            }
            self.count = self.count.wrapping_add(1);
            self.last = t;
            LAST.store(last, Release);
            MIN.store(lo, Relaxed);
            MAX.store(hi, Relaxed);
            DT.store(t.wrapping_sub(self.first) as u32, Relaxed);
            BLOCKS.store(self.count, Release);
            SEQ.store(seq.wrapping_add(2), SeqCst);
        }
    }
}
