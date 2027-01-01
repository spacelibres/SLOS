//! Startup-only digital cursor survey. RX_CTL is stopped and no descriptors
//! exist yet. All banks must be back with the HP and erased before Chain::prepare.
use super::{Sys, delay, now};
use core::sync::atomic::{Ordering::SeqCst, fence};
use slos_rt::window::{Window, signed10};
const CTRL: usize = 0x600a9004;
const SOURCE: usize = 0x600a9008;
const LANES: usize = 0x600a9014;
const RUN: u32 = 1 << 31;
const DONE: u32 = 1 << 18;
const N: usize = 16384;
const MARK: u32 = 0xd96a99c3;
unsafe extern "C" {
    static mut _reserve_start: [u32; 4 * N];
}
fn read(addr: usize) -> u32 {
    // SAFETY: fixed dump registers only, with clock enabled.
    unsafe { core::ptr::without_provenance::<u32>(addr).read_volatile() }
}
fn write(addr: usize, x: u32) {
    // SAFETY: exclusive HP startup, fixed register addresses, no user input.
    unsafe { core::ptr::without_provenance_mut::<u32>(addr).write_volatile(x) }
    fence(SeqCst);
}
fn track(out: &mut [u32]) {
    let first = read(SOURCE) & 0x3fff;
    let mut prev = first;
    let start = now();
    let mut last = start;
    loop {
        let ptr = read(SOURCE) & 0x3fff;
        let t = now();
        out[4] = out[4].max(ptr.wrapping_sub(prev) & 0x3fff);
        out[5] = out[5].max((t - last) as u32);
        out[1] += u32::from(ptr < prev);
        if out[1] == 8 || t - start >= 12000 {
            out[2] = (t - start) as u32;
            out[3] = out[1] * N as u32 + ptr - first;
            break;
        }
        prev = ptr;
        last = t;
    }
}

