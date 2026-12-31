//! Xtensa windowed ABI. This is the only SLOS task-register restore path.
//! See PORT.md for ownership, the esp-hal 1.3 contract and failure modes.
use super::pms;
use crate::stop;
use slos_rt::protection::{Fatal, Role};
const ROLES: [Role; 3] = [Role::Packet, Role::Audit, Role::Idle];
use core::{
    mem::MaybeUninit,
    ptr,
    sync::atomic::{
        AtomicU32,
        Ordering::{Acquire, Relaxed, Release},
    },
};
use esp_hal::{
    debugger,
    interrupt::__rtos_implementation as hal,
    system::{AppCoreGuard, Cpu, CpuControl, Stack},
    trapframe::TrapFrame,
};
use esp_sync::NonReentrantMutex;
use slos_rt::scheduler::{Action, Scheduler, Spec};
use static_cell::StaticCell;

const SIZE: usize = 16384;
const IDLE: usize = 2;
const CANARY: u32 = 0x534c4f53;
const GUARD: usize = 128;
const _: () = assert!(size_of::<TrapFrame>() <= 256);

static SWITCH: StaticCell<Stack<8192>> = StaticCell::new();
static STATE: NonReentrantMutex<Option<Port>> = NonReentrantMutex::new(None);
static TICK: AtomicU32 = AtomicU32::new(0);
static ACTION: AtomicU32 = AtomicU32::new(0);
static CHANGES: AtomicU32 = AtomicU32::new(0);
static PREEMPT: AtomicU32 = AtomicU32::new(0);
static FAULTS: AtomicU32 = AtomicU32::new(0);
static RESTARTS: AtomicU32 = AtomicU32::new(0);
static CYCLES: AtomicU32 = AtomicU32::new(0);
pub(crate) fn cycles() -> u32 {
    CYCLES.load(Relaxed)
}
static BOOST: AtomicU32 = AtomicU32::new(0);
static HANDOFF: AtomicU32 = AtomicU32::new(0);
static CHECKS: AtomicU32 = AtomicU32::new(0);

type Entry = extern "C" fn() -> !;
struct Thread {
    low: usize,
    marker: u32,
    frame: MaybeUninit<TrapFrame>,
    valid: bool,
}
struct Port {
    threads: [Thread; 3],
    switch_base: usize,
    active: usize,
    policy: Scheduler<2>,
    epoch: u64,
    load: crate::metrics::Load,
    entries: [Entry; 2],
}

fn guard(low: usize) -> *mut u32 {
    ptr::with_exposed_provenance_mut(low + GUARD)
}
fn increment(counter: &AtomicU32) {
    counter.store(counter.load(Relaxed).wrapping_add(1), Relaxed)
}
impl Thread {
    fn new(low: usize, marker: u32) -> Self {
        assert!(low.is_multiple_of(16) && (0x3fc8_8000..=0x3fce_0000 - SIZE).contains(&low));
        Self {
            low,
            marker,
            frame: MaybeUninit::uninit(),
            valid: false,
        }
    }
    fn check(&self, sp: usize) {
        // SAFETY: private, statically allocated stack. A stack guard is a
        // separate initialized word below every permitted stack frame.
        if sp < self.low + GUARD + 4
            || sp > self.low + SIZE
            || !sp.is_multiple_of(16)
            || unsafe { guard(self.low).read_volatile() } != self.marker
        {
            stop(Fatal::Stack)
        }
    }
    fn fresh(&mut self, entry: Entry) {
        let top = self.low + SIZE;
        // SAFETY: only a never-run or retired resource-free thread is
        // initialized, while executing on a different stack. The bootstrap
        // frame reserves the windowed ABI's 16-byte caller spill area.
        unsafe {
            guard(self.low).write_volatile(CANARY);
            let spill = ptr::with_exposed_provenance_mut::<[u32; 4]>(top - 16);
            spill.write([0, top as u32, 0, 0]);
        }
        self.frame.write(TrapFrame {
            PC: entry as *const () as u32,
            A1: top as u32,
            PS: (1 << 18) | (1 << 16) | (1 << 5) | (1 << 4), // WOE, CALL4, UM, EXCM
            ..TrapFrame::default()
        });
        self.valid = true;
    }
}

/// Keep the stack origin inside the port. No caller supplies raw addresses.
pub(crate) fn start(
    manager: &mut CpuControl<'_>,
    entry: impl FnOnce() + Send + 'static,
) -> AppCoreGuard<'static> {
    static BOOT: StaticCell<Stack<SIZE>> = StaticCell::new();
    let stack = BOOT.init_with(Stack::new);
    let idle = stack.bottom().expose_provenance();
    manager
        .start_app_core(stack, move || {
            // SAFETY: the HAL has initialized this exact stack and its guard.
            unsafe { install(idle) }
            entry();
        })
        .unwrap()
}

