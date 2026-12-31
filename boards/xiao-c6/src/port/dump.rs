//! Fixed, one-shot, receive-only digital dump experiment on the C6.
//! Only runs before starting either consumer. See PORT.md for provenance.
use crate::now;
use core::sync::atomic::{Ordering::SeqCst, fence};
#[cfg(not(feature = "handoff-lab"))]
use slos_rt::window::{Window, signed10};

const CTRL: usize = 0x600a_9004;
const SOURCE: usize = 0x600a_9008;
const LANES: usize = 0x600a_9014;
const DONE: u32 = 1 << 18;
const TRIGGER: u32 = 1 << 19;
const ENABLE: u32 = 1 << 31;
const MARK: u32 = 0xd96a99c3;
#[cfg(not(any(feature = "clock-lab", feature = "path-lab", feature = "sense-lab")))]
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

#[cfg(not(any(feature = "clock-lab", feature = "path-lab", feature = "sense-lab")))]
pub fn run() -> [[u32; 17]; 5] {
    PLAN.map(|(count, divider, fe)| {
        let row = capture(count, divider, fe, 15, 0);
        assert!(row[0] == 3 && row[5] == count as u32 && row[10] == 0);
        row
    })
}
#[cfg(feature = "path-lab")]
pub fn controls() -> [[u32; 17]; 2] {
    [false, true].map(|fe| capture(1024, 3, fe, 15, 0))
}
#[cfg(feature = "path-lab")]
pub fn paths() -> [[u32; 17]; 20] {
    core::array::from_fn(|i| {
        // Route 15, clock-only intervention, RX-bus gate on and back off.
        // Then slots 0..15 under the same digital clock configuration.
        let src = if i < 4 { 15 } else { i as u32 - 4 };
        let mode = match i {
            0 => 0,
            2 => 2,
            _ => 1,
        };
        capture(1024, 3, true, src, mode)
    })
}
#[cfg(any(feature = "clock-lab", feature = "bus-lab"))]
mod adc;
#[cfg(feature = "clock-lab")]
pub fn clocks() -> [[u32; 17]; 36] {
    // Two window lengths separate the transfer slope from trigger latency.
    // Last three profiles omit BB, FE or both sets of functional clocks.
    core::array::from_fn(|i| {
        let (n, div) = [(1024, 3), (4096, 3), (1024, 1), (1024, 0)][i % 4];
        capture(n, div, true, 15, 3 + (i / 4) as u32)
    })
}
#[cfg(feature = "bus-lab")]
mod bus;
#[cfg(feature = "cycle-lab")]
mod cycle;
#[cfg(feature = "cycle-lab")]
pub fn cycles(rows: &mut [[u32; 17]], mut feed: impl FnMut()) {
    assert_eq!(rows.len(), 21);
    for (index, dst) in rows.iter_mut().enumerate() {
        let mode = [70, 77, 78, 79, 80, 83, 85][index % 7];
        let row = capture(WORDS, [3, 1, 0][index / 7], true, 15, mode);
        *dst = row;
        feed();
    }
}
#[cfg(feature = "handoff-lab")]
mod handoff;
#[cfg(feature = "handoff-lab")]
pub fn handoffs(rows: &mut [[u32; 17]; 176], mut feed: impl FnMut()) {
    let (rx, aux) = rows.split_at_mut(16);
    let (contrast, rest) = aux.split_at_mut(8);
    let (synthetic, rest) = rest.split_at_mut(6);
    let (clock, rest) = rest.split_at_mut(8);
    let (latch, rest) = rest.split_at_mut(8);
    let (proofs, tails) = rest.split_at_mut(2);
    for (i, mode) in slos_rt::relay::MODES.into_iter().enumerate() {
        rx[8 + i][1] = u32::from(i >= 6);
        rx[i] = capture(
            WORDS,
            3,
            true,
            15,
            mode,
            &mut rx[8 + i],
            (&mut contrast[i], &mut clock[i], &mut latch[i]),
        );
        if rx[i][15] == 0 && rx[8 + i][16] == 0 {
            super::relay::window(i, tails, None);
            if i >= 6 {
                super::relay::window(8 + i, tails, Some(&mut proofs[i - 6]));
            }
        }
        feed();
    }
    for (i, bin) in slos_rt::relay::TONES.into_iter().enumerate() {
        handoff::synthetic(bin, &mut synthetic[i]);
        super::relay::window(8 + i, tails, None);
        feed();
    }
    super::relay::close();
}
#[cfg(all(
    feature = "bus-lab",
    not(any(feature = "cycle-lab", feature = "handoff-lab", feature = "domain-lab"))
))]
pub fn buses() -> [[u32; 17]; 32] {
    core::array::from_fn(|i| {
        capture(
            if i < 16 { 1024 } else { 4096 },
            3,
            true,
            15,
            70 + (i % 16) as u32,
        )
    })
}
#[cfg(all(feature = "gate-lab", not(feature = "bus-lab")))]
mod receiver;
#[cfg(feature = "sense-lab")]
mod sense;
#[cfg(feature = "sense-lab")]
#[cfg(not(feature = "gate-lab"))]
pub fn senses() -> [[u32; 17]; 8] {
    core::array::from_fn(|i| capture(1024, 3, true, 15, 12 + i as u32))
}
#[cfg(all(feature = "gate-lab", not(feature = "bus-lab")))]
pub fn gates() -> [[u32; 17]; 26] {
    // Reset, clock on/off, reset. Then recheck all routes with RX clock
    // on, and reset before leaving startup. No live host controls.
    core::array::from_fn(|i| {
        let profile = i as u32 + 44;
        let source = if (52..=67).contains(&profile) {
            profile - 52
        } else {
            15
        };
        capture(1024, 3, true, source, profile)
    })
}
#[cfg(feature = "domain-lab")]
pub fn domains(phase: usize, rows: &mut [[u32; 17]], mut feed: impl FnMut()) {
    use slos_rt::c6_domain::{RECORDS, WORDS, plan};
    assert_eq!(rows.len(), 3 * RECORDS);
    for (i, dst) in rows.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let (mode, gate, n) = plan(phase, i).unwrap();
        let [summary, trial, energy] = dst;
        *summary = capture(WORDS, 0, true, 15, mode, (gate, n, trial, energy));
        trial[16] = phase as u32;
        feed();
    }
}
fn capture(
    count: usize,
    divider: u32,
    fe: bool,
    source: u32,
    mode: u32,
    #[cfg(feature = "domain-lab")] experiment: (u32, u32, &mut [u32; 17], &mut [u32; 17]),
    #[cfg(feature = "handoff-lab")] relay: &mut [u32; 17],
    #[cfg(feature = "handoff-lab")] extra_reports: (&mut [u32; 17], &mut [u32; 17], &mut [u32; 17]),
) -> [u32; 17] {
    // SAFETY: startup in an exclusive RAM image. This board owns all
    // four banks and no modem driver or ADC runs yet. The optional LP worker only accesses LP RAM.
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
        panic!("bank or clocks already in use");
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
    #[cfg(feature = "clock-lab")]
    let extra = match mode {
        4 => extra | 0x18_0000,
        5 | 6 => extra | 0xf8_0000,
        9 => extra & !0x1ff,
        10 => extra & !0x7800,
        11 => extra & !0x79ff,
        _ => extra,
    };
    #[cfg(feature = "sense-lab")]
    let extra = if matches!(mode,14..=17|44..=85) {
        extra | 0xf8_0000
    } else {
        extra
    };
    const MUX: u32 = 1 << 21;
    let selected = if matches!(mode, 6 | 7) {
        base & !MUX
    } else {
        base | MUX
    };
    let active = selected | ENABLE;
    // SAFETY: preserve unselected bits. Restore these fields in reverse order.
    unsafe {
        map.modify(|_, w| w.bits(states | MAP));
        aux.modify(|_, w| w.bits(old | extra));
        clocks.modify(|_, w| w.bits(selected));
        clocks.modify(|_, w| w.bits(active));
    }
    assert_eq!(map.read().bits(), states | MAP);
    assert_eq!(aux.read().bits(), old | extra);
    assert_eq!(clocks.read().bits(), active);
    // SAFETY: HP startup only. RFRX_PBUS is the only changed analog bus gate.
    let pmu = unsafe { &*esp32c6::PMU::ptr() };
    let rf = pmu.rf_pwc();
    let power = rf.read().bits();
    let force = sys.clk_conf1_force_on();
    let fo = force.read().bits();
    if mode != 0 {
        assert_eq!(power & (1 << 28), 0, "TX bus in use");
        force.modify(|_, w| unsafe { w.bits(fo | extra) });
        assert_eq!(force.read().bits(), fo | extra);
    }
    if matches!(mode, 2 | 16 | 17) {
        assert_eq!(power & (1 << 29), 0, "RX gate already active");
        rf.modify(|_, w| w.xpd_rfrx_pbus().set_bit());
        assert_eq!(rf.read().bits(), power | (1 << 29));
        let t = now();
        while now() - t < 50 {
            core::hint::spin_loop()
        }
    }
    #[cfg(feature = "gate-lab")]
    if matches!(mode, 44 | 50 | 68 | 70..=85) {
        let rst = sys.modem_rst_conf();
        let old = rst.read().bits();
        assert!(!rst.read().rst_fe().bit());
        assert_eq!(rf.read().bits() >> 28 & 3, 0);
        rst.modify(|_, w| w.rst_fe().set_bit());
        assert!(rst.read().rst_fe().bit());
        let t = now();
        while now() - t < 2 {
            core::hint::spin_loop()
        }
        rst.modify(|_, w| w.rst_fe().clear_bit());
        assert_eq!(rst.read().bits(), old);
        let t = now();
        while now() - t < 10 {
            core::hint::spin_loop()
        }
    }
    let prev = read(CTRL);
    let lanes = read(LANES);
    let src = read(SOURCE);
    let mut row = [0; 17];
    #[cfg(feature = "path-lab")]
    {
        row[12] = read(0x600a_20b4) & 1;
        row[13] = u32::from(fe) + mode;
        row[14] = rf.read().bits() >> 28;
        row[15] = u32::from(pmu.clk_state0().read().icg_modem_code_state().bits());
        row[16] = sys.modem_rst_conf().read().bits() & 0x4100;
    }
    #[cfg(feature = "clock-lab")]
    {
        assert_eq!(sys.modem_rst_conf().read().bits() & 0x8000_4100, 0);
        assert_eq!(aux.read().bits(), extra);
        assert_eq!(force.read().bits(), extra);
        row[12] = mode;
        row[13] = aux.read().bits();
        row[14] = force.read().bits();
        row[15] = clocks.read().bits();
        row[16] = adc::snapshot();
    }
    #[cfg(all(feature = "sense-lab", not(feature = "gate-lab")))]
    row[12..].copy_from_slice(&sense::measure(mode));
    #[cfg(feature = "bus-lab")]
    let receiver = {
        if bus::powered(mode) {
            rf.modify(|_, w| w.xpd_rfrx_pbus().set_bit());
            assert_eq!(rf.read().bits(), power | (1 << 29));
            bus::delay(50);
        }
        bus::Receiver::start(mode, &mut row)
    };
    #[cfg(all(feature = "gate-lab", not(feature = "bus-lab")))]
    let receiver = receiver::Receiver::start(mode, &mut row);
    #[cfg(feature = "domain-lab")]
    let (gate, n, trial, energy) = experiment;
    let order = (lanes & !0x1ffffff) | (1 << 6) | (2 << 12) | (3 << 18);
    let route = (src & !0x78000) | (source << 15);
    if prev & (ENABLE | TRIGGER | DONE) != 0 {
        panic!("dump already running")
    }
    write(LANES, order);
    write(SOURCE, route);
    #[cfg(feature = "handoff-lab")]
    {
        assert_eq!((count, divider, source), (WORDS, 3, 15));
        assert_eq!(read(LANES), order);
        assert_eq!(read(SOURCE) & 0x78000, 15 << 15);
        let (contrast, clock, latch) = extra_reports;
        handoff::transfer(owner, &mut row, relay, clock);
        sense::contrast(mode, contrast);
        sense::latch(mode, latch);
    }
    #[cfg(not(feature = "handoff-lab"))]
    {
        let circular = cfg!(feature = "cycle-lab");
        let config = count as u32 | (divider << 15) | (u32::from(circular) << 17);
        #[cfg(feature = "cycle-lab")]
        let mut advance = [0; 4];
        write(CTRL, config | DONE);
        let ready = read(CTRL);
        row[0] = 1;
        row[1] = ready;
        row[2] = read(LANES);
        row[3] = read(SOURCE);
        if ready & 0x7ffff == config
            && row[2] == order
            && (row[3] ^ route) & (if circular { !0x3fff } else { u32::MAX }) == 0
        {
            fence(SeqCst);
            // SAFETY: only bank 2, no RAM access until the owner is returned.
            bank.modify(|_, w| unsafe { w.sram_usage().bits(4) });
            fence(SeqCst);
            assert_eq!(bank.read().bits(), owner | 0x400);
            #[cfg(feature = "domain-lab")]
            let sampling = sense::domain::Window::arm(mode, gate, n, trial);
            let t = now();
            write(CTRL, config | ENABLE);
            let done = if circular {
                #[cfg(feature = "cycle-lab")]
                {
                    advance = cycle::track(t);
                }
                #[cfg(feature = "cycle-lab")]
                {
                    advance[0] == 8
                }
                #[cfg(not(feature = "cycle-lab"))]
                {
                    unreachable!()
                }
            } else {
                write(CTRL, config | ENABLE | TRIGGER);
                write(CTRL, config | ENABLE);
                #[cfg(feature = "domain-lab")]
                {
                    sampling.poll(t, trial)
                }
                #[cfg(not(feature = "domain-lab"))]
                loop {
                    if read(CTRL) & DONE != 0 {
                        break true;
                    }
                    if now() - t >= 2000 {
                        break false;
                    }
                }
            };
            #[cfg(not(feature = "domain-lab"))]
            {
                row[4] = (now() - t) as u32;
            }
            #[cfg(feature = "domain-lab")]
            {
                row[4] = trial[8];
            }
            write(CTRL, 0);
            assert_eq!(read(CTRL) & (ENABLE | TRIGGER), 0);
            fence(SeqCst);
            bank.modify(|_, w| unsafe { w.sram_usage().bits(0) });
            fence(SeqCst);
            assert_eq!(bank.read().bits(), owner);
            row[0] = if done { 3 } else { 2 };
        }
    }
    write(CTRL, DONE);
    write(CTRL, prev & !DONE);
    write(SOURCE, src);
    write(LANES, lanes);
    let mask = if cfg!(any(feature = "cycle-lab", feature = "handoff-lab")) {
        !0x3fff
    } else {
        u32::MAX
    };
    assert_eq!(read(SOURCE) & mask, src & mask);
    assert_eq!(read(LANES), lanes);
    assert_eq!(read(CTRL) & !DONE, prev & !DONE);
    #[cfg(feature = "gate-lab")]
    receiver.restore();
    #[cfg(feature = "bus-lab")]
    if bus::powered(mode) {
        rf.modify(|_, w| w.xpd_rfrx_pbus().clear_bit());
    }
    if matches!(mode, 2 | 16 | 17) {
        rf.modify(|_, w| w.xpd_rfrx_pbus().clear_bit());
    }
    if mode != 0 {
        force.modify(|_, w| unsafe { w.bits(fo) });
    }
    assert_eq!(rf.read().bits(), power);
    assert_eq!(force.read().bits(), fo);
    // SAFETY: restore just the digital clocks used during this startup.
    unsafe {
        clocks.modify(|_, w| w.bits(selected));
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
    #[cfg(feature = "handoff-lab")]
    handoff::finish(&mut row);
    #[cfg(not(feature = "handoff-lab"))]
    {
        #[cfg(feature = "bus-lab")]
        let mut spans = [(511_i32, -512_i32); 2];
        let mut summary = Window::default();
        #[cfg(feature = "cycle-lab")]
        let stats = {
            // SAFETY: engine stopped, HP owns the entire bank again, no concurrent access.
            let words = unsafe { &*ptr.add(2 * WORDS).cast::<[u32; WORDS]>() };
            slos_rt::c6_signal::moments(words)
        };
        #[cfg(feature = "domain-lab")]
        {
            // SAFETY: writer is disabled and the HP bank has been released.
            let words = unsafe { core::slice::from_raw_parts(ptr.add(2 * WORDS), count) };
            sense::domain::stats(words, trial, energy);
        }
        for i in 0..4 * WORDS {
            // SAFETY: HP owns all four banks again. Discard every raw word.
            let word = unsafe { ptr.add(i).read_volatile() };
            if (2 * WORDS..2 * WORDS + count).contains(&i) {
                row[11] += u32::from(word != MARK && word >> 20 != 0);
                #[cfg(feature = "bus-lab")]
                for (lane, (lo, hi)) in spans.iter_mut().enumerate() {
                    let value = i32::from(signed10(word >> (10 * lane)));
                    *lo = (*lo).min(value);
                    *hi = (*hi).max(value);
                }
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
        #[cfg(feature = "bus-lab")]
        for (lane, (lo, hi)) in spans.into_iter().enumerate() {
            // Low half retains monitor min/max. Saturate each span at 255 codes.
            row[16] |= ((hi - lo).min(255) as u32) << (16 + lane * 8);
        }
        row[5..10].copy_from_slice(&[
            summary.written,
            summary.changes[0],
            summary.changes[1],
            summary.rails,
            summary.nonzero,
        ]);
        assert_eq!(row[10], 0, "write outside requested window");
        match row[0] {
            2 => assert_eq!(row[5], 0, "partial write on timeout"),
            3 => assert_eq!(row[5], count as u32, "short window"),
            _ => panic!("invalid route configuration"),
        }
        #[cfg(feature = "cycle-lab")]
        {
            assert_eq!(row[8], 0);
            assert_eq!(row[11], 0);
            let flags = 16
                | (u32::from(!matches!(mode, 70 | 85)) * 96)
                | (u32::from(matches!(mode, 77..=83)) << 28)
                | (u32::from(matches!(mode, 78..=83)) << 27);
            assert_eq!(row[13], flags);
            assert!(advance[3] < 1024, "unobserved cursor interval");
            assert_eq!(row[16] & 65535, 0x7f7f);
            assert!((2000..=2010).contains(&row[14]));
            row = [
                mode, divider, row[15], advance[0], advance[1], advance[2], advance[3], row[9],
                row[6], row[7], stats[0], stats[1], stats[2], stats[3], stats[4], stats[5],
                stats[6],
            ];
        }
    }
    row
}