#[cfg(not(feature = "split6-lab"))]
pub(super) fn measure(sys: &Sys, rows: &mut [u32]) {
    survey(sys, rows, None)
}
pub(super) fn survey(sys: &Sys, rows: &mut [u32], route: Option<u32>) {
    observe(sys, rows, route.map(|s| (s, 0, 4)), |_, _, _, _| {})
}
pub(super) fn observe(
    sys: &Sys,
    rows: &mut [u32],
    route: Option<(u32, u32, u8)>,
    mut capture: impl FnMut(&[u32; N], u32, u32, u32),
) {
    // SAFETY: sole peripheral user before timer/LP startup.
    let hp = unsafe { &*esp32c6::HP_SYS::ptr() };
    let bank = hp.sram_usage_conf();
    assert_eq!(bank.read().bits(), 0);
    let clocks = sys.clk_conf();
    let old = clocks.read().bits();
    assert_eq!(old & RUN, 0);
    assert!(!sys.modem_rst_conf().read().rst_data_dump().bit());
    let mem = core::ptr::addr_of_mut!(_reserve_start).cast::<u32>();
    assert_eq!(mem as usize, 0x40820000);
    let selected = old | (1 << 21);
    // SAFETY: only digital dump MUX and gate, as in cycle-lab.
    unsafe {
        clocks.modify(|_, w| w.bits(selected));
        clocks.modify(|_, w| w.bits(selected | RUN));
    }
    delay(2);
    assert_eq!(clocks.read().bits(), selected | RUN);
    let ctrl = read(CTRL);
    let src = read(SOURCE);
    let lanes = read(LANES);
    assert_eq!(ctrl & (RUN | DONE | (1 << 19)), 0);
    let order = (lanes & !0x1ffffff) | (1 << 6) | (2 << 12) | (3 << 18);
    write(LANES, order);
    assert_eq!(read(LANES), order);
    for (index, row) in rows.as_chunks_mut::<22>().0.iter_mut().enumerate() {
        let (source, div, owner) = route.unwrap_or_else(|| {
            let (s, d) = slos_rt::c6_tap::plan(index);
            (s, d, 4)
        });
        assert!(matches!(owner, 2 | 4) && matches!(div, 0 | 1 | 3) && source < 16);
        let start = if owner == 2 { 0 } else { 2 * N };
        let route = (src & !0x78000) | (source << 15);
        write(SOURCE, route);
        assert_eq!(read(SOURCE) & !0x3fff, route & !0x3fff);
        row[20] = source;
        row[0] = div;
        // SAFETY: linker-reserved 4 x 16K words, no MAC or dump ownership.
        for i in 0..4 * N {
            unsafe { mem.add(i).write_volatile(MARK) }
        }
        let cfg = N as u32 | (div << 15) | (1 << 17);
        write(CTRL, cfg | DONE);
        assert_eq!(read(CTRL) & 0x7ffff, cfg);
        // SAFETY: one reserved bank only. No CPU access until ownership is restored.
        bank.modify(|_, w| unsafe { w.sram_usage().bits(owner) });
        fence(SeqCst);
        let lent = bank.read().bits();
        assert_eq!(lent, u32::from(owner) << 8);
        write(CTRL, cfg | RUN);
        track(row);
        write(CTRL, 0);
        assert_eq!(read(CTRL) & (RUN | (1 << 19)), 0);
        bank.modify(|_, w| unsafe { w.sram_usage().bits(0) });
        fence(SeqCst);
        assert_eq!(bank.read().bits(), 0);
        // SAFETY: owner is HP, writer disabled, no descriptors, bounded bank.
        let words = unsafe { &*mem.add(start).cast::<[u32; N]>() };
        row[21] = slos_rt::c6_tap::period(words);
        capture(words, row[21], lent >> 8, read(SOURCE) & 0x3fff);
        let mut w = Window::default();
        let mut prev = None;
        let mut high_or = 0u32;
        let mut high_and = 0xfffu32;
        let mut lo = [511i16; 2];
        let mut hi = [-512i16; 2];
        for i in 0..4 * N {
            // SAFETY: halted dump, all banks exclusively HP-owned. Clear every word.
            let x = unsafe {
                let p = mem.add(i);
                let v = p.read_volatile();
                p.write_volatile(0);
                v
            };
            if (start..start + N).contains(&i) {
                if x == MARK {
                    w.push(None, -512, 511);
                    continue;
                }
                row[12] += u32::from(x >> 20 != 0);
                high_or |= x >> 20;
                high_and &= x >> 20;
                row[16] += u32::from(prev.is_some_and(|p| p != x >> 20));
                prev = Some(x >> 20);
                row[19] += u32::from(x == u32::MAX);
                let v = [signed10(x), signed10(x >> 10)];
                for k in 0..2 {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
                w.push(Some((v[0], v[1])), -512, 511);
            } else {
                row[13] += u32::from(x != MARK)
            }
        }
        // SAFETY: still exclusive. Never retain samples after this diagnostic.
        for i in 0..4 * N {
            row[14] += u32::from(unsafe { mem.add(i).read_volatile() } != 0)
        }
        row[6..12].copy_from_slice(&[
            w.written,
            w.nonzero,
            w.changes[0],
            w.changes[1],
            lo[0].abs_diff(hi[0]) as u32,
            lo[1].abs_diff(hi[1]) as u32,
        ]);
        row[15] = w.rails;
        row[17] = high_or.count_ones();
        row[18] = high_and.count_ones();
        if row[13] != 0 || row[14] != 0 {
            break;
        }
    }
    write(CTRL, DONE);
    write(CTRL, ctrl);
    write(SOURCE, src);
    write(LANES, lanes);
    assert_eq!(read(SOURCE) & !0x3fff, src & !0x3fff);
    assert_eq!(read(LANES), lanes);
    assert_eq!(read(CTRL) & !DONE, ctrl);
    // SAFETY: restore original digital clock selection after stopping the writer.
    unsafe {
        clocks.modify(|_, w| w.bits(selected));
        clocks.modify(|_, w| w.bits(old));
    }
    assert_eq!(clocks.read().bits(), old);
    assert!(
        rows.as_chunks::<22>()
            .0
            .iter()
            .all(|r| r[13] == 0 && r[14] == 0)
    );
}