unsafe fn install(idle: usize) {
    let entries: [Entry; 2] = [crate::jobs::pack, crate::jobs::audit];
    assert_eq!(Cpu::current(), Cpu::AppCpu);
    let sw = SWITCH.init_with(Stack::new).bottom().cast::<u8>();
    let switch_base = sw.expose_provenance();
    let anchor = 0u32;
    assert!((idle + GUARD + 4..idle + SIZE).contains(&(&raw const anchor).addr()));
    // SAFETY: the HAL initialized the APP guard before invoking the entry.
    // The idle stack came directly from StaticCell<Stack<SIZE>> at CPU start.
    let idle_marker = unsafe { guard(idle).read_volatile() };
    let mut threads = core::array::from_fn(|i| {
        if i == IDLE {
            Thread::new(idle, idle_marker)
        } else {
            let low = pms::stack(i);
            Thread::new(low, CANARY)
        }
    });
    for (i, t) in threads.iter().enumerate() {
        assert!(t.low + SIZE <= switch_base || switch_base + 8192 <= t.low);
        for other in &threads[..i] {
            assert!(t.low.abs_diff(other.low) >= SIZE)
        }
    }
    for (thread, entry) in threads.iter_mut().zip(entries) {
        thread.fresh(entry)
    }
    let policy = Scheduler::new([
        Spec {
            priority: 2,
            period: 1,
            critical: true,
            restarts: 0,
            restart_delay: 0,
        },
        Spec {
            priority: 1,
            period: 8,
            critical: false,
            restarts: 1,
            restart_delay: 32,
        },
    ])
    .unwrap();
    STATE.with(|s| {
        *s = Some(Port {
            threads,
            switch_base,
            active: IDLE,
            policy,
            epoch: 0,
            load: crate::metrics::Load::new(),
            entries,
        })
    });
    // SAFETY: StaticCell provides an exclusive aligned stack for the lifetime
    // of CPU 1. The private callback never migrates tasks or returns a pointer
    // other than the saved frame or the HAL-provided initialized destination.
    unsafe {
        guard(switch_base).write_volatile(CANARY);
        hal::set_context_switch_stack(Cpu::AppCpu, ptr::slice_from_raw_parts_mut(sw, 8192));
        hal::set_context_switch_handler(Cpu::AppCpu, switch);
    }
}

