//! Capture in the half opposite the MAC. Only arm while RX_CTL is stopped.
//! No access to either DMA buffer until both masters have released ownership.
use super::FLOW_BASE as BASE;
use super::{RX_CTL, Row, Sys, delay, now, read as mac};
use core::sync::atomic::{Ordering::SeqCst, fence};
use slos_rt::c6_stream::{self as model, HALF, LANES, LIMIT, MARK, N, START};

const CTRL: usize = 0x600a9004;
const SOURCE: usize = 0x600a9008;
const ORDER: usize = 0x600a9014;
const RUN: u32 = 1 << 31;
const DONE: u32 = 1 << 18;
const TRIGGER: u32 = 1 << 19;
const CFG: u32 = N as u32;
const CURSOR: u32 = 0x3fff;
const RX: u32 = 0x80000000;

unsafe extern "C" {
    static mut _reserve_start: [u32; 4 * N];
}
fn read(addr: usize) -> u32 {
    // SAFETY: fixed aligned dump registers under HP startup ownership.
    unsafe { core::ptr::without_provenance::<u32>(addr).read_volatile() }
}
fn write(addr: usize, value: u32) {
    // SAFETY: private fixed digital controls and saved states, no USB arguments.
    unsafe { core::ptr::without_provenance_mut::<u32>(addr).write_volatile(value) }
    fence(SeqCst)
}
fn hp() -> &'static esp32c6::hp_sys::RegisterBlock {
    // SAFETY: exclusive startup, all other clients inactive.
    unsafe { &*esp32c6::HP_SYS::ptr() }
}

pub(super) struct Capture {
    saved: [u32; 4],
    ptr: *mut u32,
    prev: u32,
    started: Option<u64>,
    finished: bool,
}
impl Capture {
    pub(super) fn prepare(sys: &Sys, bank: usize, head: u32, r: &mut Row) -> Self {
        let plan = model::layout(bank, head).expect("MAC layout");
        let base = core::ptr::addr_of_mut!(_reserve_start).cast::<u32>();
        assert_eq!(base as usize, 0x40820000);
        let owner = hp().sram_usage_conf();
        assert_eq!(owner.read().bits(), 0);
        assert_eq!(mac(RX_CTL), 0);
        let clk = sys.clk_conf();
        let clocks = clk.read().bits();
        assert_eq!(clocks & RUN, 0);
        assert!(!sys.modem_rst_conf().read().rst_data_dump().bit());
        // SAFETY: selected half is disjoint from the entire MAC chain half.
        let ptr = unsafe { base.add(plan.offset) };
        for j in 0..HALF {
            // SAFETY: only this CPU owns this reserved half at this point.
            unsafe {
                ptr.add(j).write_volatile(MARK);
            }
        }
        let selected = clocks | (1 << 21);
        // SAFETY: unchanged digital mux and enable procedure from tap6.
        unsafe {
            clk.modify(|_, w| w.bits(selected));
            clk.modify(|_, w| w.bits(selected | RUN));
        }
        delay(2);
        assert_eq!(clk.read().bits(), selected | RUN);
        let [ctrl, src, order] = [CTRL, SOURCE, ORDER].map(read);
        assert_eq!(ctrl & (RUN | DONE | TRIGGER), 0);
        let lanes = (order & !0x1ffffff) | LANES;
        let route = (src & !0x78000) | (15 << 15);
        write(ORDER, lanes);
        write(SOURCE, route);
        write(CTRL, CFG | DONE);
        assert_eq!(read(CTRL) & (RUN | 0xfffff), CFG);
        assert_eq!(read(ORDER), lanes);
        assert_eq!(read(SOURCE) & !CURSOR, route & !CURSOR);
        assert_eq!(mac(RX_CTL), 0);
        fence(SeqCst);
        // SAFETY: only the opposite bank, no SRAM CPU access until release.
        owner.modify(|_, w| unsafe { w.sram_usage().bits(plan.owner) });
        fence(SeqCst);
        let lent = owner.read().bits();
        assert_eq!(lent, u32::from(plan.owner) << 8);
        r[BASE] = lent >> 8;
        Self {
            saved: [clocks, ctrl, src, order],
            ptr,
            prev: 0,
            started: None,
            finished: false,
        }
    }

