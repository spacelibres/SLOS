//! Fixed, one-shot, receive-only digital dump experiment on the C6.
//! Only runs before starting either consumer. See PORT.md for provenance.
use crate::now;
use core::sync::atomic::{Ordering::SeqCst, fence};
use slos_rt::window::{Window, signed10};

const CTRL: usize = 0x600a_9004;
const SOURCE: usize = 0x600a_9008;
const LANES: usize = 0x600a_9014;
const DONE: u32 = 1 << 18;
const TRIGGER: u32 = 1 << 19;
const ENABLE: u32 = 1 << 31;
const MARK: u32 = 0xd96a99c3;
const PLAN: [(usize, u32, bool); 5] = [
    (1024, 3, false),
    (1024, 3, true),
    (1024, 1, true),
    (1024, 0, true),
    (4096, 3, true),
];
const WORDS: usize = 16384;
unsafe extern "C" {
    static mut _reserve_start: [u32; 4 * WORDS];
}
fn read(reg: usize) -> u32 {
    // SAFETY: only private, fixed word-aligned peripheral registers.
    unsafe { core::ptr::without_provenance::<u32>(reg).read_volatile() }
}
fn write(reg: usize, value: u32) {
    // SAFETY: no concurrent peripheral users. Never receive a host address.
    unsafe { core::ptr::without_provenance_mut::<u32>(reg).write_volatile(value) }
}

pub fn run() -> [[u32; 11]; 5] {
    PLAN.map(|(count, divider, fe)| {
        let row = capture(count, divider, fe);
        assert!(row[0] == 3 && row[5] == count as u32 && row[10] == 0);
        row
    })
}
fn capture(count: usize, divider: u32, fe: bool) -> [u32; 11] {
    // SAFETY: startup in an exclusive RAM image. This board owns all
    // four banks and no modem driver, LP task or ADC runs yet.
    let (hp, sys) = unsafe { (&*esp32c6::HP_SYS::ptr(), &*esp32c6::MODEM_SYSCON::ptr()) };
    let bank = hp.sram_usage_conf();
    let clocks = sys.clk_conf();
    let aux = sys.clk_conf1();
    let map = sys.clk_conf_power_st();
    let init = [
        bank.read().bits(),
        clocks.read().bits(),
        aux.read().bits(),
        map.read().bits(),
    ];
    let [owner, base, old, states] = init;
    if owner & 0x10f00 != 0
        || base & ENABLE != 0
        || sys.modem_rst_conf().read().rst_data_dump().bit()
    {
        return [0, owner, base, old, states, 0, 0, 0, 0, 0, 0];
    }
    let ptr = core::ptr::addr_of_mut!(_reserve_start).cast::<u32>();
    // SAFETY: exclusive bank ownership checked above and linker enforced.
    for i in 0..4 * WORDS {
        unsafe { ptr.add(i).write_volatile(MARK) }
    }
    // Only APB, peripheral, Wi-Fi baseband and FE digital clock domains.
    // Never call PHY init, configure a tuner or enable the Wi-Fi MAC.
    const MAP: u32 = 0x4440_4000;
    let extra = if fe {
        0x0001_7dff
    } else {
        (1 << 10) | (1 << 16) | (1 << 13) | (1 << 3)
    };
    const CLK: u32 = ENABLE | (1 << 21);
    // SAFETY: preserve unselected bits. Restore these fields in reverse order.
    unsafe {
        map.modify(|_, w| w.bits(states | MAP));
        aux.modify(|_, w| w.bits(old | extra));
        clocks.modify(|_, w| w.bits(base | CLK));
    }
    assert_eq!(map.read().bits(), states | MAP);
    assert_eq!(aux.read().bits(), old | extra);
    assert_eq!(clocks.read().bits(), base | CLK);
    let prev = read(CTRL);
    let lanes = read(LANES);
    let src = read(SOURCE);
    let mut row = [0; 11];
    let order = (lanes & !0x1ffffff) | (1 << 6) | (2 << 12) | (3 << 18);
    let route = (src & !0x78000) | (15 << 15);
    if prev & (ENABLE | TRIGGER | DONE) != 0 {
        panic!("dump already running")
    }
    write(LANES, order);
    write(SOURCE, route);
    let config = count as u32 | (divider << 15);
    write(CTRL, config | DONE);
    let ready = read(CTRL);
    row[0] = 1;
    row[1] = ready;
    row[2] = read(LANES);
    row[3] = read(SOURCE);
    if ready & 0x7ffff == config && row[2] == order && row[3] == route {
        fence(SeqCst);
        // SAFETY: only bank 2, no RAM access until the owner is returned.
        bank.modify(|_, w| unsafe { w.sram_usage().bits(4) });
        fence(SeqCst);
        assert_eq!(bank.read().bits(), owner | 0x400);
        let t = now();
        write(CTRL, config | ENABLE);
        write(CTRL, config | ENABLE | TRIGGER);
        write(CTRL, config | ENABLE);
        let done = loop {
            if read(CTRL) & DONE != 0 {
                break true;
            }
            if now() - t >= 2000 {
                break false;
            }
        };
        row[4] = (now() - t) as u32;
        write(CTRL, 0);
        assert_eq!(read(CTRL) & (ENABLE | TRIGGER), 0);
        fence(SeqCst);
        bank.modify(|_, w| unsafe { w.sram_usage().bits(0) });
        fence(SeqCst);
        assert_eq!(bank.read().bits(), owner);
        row[0] = if done { 3 } else { 2 };
    }
    write(CTRL, DONE);
    write(CTRL, prev & !DONE);
    write(SOURCE, src);
    write(LANES, lanes);
    assert_eq!(read(SOURCE), src);
    assert_eq!(read(LANES), lanes);
    assert_eq!(read(CTRL) & !DONE, prev & !DONE);
    // SAFETY: restore just the digital clocks used during this startup.
    unsafe {
        clocks.modify(|_, w| w.bits(base));
        aux.modify(|_, w| w.bits(old));
        map.modify(|_, w| w.bits(states));
    }
    assert_eq!(
        [
            bank.read().bits(),
            clocks.read().bits(),
            aux.read().bits(),
            map.read().bits()
        ],
        init
    );
    let mut summary = Window::default();
    for i in 0..4 * WORDS {
        // SAFETY: HP owns all four banks again. Discard every raw word.
        let word = unsafe { ptr.add(i).read_volatile() };
        if (2 * WORDS..2 * WORDS + count).contains(&i) {
            summary.push(
                (word != MARK).then(|| (signed10(word), signed10(word >> 10))),
                -512,
                511,
            );
        } else if word != MARK {
            row[10] += 1
        }
        unsafe { ptr.add(i).write_volatile(0) }
    }
    for i in 0..4 * WORDS {
        assert_eq!(unsafe { ptr.add(i).read_volatile() }, 0)
    }
    row[5..10].copy_from_slice(&[
        summary.written,
        summary.changes[0],
        summary.changes[1],
        summary.rails,
        summary.nonzero,
    ]);
    row
}