extern "C" fn switch(saved: *mut TrapFrame, next: *mut TrapFrame) -> *mut TrapFrame {
    let start = crate::now();
    let ptr = STATE.with(|s| {
        let port = s.as_mut().unwrap();
        if crate::FAULT.code() != 0 || !pms::healthy() {
            stop(Fatal::Protection)
        }
        let old = port.active;
        if pms::active() != ROLES[old] {
            stop(Fatal::Protection)
        }
        let current = &port.threads[old];
        let addr = saved.addr();
        if Cpu::current() != Cpu::AppCpu
            || !saved.is_aligned()
            || addr < current.low + GUARD + 4
            || addr > current.low + SIZE - size_of::<TrapFrame>()
            || next.addr() != port.switch_base + 8192 - 256
        {
            stop(Fatal::Stack)
        }
        // SAFETY: HAL invokes this private handler with all level 1-3
        // interrupts masked on the switch stack. Only A1 is inspected. Other
        // fields may contain uninitialized bytes and are copied as raw bytes.
        unsafe {
            if guard(port.switch_base).read_volatile() != CANARY {
                stop(Fatal::Stack)
            }
            current.check((&raw const (*saved).A1).read() as usize);
        }
        port.load.charge(old, start, current.low + SIZE - addr);
        increment(&CHECKS);
        let now = TICK.load(Acquire);
        port.epoch = port
            .epoch
            .checked_add(now.wrapping_sub(port.epoch as u32) as u64)
            .unwrap();
        let reason = match ACTION.swap(0, Acquire) {
            0 => Action::Tick,
            1 => Action::Complete,
            2 if old == 1 => {
                increment(&FAULTS);
                Action::Fault
            }
            #[cfg(feature = "sync-lab")]
            3 => Action::Lock,
            #[cfg(feature = "sync-lab")]
            4 => Action::Unlock,
            #[cfg(feature = "sync-lab")]
            5 => Action::Acquire {
                lock: 1,
                timeout: 1,
            },
            #[cfg(feature = "sync-lab")]
            6 => Action::Release(1),
            _ => stop(Fatal::Stack),
        };
        #[cfg(feature = "timer-lab")]
        let wake = crate::alarms::wake();
        #[cfg(not(feature = "timer-lab"))]
        let wake = None;
        let chosen = port
            .policy
            .select_wake(port.epoch, reason, wake)
            .unwrap_or_else(|_| stop(Fatal::Schedule));
        let dest = chosen.task.unwrap_or(IDLE);
        #[cfg(feature = "sync-lab")]
        if matches!(reason, Action::Acquire { lock: 1, .. }) && old == 1 {
            if port.policy.task(1).unwrap().result != slos_rt::scheduler::LockResult::Deadlock(1)
                || port.policy.owner(1) != Some(0)
            {
                stop(Fatal::Schedule)
            }
            increment(&CYCLES)
        } else if reason == Action::Lock && old == 0 && dest == 1 {
            let low = port.policy.task(1).unwrap();
            let high = port.policy.task(0).unwrap();
            if !high.blocked
                || !low.owns_mutex
                || low.effective != high.base
                || low.effective <= low.base
            {
                stop(Fatal::Schedule)
            }
            increment(&BOOST)
        } else if reason == Action::Unlock && old == 1 && dest == 0 {
            let low = port.policy.task(1).unwrap();
            let high = port.policy.task(0).unwrap();
            if high.blocked
                || port.policy.owner(0) != Some(0)
                || low.owns_mutex
                || low.effective != low.base
            {
                stop(Fatal::Schedule)
            }
            increment(&HANDOFF)
        }
        if dest == old {
            return saved;
        }
        if chosen.preempted {
            increment(&PREEMPT)
        }
        let from = &mut port.threads[old];
        // SAFETY: interrupted context and the private context store are
        // disjoint. No code on either CPU accesses this store during switch.
        unsafe { ptr::copy_nonoverlapping(saved, from.frame.as_mut_ptr(), 1) }
        from.valid = reason != Action::Fault;
        // Still on the common switch stack. The previous stack may no
        // longer be accessed after committing the next permission mask.
        pms::select(ROLES[dest]);
        let to = &mut port.threads[dest];
        if chosen.restart {
            if dest != 1 || to.valid {
                stop(Fatal::Stack)
            }
            // SAFETY: only the retired, resource-free audit stack, mapped
            // above. Its previous task can never be resumed.
            unsafe { ptr::write_bytes(ptr::with_exposed_provenance_mut::<u8>(to.low), 0, SIZE) }
            to.fresh(port.entries[dest]);
            increment(&RESTARTS);
        }
        if !to.valid {
            stop(Fatal::Stack)
        }
        // SAFETY: the saved A1 was initialized by hardware or fresh(), and
        // next is the 256-byte restore area of the separate switch stack.
        unsafe {
            let frame = to.frame.as_ptr();
            to.check((&raw const (*frame).A1).read() as usize);
            debugger::set_stack_watchpoint(to.low + GUARD);
            ptr::copy_nonoverlapping(frame, next, 1);
        }
        port.active = dest;
        increment(&CHANGES);
        next
    });
    crate::metrics::switched(start);
    ptr
}

#[cfg(feature = "timer-lab")]
pub(crate) fn request_wake() {
    hal::request_context_switch(Cpu::AppCpu)
}
pub(crate) fn tick(n: u32) {
    TICK.store(n, Release);
    hal::request_context_switch(Cpu::AppCpu);
}
pub(crate) fn inheritance() -> [u32; 2] {
    [BOOST.load(Relaxed), HANDOFF.load(Relaxed)]
}

#[cfg(feature = "sync-lab")]
pub(crate) fn lock() {
    request(3)
}
#[cfg(feature = "sync-lab")]
pub(crate) fn unlock() {
    request(4)
}
#[cfg(feature = "sync-lab")]
pub(crate) fn nested() {
    request(5)
}
#[cfg(feature = "sync-lab")]
pub(crate) fn release_nested() {
    request(6)
}
pub(crate) fn complete() {
    request(1)
}
fn request(action: u32) {
    ACTION.store(action, Release);
    hal::request_context_switch(Cpu::AppCpu);
    while ACTION.load(Acquire) != 0 {
        core::hint::spin_loop()
    }
}
pub(crate) fn retire_audit() -> ! {
    // Only the fixed audit task owns no external resources. Never abandon
    // a stack containing live peripheral owners, guards or borrowed buffers.
    ACTION.store(2, Release);
    hal::request_context_switch(Cpu::AppCpu);
    stop(Fatal::Stack)
}
pub(crate) fn stats() -> [u32; 5] {
    [
        CHANGES.load(Relaxed),
        PREEMPT.load(Relaxed),
        CHECKS.load(Relaxed),
        FAULTS.load(Relaxed),
        RESTARTS.load(Relaxed),
    ]
}
