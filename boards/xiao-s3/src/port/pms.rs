//! ESP32-S3 SRAM, world 0. Configuration is shared by both CPUs.
//! Register layout: Espressif ESP32-S3 TRM, Permission Control; see PORT.md.
use core::sync::atomic::{AtomicU32, Ordering};
use esp32s3::sensitive::RegisterBlock;

unsafe extern "C" {
    static _slos_split: u8;
    #[cfg(feature = "isolation-lab")]
    static mut _slos_probe: u32;
}

static EXPECTED: AtomicU32 = AtomicU32::new(0);
static DENIED: AtomicU32 = AtomicU32::new(0);

fn regs() -> &'static RegisterBlock {
    // SAFETY: This board's PAC defines the MMIO base and widths. GP is the
    // configuration writer. Boot barriers serialize per-CPU monitor tests.
    unsafe { &*esp32s3::SENSITIVE::ptr() }
}
fn split_word(addr: u32) -> u32 {
    assert!(addr.is_multiple_of(256) && (0x4037_8100..0x403e_0000).contains(&addr));
    // First 32 KiB then six 64 KiB regions. Category 00 below,
    // 10 containing the split, 11 above. Both aliases share bits 15:8.
    let bank = (addr - 0x4037_0000) >> 16;
    let categories = (0x3ffe << (2 * bank)) & 0x3fff;
    ((addr & 0xff00) << 6) | categories
}
const IRAM: u32 = 0o0555; // area 0..2 R+X, area 3 none
const DRAM: u32 = 0xfd; // area 0 R, area 1..3 R+W
macro_rules! lines {
    ($r:ident) => {
        [
            $r.core_x_iram0_dram0_dma_split_line_constrain_1().as_ptr(),
            $r.core_x_iram0_dram0_dma_split_line_constrain_2().as_ptr(),
            $r.core_x_iram0_dram0_dma_split_line_constrain_3().as_ptr(),
            $r.core_x_iram0_dram0_dma_split_line_constrain_4().as_ptr(),
            $r.core_x_iram0_dram0_dma_split_line_constrain_5().as_ptr(),
        ]
    };
}
fn monitors(r: &RegisterBlock) -> [*mut u32; 4] {
    [
        r.core_0_iram0_pms_monitor_1().as_ptr(),
        r.core_1_iram0_pms_monitor_1().as_ptr(),
        r.core_0_dram0_pms_monitor_1().as_ptr(),
        r.core_1_dram0_pms_monitor_1().as_ptr(),
    ]
}

pub(crate) fn enable() {
    let r = regs();
    let split = split_word((&raw const _slos_split).addr() as u32);
    // SAFETY: Called once by GP at the boot barrier with all RAM loaded.
    // Write only volatile split/permission and monitor registers. No lock,
    // eFuse, ROM, cache or world-1 permission fields are changed.
    unsafe {
        for line in lines!(r) {
            line.write_volatile(split)
        }
        r.core_x_iram0_pms_constrain_2()
            .modify(|old, w| w.bits((old.bits() & !0xfff) | IRAM));
        r.core_x_dram0_pms_constrain_1()
            .modify(|old, w| w.bits((old.bits() & !0xff) | DRAM));
        for m in monitors(r) {
            m.write_volatile(1);
            m.write_volatile(2);
        }
    }
    EXPECTED.store(split, Ordering::Release);
    assert!(healthy());
    #[cfg(feature = "isolation-lab")]
    test_write(false);
}

pub(crate) fn healthy() -> bool {
    let r = regs();
    let expected = EXPECTED.load(Ordering::Acquire);
    // SAFETY: PAC register pointers are aligned, read-only volatile checks.
    let valid = unsafe {
        lines!(r).iter().all(|&p| p.read_volatile() == expected)
            && monitors(r).iter().all(|&p| p.read_volatile() & 3 == 2)
    };
    expected != 0
        && valid
        && r.core_x_iram0_pms_constrain_2().read().bits() & 0xfff == IRAM
        && r.core_x_dram0_pms_constrain_1().read().bits() & 0xff == DRAM
        && (r.core_0_iram0_pms_monitor_2().read().bits()
            | r.core_1_iram0_pms_monitor_2().read().bits()
            | r.core_0_dram0_pms_monitor_2().read().bits()
            | r.core_1_dram0_pms_monitor_2().read().bits())
            & 1
            == 0
}
pub(crate) fn denied() -> u32 {
    DENIED.load(Ordering::Relaxed)
}

#[cfg(feature = "isolation-lab")]
pub(crate) fn test_write(app: bool) {
    let r = regs();
    assert_eq!(
        app,
        esp_hal::system::Cpu::current() == esp_hal::system::Cpu::AppCpu
    );
    let addr = (&raw mut _slos_probe).addr() - 0x6f0000;
    // SAFETY: Linker reserves an aligned, unused test word immediately
    // after .text instructions. Only the DRAM alias is accessed. The CPU
    // has not launched any tasks. Never touch executable instructions.
    let alias = core::ptr::with_exposed_provenance_mut::<u32>(addr);
    unsafe {
        assert_eq!(alias.read_volatile(), 0x534c4f53);
        alias.write_volatile(0);
        let status = if app {
            r.core_1_dram0_pms_monitor_2().read().bits()
        } else {
            r.core_0_dram0_pms_monitor_2().read().bits()
        };
        assert_eq!(alias.read_volatile(), 0x534c4f53);
        assert_eq!(status & 1, 1);
        assert_eq!(status & 0x03ff_fff0, addr as u32 & 0x03ff_fff0);
        let m = if app {
            r.core_1_dram0_pms_monitor_1().as_ptr()
        } else {
            r.core_0_dram0_pms_monitor_1().as_ptr()
        };
        m.write_volatile(3);
        m.write_volatile(2);
    }
    assert!(healthy());
    DENIED.fetch_or(if app { 2 } else { 1 }, Ordering::Relaxed);
}