    pub(super) fn poll(&mut self, start: u64, r: &mut Row) {
        if self.finished {
            return;
        }
        let tick = now();
        let elapsed = (tick - start) as u32;
        if elapsed < START {
            return;
        }
        let t = match self.started {
            None => {
                if mac(RX_CTL) != RX || read(CTRL) & DONE != 0 {
                    self.finished = true;
                    return;
                }
                r[BASE + 1] = elapsed;
                r[BASE + 7] = 1;
                self.prev = read(SOURCE) & CURSOR;
                self.started = Some(tick);
                write(CTRL, CFG | RUN);
                write(CTRL, CFG | RUN | TRIGGER);
                write(CTRL, CFG | RUN);
                return;
            }
            Some(t) => t,
        };
        let cursor = read(SOURCE) & CURSOR;
        r[BASE + 4] += 1;
        r[BASE + 5] += u32::from(cursor != self.prev);
        r[BASE + 6] = r[BASE + 6].max(cursor);
        self.prev = cursor;
        let done = read(CTRL) & DONE != 0;
        let us = (now() - t) as u32;
        if done || us >= LIMIT {
            write(CTRL, 0);
            self.finished = true;
            r[BASE + 2] = us;
            r[BASE + 3] = u32::from(done);
            r[BASE + 7] |= u32::from(mac(RX_CTL) == RX) << 1;
        }
    }

    pub(super) fn stop(&mut self, sys: &Sys, r: &mut Row) {
        let [clocks, ctrl, src, order] = self.saved;
        write(CTRL, 0);
        assert_eq!(read(CTRL) & (RUN | TRIGGER), 0);
        let owner = hp().sram_usage_conf();
        assert_eq!(owner.read().bits(), r[BASE] << 8);
        fence(SeqCst);
        // SAFETY: writer halted, return bank to HP without touching the MAC half.
        owner.modify(|_, w| unsafe { w.sram_usage().bits(0) });
        fence(SeqCst);
        assert_eq!(owner.read().bits(), 0);
        write(CTRL, DONE);
        write(CTRL, ctrl);
        write(SOURCE, src);
        write(ORDER, order);
        let restored = read(CTRL) & !DONE == ctrl
            && read(SOURCE) & !CURSOR == src & !CURSOR
            && read(ORDER) == order;
        let clk = sys.clk_conf();
        // SAFETY: disable writer clock and restore saved digital mux.
        unsafe {
            clk.modify(|_, w| w.bits(clocks | (1 << 21)));
            clk.modify(|_, w| w.bits(clocks));
        }
        r[BASE + 8] = u32::from(restored && clk.read().bits() == clocks);
    }

    pub(super) fn inspect(self, r: &mut Row) {
        assert_eq!(r[15], 1);
        assert_eq!(hp().sram_usage_conf().read().bits(), 0);
        assert_eq!(mac(RX_CTL), 0);
        fence(SeqCst);
        // SAFETY: both writers stopped and the MAC has been reset. Aligned
        // and fully initialized by prepare. Never copy samples off the board.
        let stats = model::summarize(unsafe { &*self.ptr.cast::<[u32; N]>() });
        r[BASE + 11..BASE + model::WORDS].copy_from_slice(&stats);
        for j in 0..HALF {
            // SAFETY: erase selected half only, checking adjacent guard first.
            unsafe {
                let p = self.ptr.add(j);
                r[BASE + 9] += u32::from(j >= N && p.read_volatile() != MARK);
                p.write_volatile(0);
            }
        }
        for j in 0..HALF {
            // SAFETY: same exclusive, bounded half after erasure.
            r[BASE + 10] += u32::from(unsafe { self.ptr.add(j).read_volatile() } != 0);
        }
    }
}
