//! ESP32-S3 SRAM, world 0. Configuration is shared by both CPUs.
//! Register layout: Espressif ESP32-S3 TRM, Permission Control; see PORT.md.
use crate::stop;
use core::sync::atomic::{AtomicU32, Ordering};
use esp32s3::sensitive::RegisterBlock;
use slos_rt::protection::{Fatal, Resource, Role};

unsafe extern "C" {
    static _slos_common: u8;
    static _stack_end: u8;
    static _slos_split: u8;
    static mut _slos_pack: [core::mem::MaybeUninit<u8>; 0x4100];
    static mut _slos_audit: [core::mem::MaybeUninit<u8>; 0x4100];
    #[cfg(feature = "isolation-lab")]
    static mut _slos_probe: u32;
}

static EXPECTED: AtomicU32 = AtomicU32::new(0);
static DENIED: AtomicU32 = AtomicU32::new(0);

pub(super) fn common_end() -> usize {
    (&raw const _stack_end).addr()
}
pub(super) fn common() -> usize {
    (&raw const _slos_common).addr()
}
fn regs() -> &'static RegisterBlock {
    // SAFETY: This board's PAC defines the MMIO base and widths. GP sets the
    // initial policy. CPU 1 alone updates the bank mask after the barrier.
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
// Region 0 read-only code alias, 1 and 2 private, 3 common R+W.
const IDLE: u32 = 0xc1;
const PACK: u32 = IDLE | 0x0c;
const AUDIT: u32 = IDLE | 0x30;
static PROBES: AtomicU32 = AtomicU32::new(0);

fn bank(i: usize) -> *mut u8 {
    match i {
        0 => (&raw mut _slos_pack).cast(),
        1 => (&raw mut _slos_audit).cast(),
        _ => stop(Fatal::Authority),
    }
}
pub(super) fn stack(i: usize) -> usize {
    // The first 256 bytes never contain a stack frame.
    bank(i).expose_provenance() + 256
}
fn expected_lines(split: u32) -> [u32; 5] {
    let boundary = bank(1).addr() as u32 + 0x6f0000;
    [
        split,
        split,
        split,
        split_word(boundary),
        split_word(boundary + 0x4100),
    ]
}
fn mask() -> u32 {
    regs().core_x_dram0_pms_constrain_1().read().bits() & 0xff
}
pub(super) fn active() -> Role {
    match mask() {
        IDLE => Role::Idle,
        PACK => Role::Packet,
        AUDIT => Role::Audit,
        _ => stop(Fatal::Protection),
    }
}
pub(super) fn select(role: Role) {
    let next =
        IDLE | if role.permits(Resource::PacketBank) {
            0x0c
        } else {
            0
        } | if role.permits(Resource::AuditBank) {
            0x30
        } else {
            0
        };
    if !matches!(next, IDLE | PACK | AUDIT) {
        stop(Fatal::Authority)
    }
    // SAFETY: only CPU 1 on the common switch/boot stack after the barrier.
    // One register update revokes the old bank and enables the new one.
    unsafe {
        regs()
            .core_x_dram0_pms_constrain_1()
            .modify(|old, w| w.bits((old.bits() & !0xff) | next));
    }
    if mask() != next {
        stop(Fatal::Protection)
    }
}
pub(crate) fn probes() -> u32 {
    PROBES.load(Ordering::Acquire)
}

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
        for (line, value) in lines!(r).into_iter().zip(expected_lines(split)) {
            line.write_volatile(value)
        }
        r.core_x_iram0_pms_constrain_2()
            .modify(|old, w| w.bits((old.bits() & !0xfff) | IRAM));
        r.core_x_dram0_pms_constrain_1()
            .modify(|old, w| w.bits((old.bits() & !0xff) | IDLE));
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
        lines!(r)
            .into_iter()
            .zip(expected_lines(expected))
            .all(|(p, value)| p.read_volatile() == value)
            && monitors(r).iter().all(|&p| p.read_volatile() & 3 == 2)
    };
    expected != 0
        && valid
        && r.core_x_iram0_pms_constrain_2().read().bits() & 0xfff == IRAM
        && matches!(mask(), IDLE | PACK | AUDIT)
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

/// Destructive only to a dedicated padding word, never a live frame.
/// CPU 0 is still waiting at the boot barrier.
#[cfg(feature = "isolation-lab")]
pub(crate) fn probe_banks() {
    let r = regs();
    for (i, role) in [Role::Packet, Role::Audit].into_iter().enumerate() {
        let word = bank(i).cast::<u32>();
        let marker = 0x515a_4321 + i as u32;
        select(role);
        // SAFETY: aligned, dedicated first word in an enabled linker reservation.
        unsafe {
            word.write_volatile(marker);
            assert_eq!(word.read_volatile(), marker);
        }
        select(if i == 0 { Role::Audit } else { Role::Packet });
        for write in [false, true] {
            assert!(healthy());
            // SAFETY: probe is initialized and outside both stacks. The chip
            // must report both directions. No value from a denied read is used.
            unsafe {
                if write {
                    word.write_volatile(0)
                } else {
                    assert_ne!(word.read_volatile(), marker)
                }
                let status = r.core_1_dram0_pms_monitor_2().read().bits();
                let op = r.core_1_dram0_pms_monitor_3().read().bits();
                assert_eq!(status & 1, 1);
                assert_eq!(status & 0x03ff_fff0, word.addr() as u32 & 0x03ff_fff0);
                assert_eq!(op & 1, u32::from(write));
                let clear = r.core_1_dram0_pms_monitor_1().as_ptr();
                clear.write_volatile(3);
                clear.write_volatile(2);
            }
            assert!(healthy());
            PROBES.fetch_or(1 << (2 * i + usize::from(write)), Ordering::Release);
        }
        select(role);
        // SAFETY: restored own bank, word initialized above.
        assert_eq!(unsafe { word.read_volatile() }, marker);
    }
    select(Role::Idle);
}

#[cfg(feature = "breach-lab")]
pub(crate) fn trigger() -> ! {
    assert_eq!(active(), Role::Audit);
    // SAFETY: fixed aligned scratch word, separate from the packet stack.
    // Leave the real monitor latched. GP must observe it and stop feeding.
    unsafe { bank(0).cast::<u32>().write_volatile(0) }
    loop {
        core::hint::spin_loop()
    }
}
