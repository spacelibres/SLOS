//! Exclusive C6 HP startup. Digital MAC and optional receive front end. No TX or RF calibration. Only synth-lab changes the divider.
#[cfg(feature = "analog6-lab")]
mod analog;
#[cfg(feature = "bbseq6-lab")]
mod bbseq;
#[cfg(feature = "sync6-lab")]
mod counters;
#[cfg(feature = "bbread6-lab")]
mod digital;
#[cfg(feature = "phy-lab")]
mod front;
#[cfg(feature = "iqctrl6-lab")]
mod iq;
#[cfg(feature = "live6-lab")]
pub(crate) mod live;
#[cfg(feature = "free6-lab")]
mod modem;
#[cfg(feature = "pbus6-lab")]
mod pbus;
#[cfg(feature = "queue6-lab")]
mod queue;
mod rx;
#[cfg(feature = "ref6-lab")]
mod snapshot;
#[cfg(any(feature = "stream6-lab", feature = "speed6-lab", feature = "edge6-lab"))]
mod stream;
#[cfg(feature = "sync6-lab")]
mod sync;
#[cfg(feature = "synth-lab")]
mod synth;
#[cfg(feature = "rfpath6-lab")]
pub(crate) use synth::rfpath::initial;
#[cfg(feature = "tap6-lab")]
mod tap;
const COUNT: usize = if cfg!(feature = "phy-lab") { 4 } else { 2 };
use crate::now;
use core::sync::atomic::{Ordering::SeqCst, fence};
use slos_rt::c6_queue::{OFFSET_MASK, REGION, completions};

const MAC: usize = 0x600a_4000;
const READY: usize = 0xddc;
const EVENTS: usize = 0xc48;
const RX_CTL: usize = 0x080;
const RX_BASE: usize = 0x084;
const RX_NEXT: usize = 0x088;
const RX_LAST: usize = 0x08c;
const LAST_REGION: usize = 0xc70;
const GATES: u32 = 0x00f9_ffff;
fn read(off: usize) -> u32 {
    // SAFETY: fixed aligned offsets with MAC and APB clocks running.
    unsafe { core::ptr::without_provenance::<u32>(MAC + off).read_volatile() }
}
fn write(off: usize, v: u32) {
    // SAFETY: private controls only. Never use an address from USB.
    unsafe { core::ptr::without_provenance_mut::<u32>(MAC + off).write_volatile(v) }
    fence(SeqCst);
}
fn delay(us: u64) {
    let t = now();
    while now() - t < us {
        core::hint::spin_loop()
    }
}
fn pulse(sys: &esp32c6::modem_syscon::RegisterBlock) -> bool {
    let rst = sys.modem_rst_conf();
    let old = rst.read().bits();
    rst.modify(|_, w| w.rst_wifimac().set_bit());
    let held = rst.read().rst_wifimac().bit();
    delay(4);
    rst.modify(|_, w| w.rst_wifimac().clear_bit());
    delay(20);
    held && rst.read().bits() == old
}

type Sys = esp32c6::modem_syscon::RegisterBlock;
const WIDTH: usize = if cfg!(feature = "split6-lab") {
    236 + 18 * 24 + 28 * 32 + 14 + 9
} else if cfg!(feature = "live6-lab") {
    245 + slos_rt::c6_live::TICKS.len() * slos_rt::c6_live::WORDS
        + 23
        + (cfg!(feature = "free6-lab") as usize) * slos_rt::c6_clock::WORDS
        + (cfg!(feature = "analog6-lab") as usize) * slos_rt::c6_analog::WINDOW
        + (cfg!(feature = "index6-lab") as usize) * slos_rt::c6_index::WORDS
        + (cfg!(any(feature = "bbadc6-lab", feature = "pace6-lab")) as usize)
            * slos_rt::c6_bbadc::WORDS
        + (cfg!(feature = "rfpath6-lab") as usize) * 2 * slos_rt::c6_rfpath::WORDS
        + (cfg!(feature = "bbseq6-lab") as usize) * slos_rt::c6_bbseq::WORDS
        + (cfg!(feature = "bbread6-lab") as usize) * slos_rt::c6_digital::WINDOW
        + (cfg!(feature = "iqctrl6-lab") as usize) * slos_rt::c6_iq_trial::WORDS
        + (cfg!(feature = "gaincode6-lab") as usize) * slos_rt::c6_gain_plan::WINDOW
        + (cfg!(feature = "pbus6-lab") as usize) * slos_rt::c6_pbus::WINDOW
        + (cfg!(feature = "track6-lab") as usize) * slos_rt::c6_agc_watch::WORDS
        + (cfg!(feature = "sdm6-lab") as usize) * slos_rt::c6_synth::sdm::WORDS
        + (cfg!(feature = "noise6-lab") as usize) * slos_rt::c6_noise::WORDS
        + (cfg!(any(
            feature = "stream6-lab",
            feature = "speed6-lab",
            feature = "edge6-lab"
        )) as usize)
            * slos_rt::c6_stream::WORDS
        + (cfg!(feature = "edge6-lab") as usize) * slos_rt::c6_edge::WORDS
} else if cfg!(feature = "sync6-lab") {
    236 + 4 + 5 * cfg!(feature = "ckgen6-lab") as usize + 23
} else if cfg!(feature = "quiet6-lab") {
    236 + 23
} else if cfg!(feature = "tap6-lab") {
    236 + 18 * 22
} else if cfg!(feature = "meter6-lab") {
    236
} else if cfg!(feature = "cold6-lab") {
    100
} else if cfg!(feature = "ref6-lab") {
    88
} else if cfg!(feature = "table6-lab") {
    178
} else if cfg!(feature = "gain-lab") {
    162
} else if cfg!(feature = "synth-lab") {
    50
} else {
    26
};
#[cfg(feature = "phy-lab")]
fn state() -> u32 {
    let value = front::sample();
    if cfg!(any(feature = "gain-lab", feature = "ref6-lab")) {
        value & 0x1ff
    } else {
        value
    }
}
type Row = [u32; WIDTH];
#[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
pub(crate) const DETAIL: usize = WIDTH - 23;
// The automatic gain variant omits all manual selector records.
// Both new modes append the ADC receipt after the capture statistics.
#[cfg(any(feature = "stream6-lab", feature = "speed6-lab", feature = "edge6-lab"))]
pub(crate) const FLOW_BASE: usize = if cfg!(any(feature = "speed6-lab", feature = "edge6-lab")) {
    383
} else {
    slos_rt::c6_stream::BASE
};
#[cfg(any(feature = "bbadc6-lab", feature = "pace6-lab"))]
pub(crate) const ADC_BASE: usize = DETAIL - slos_rt::c6_bbadc::WORDS;
#[cfg(any(feature = "speed6-lab", feature = "pace6-lab"))]
const _: () = assert!(FLOW_BASE + slos_rt::c6_stream::WORDS == ADC_BASE);
#[cfg(feature = "edge6-lab")]
pub(crate) const EDGE_BASE: usize = FLOW_BASE + slos_rt::c6_stream::WORDS;
#[cfg(feature = "edge6-lab")]
const _: () = assert!(EDGE_BASE + slos_rt::c6_edge::WORDS == ADC_BASE);
fn idle() -> bool {
    read(READY) == 0
        && read(RX_CTL) == 0x8000_0000
        && read(RX_BASE) == 0x800000
        && read(RX_NEXT) == 0
        && read(RX_LAST) == 0
        && read(LAST_REGION) == REGION
        && read(EVENTS) == 0
}
fn request_ready(r: &mut Row) {
    write(READY, 2);
    let t = now();
    while read(READY) & 1 == 0 && now() - t < 1000 {
        core::hint::spin_loop();
    }
    r[4] = read(READY);
    r[5] = (now() - t) as u32;
}
fn run(
    sys: &Sys,
    bank: usize,
    r: &mut Row,
    target: &[u8],
    _reference: u32,
    _feed: &mut impl FnMut(),
) {
    if !pulse(sys) || !idle() {
        return;
    }
    // RX defaults to enabled on reset. Stop before preparing or publishing memory.
    write(RX_CTL, 0);
    if read(RX_CTL) != 0 {
        return;
    }
    r[3] = 1;
    #[cfg(feature = "bbseq6-lab")]
    bbseq::capture(sys, r, 0);
    #[cfg(feature = "sync6-lab")]
    sync::prepare(sys, r);
    #[cfg(feature = "bbseq6-lab")]
    bbseq::capture(sys, r, 1);
    #[cfg(feature = "split6-lab")]
    {
        front::split::untuned(sys, r);
        _feed();
    }
    #[cfg(not(feature = "tap6-lab"))]
    let chain = rx::Chain::prepare(bank);
    // Both operations finish before FE startup. In buf6 both active
    // windows wait for READY. In ready6 only the second does.
    #[cfg(feature = "ready6-lab")]
    if queue::ready_first(r) {
        request_ready(r);
        assert_eq!(r[4], 1);
    }
    #[cfg(feature = "queue6-lab")]
    let pending = queue::Pending::publish(chain.address() & 0xfffff, r);
    #[cfg(feature = "ready6-lab")]
    if !queue::ready_first(r) {
        request_ready(r);
    }
    #[cfg(feature = "phy-lab")]
    let frontend = front::Front::start(sys, r[20] == 1, bank == 0);
    #[cfg(feature = "bbseq6-lab")]
    bbseq::capture(sys, r, 2);
    #[cfg(feature = "split6-lab")]
    {
        front::split::gate(sys, r);
        _feed();
    }
    #[cfg(feature = "synth-lab")]
    let radio = synth::Radio::enter(r[20] == 1, &mut r[26..], _reference);
    #[cfg(feature = "split6-lab")]
    front::split::record(sys, r, 8);
    #[cfg(feature = "gain-lab")]
    if r[20] == 1 {
        front::gain::begin(&mut r[50..], bank == 0);
    }
    #[cfg(feature = "table6-lab")]
    let limits = if r[20] == 1 {
        front::gain::bank::start(&mut r[50..], bank == 0)
    } else {
        None
    };
    #[cfg(feature = "quiet6-lab")]
    if r[20] == 1 {
        #[cfg(feature = "direct6-lab")]
        {
            r[50..53].copy_from_slice(&frontend.setup);
            r[53] = front::sample() >> 9;
        }
        #[cfg(feature = "auto6-lab")]
        {
            r[157..160].copy_from_slice(&frontend.gates);
            r[160] = state();
        }
        let frontend_untouched = r[50] == 0;
        front::automatic(
            &mut r[DETAIL..DETAIL + 8],
            !cfg!(feature = "direct6-lab") && bank == 0,
            cfg!(feature = "auto6-lab") && frontend_untouched,
        );
    }
    #[cfg(all(feature = "ref6-lab", not(feature = "quiet6-lab")))]
    if r[20] == 1 {
        #[cfg(feature = "meter6-lab")]
        front::meter::sweep(&mut r[100..]);
        front::reference(&mut r[50..54]);
        #[cfg(feature = "split6-lab")]
        front::meter::release(r[88] == 6, &mut r[1564..1572]);
    }
    #[cfg(feature = "split6-lab")]
    front::split::record(sys, r, 9);
    #[cfg(feature = "cold6-lab")]
    let path = front::path::Path::apply(
        sys,
        match r[88] {
            6..=12 => 5,
            13..=17 => 3,
            18..=24 => 5,
            p => p,
        },
    );
    #[cfg(feature = "auto6-lab")]
    {
        r[161] = r[DETAIL + 3];
        r[162] = r[DETAIL + 6];
        r[163] = state();
        r[167] = front::sample() >> 9;
    }
    #[cfg(feature = "meter6-lab")]
    let mut meter = front::meter::Meter::prepare(&mut r[100..116]);
    #[cfg(feature = "split6-lab")]
    front::split::clock(sys, r);
    #[cfg(all(feature = "tap6-lab", not(feature = "split6-lab")))]
    let chain = {
        assert_eq!([read(RX_CTL), read(RX_NEXT), read(RX_LAST)], [0; 3]);
        tap::measure(sys, &mut r[236..]);
        rx::Chain::prepare(bank)
    };
    #[cfg(not(feature = "ready6-lab"))]
    request_ready(r);
    #[cfg(feature = "auto6-lab")]
    {
        r[164] = state();
        r[168] = front::sample() >> 9;
    }
    #[cfg(feature = "split6-lab")]
    let chain = {
        assert_eq!(r[4], 1);
        for stage in 15..18 {
            front::split::record(sys, r, stage);
        }
        rx::Chain::prepare(bank)
    };
    #[cfg(feature = "queue6-lab")]
    let can_arm = pending.configure(r);
    #[cfg(not(feature = "queue6-lab"))]
    let can_arm = read(RX_NEXT) == 0;
    #[cfg(feature = "index6-lab")]
    let index = front::index::Index::enter(r);
    #[cfg(feature = "ckgen6-lab")]
    let clock = sync::Clock::enter(r);
    #[cfg(feature = "gaincode6-lab")]
    let held = front::HeldRx::begin(r[88]);
    #[cfg(feature = "rfsel6-lab")]
    let can_arm = can_arm && front::HeldRx::fault() == 0;
    #[cfg(feature = "free6-lab")]
    let overrides = modem::Override::enter(sys, r);
    #[cfg(all(
        feature = "bbadc6-lab",
        not(any(feature = "speed6-lab", feature = "edge6-lab"))
    ))]
    let adc = synth::bbadc::Adc::enter(r);
    #[cfg(feature = "rfpath6-lab")]
    synth::rfpath::observe(r, false);
    #[cfg(feature = "hold6-lab")]
    let held = front::HeldRx::begin(r[88]);
    #[cfg(feature = "bbseq6-lab")]
    let can_arm = can_arm && r[4] == 1 && read(EVENTS) == 0 && bbseq::prepare(sys, r);
    #[cfg(feature = "iqctrl6-lab")]
    let correction = if can_arm && r[4] == 1 && read(EVENTS) == 0 {
        iq::Receiver::enter(sys, r)
    } else {
        None
    };
    #[cfg(feature = "iqctrl6-lab")]
    let can_arm = can_arm && (r[20] == 0 || correction.is_some());
    #[cfg(feature = "noise6-lab")]
    let prepared = can_arm && r[4] == 1 && read(EVENTS) == 0;
    #[cfg(feature = "noise6-lab")]
    let mut owned = 0;
    #[cfg(feature = "noise6-lab")]
    let can_arm = prepared && front::noise::start(r, &mut owned);
    #[cfg(any(feature = "stream6-lab", feature = "speed6-lab", feature = "edge6-lab"))]
    let mut capture = (can_arm && r[4] == 1 && read(EVENTS) == 0)
        .then(|| stream::Capture::prepare(sys, bank, chain.address(), r));
    // Do not touch the ADC divider on a failed capture preflight.
    #[cfg(any(feature = "speed6-lab", feature = "pace6-lab", feature = "edge6-lab"))]
    let can_arm = capture.is_some();
    #[cfg(any(feature = "speed6-lab", feature = "pace6-lab", feature = "edge6-lab"))]
    let adc = if can_arm {
        synth::bbadc::Adc::enter(r)
    } else {
        None
    };
    #[cfg(feature = "edge6-lab")]
    let can_arm = can_arm && front::edge::start(r);
    if r[4] == 1 && can_arm && read(EVENTS) == 0 {
        let ptr = chain.address() & 0xfffff;
        #[cfg(not(feature = "queue6-lab"))]
        write(RX_BASE, 0x800000 | ptr);
        r[6] = read(RX_BASE);
        delay(5);
        r[7] = read(RX_NEXT);
        if r[6] == 0x800000 | ptr && (r[7] == 0 || r[7] == ptr) {
            #[cfg(feature = "sync6-lab")]
            sync::sample(sys, r, false);
            write(RX_CTL, 1);
            delay(10);
            if read(RX_CTL) == 0 {
                write(RX_CTL, 0x80000000);
            }
            delay(10);
            r[8] = read(RX_CTL);
            r[9] = read(RX_NEXT);
            #[cfg(feature = "queue6-lab")]
            {
                r[176] = pending.observe();
                #[cfg(feature = "ready6-lab")]
                queue::checkpoint(r, 1);
            }
            if r[8] == 0x80000000 && r[9] == ptr {
                #[cfg(feature = "phy-lab")]
                {
                    r[21] = state();
                }
                #[cfg(feature = "phy-lab")]
                let mut next_check = 500;
                #[cfg(feature = "meter6-lab")]
                let mut ends = {
                    let fixed = (cfg!(feature = "hold6-lab") && r[88] == 24)
                        || (cfg!(feature = "gaincode6-lab") && matches!(r[88], 23 | 24));
                    let tracking = slos_rt::c6_agc_watch::release(crate::MODE, r[88]);
                    front::meter::Ends::new(&mut r[231..], fixed, tracking)
                };
                let start = now();
                while now() - start < 250_000 {
                    #[cfg(any(
                        feature = "stream6-lab",
                        feature = "speed6-lab",
                        feature = "edge6-lab"
                    ))]
                    if let Some(c) = &mut capture {
                        c.poll(start, r);
                    }
                    #[cfg(feature = "meter6-lab")]
                    ends.poll((now() - start) as u32, &mut r[231..]);
                    #[cfg(feature = "meter6-lab")]
                    meter.poll((now() - start) as u32, &mut r[116..152]);
                    #[cfg(feature = "phy-lab")]
                    if now() - start >= next_check {
                        #[cfg(feature = "ckgen6-lab")]
                        if !clock.observe(r) {
                            break;
                        }
                        #[cfg(feature = "free6-lab")]
                        if !overrides.poll(sys, r) {
                            break;
                        }
                        #[cfg(feature = "index6-lab")]
                        if index.as_ref().is_some_and(|x| !x.poll(r)) {
                            break;
                        }
                        #[cfg(any(feature = "bbadc6-lab", feature = "pace6-lab"))]
                        if adc.as_ref().is_some_and(|s| !s.poll(r)) {
                            break;
                        }
                        #[cfg(feature = "bbseq6-lab")]
                        if !bbseq::poll(sys, r) {
                            break;
                        }
                        #[cfg(feature = "iqctrl6-lab")]
                        if correction.as_ref().is_some_and(|x| !x.poll(r)) {
                            break;
                        }
                        #[cfg(feature = "edge6-lab")]
                        if !front::edge::poll(r) {
                            break;
                        }
                        if state() != r[21] {
                            break;
                        }
                        #[cfg(feature = "gain-lab")]
                        if r[20] == 1 {
                            front::gain::observe(&mut r[50..]);
                            #[cfg(feature = "table6-lab")]
                            if let Some(l) = &limits {
                                l.observe(&mut r[162..]);
                            }
                            #[cfg(feature = "synth-lab")]
                            if r[25] % 25 == 12 {
                                let bucket = synth::window();
                                r[156 + bucket] += 1;
                            }
                        }
                        #[cfg(feature = "ref6-lab")]
                        if r[20] == 1 && matches!(r[25], 50 | 125 | 200) {
                            let offset = 54 + (r[25] as usize - 50) / 75 * snapshot::WIDTH;
                            let sample = snapshot::sample((now() - start) as u32);
                            r[offset..offset + snapshot::WIDTH].copy_from_slice(&sample);
                        }
                        #[cfg(feature = "live6-lab")]
                        live::observe(r, start, ptr);
                        #[cfg(feature = "cold6-lab")]
                        {
                            let end = read(0xa8) >> 16;
                            let stats = (read(0x30c) & 0xffff0000) | (read(0x358) & 0xffff);
                            r[96] |= end;
                            r[97] |= stats;
                            r[98] += u32::from(read(RX_NEXT) != ptr);
                            r[99] += u32::from(read(RX_LAST) & OFFSET_MASK != 0);
                            path.observe(
                                sys,
                                &mut r[92..96],
                                #[cfg(feature = "free6-lab")]
                                overrides.expected,
                            );
                            #[cfg(feature = "meter6-lab")]
                            meter.observe(&mut r[100..116]);
                        }
                        r[25] += 1;
                        next_check += 1000;
                    }
                    #[cfg(feature = "direct6-lab")]
                    {
                        let next = read(RX_NEXT);
                        let last = read(RX_LAST) & OFFSET_MASK;
                        let events = read(EVENTS);
                        r[11] |= events;
                        let tick = (now() - start) as u32 + 1;
                        for (slot, seen) in
                            r[152..155]
                                .iter_mut()
                                .zip([next != ptr, last != 0, events != 0])
                        {
                            if *slot == 0 && seen {
                                *slot = tick;
                            }
                        }
                        r[155] += 1;
                    }
                    #[cfg(not(feature = "direct6-lab"))]
                    {
                        r[11] |= read(EVENTS);
                    }
                    if r[11] & (1 << 7) != 0 {
                        break;
                    }
                }
                r[10] = (now() - start) as u32;
                r[11] |= read(EVENTS);
                #[cfg(feature = "direct6-lab")]
                {
                    r[156] = front::sample() >> 9;
                }
                #[cfg(feature = "phy-lab")]
                {
                    r[22] = state();
                }
            }
        }
    }
    #[cfg(feature = "queue6-lab")]
    {
        r[177] = pending.observe();
        #[cfg(feature = "ready6-lab")]
        queue::checkpoint(r, 2);
    }
    // READY stays asserted after withdrawing the request. Reset MAC and
    // verify the empty descriptor registers before accessing the buffers.
    write(RX_CTL, 0);
    delay(10);
    if read(RX_CTL) == 0 {
        r[3] |= 2;
        // A frame can complete between the last poll and clearing RX_CTL.
        // Sample only the documented projections used by the RX helper.
        // Never dereference either value. Preserve the failure if unstable.
        let sample = || {
            [
                read(RX_NEXT),
                read(RX_LAST) & OFFSET_MASK,
                read(LAST_REGION) & !OFFSET_MASK,
                read(EVENTS),
            ]
        };
        let tail = sample();
        fence(SeqCst);
        let check = sample();
        if tail != check || read(RX_CTL) != 0 {
            r[3] |= 4;
        }
        r[12..15].copy_from_slice(&check[..3]);
        r[11] |= tail[3] | check[3];
        #[cfg(feature = "direct6-lab")]
        {
            // No timestamp is available inside the stop interval. The last
            // bucket includes observations made at the stopped boundary.
            let limit = r[10] + 1;
            let seen = [r[12] != r[9], r[13] != 0, r[11] != 0];
            for (slot, observed) in r[152..155].iter_mut().zip(seen) {
                if *slot == 0 && observed {
                    *slot = limit;
                }
            }
        }
    }
    #[cfg(any(feature = "stream6-lab", feature = "speed6-lab", feature = "edge6-lab"))]
    if let Some(c) = &mut capture {
        c.stop(sys, r);
    }
    #[cfg(feature = "noise6-lab")]
    if prepared {
        front::noise::finish(r, owned);
    }
    #[cfg(feature = "iqctrl6-lab")]
    if let Some(c) = correction {
        c.finish(sys, r);
    }
    #[cfg(feature = "bbseq6-lab")]
    bbseq::tail(sys, r);
    #[cfg(feature = "rfpath6-lab")]
    synth::rfpath::observe(r, true);
    #[cfg(any(feature = "bbadc6-lab", feature = "pace6-lab"))]
    if let Some(adc) = adc {
        #[cfg(feature = "edge6-lab")]
        front::edge::finish(r);
        adc.finish(r);
    }
    #[cfg(feature = "queue6-lab")]
    pending.withdraw(r);
    #[cfg(feature = "sync6-lab")]
    sync::sample(sys, r, true);
    #[cfg(feature = "free6-lab")]
    overrides.restore(sys, r);
    #[cfg(any(feature = "hold6-lab", feature = "gaincode6-lab"))]
    held.release();
    #[cfg(feature = "ckgen6-lab")]
    clock.restore(r);
    #[cfg(feature = "index6-lab")]
    if let Some(i) = index {
        i.restore(r);
    }
    #[cfg(feature = "ready6-lab")]
    queue::checkpoint(r, 3);
    #[cfg(feature = "cold6-lab")]
    {
        #[cfg(feature = "meter6-lab")]
        meter.stop(&mut r[100..116]);
        r[91] = u32::from(path.restore(sys));
        #[cfg(feature = "auto6-lab")]
        {
            r[165] = state();
            r[169] = front::sample() >> 9;
        }
    }
    #[cfg(feature = "table6-lab")]
    if let Some(l) = limits {
        l.restore(&mut r[162..]);
    }
    #[cfg(feature = "gain-lab")]
    if r[20] == 1 {
        front::gain::finish(&mut r[50..]);
    }
    #[cfg(feature = "ref6-lab")]
    if r[20] == 1 {
        #[cfg(all(feature = "quiet6-lab", not(feature = "direct6-lab")))]
        {
            // No forced index sweep while receiving. Stop before diagnostic
            // controls, leave all RX-owned memory untouched until MAC reset.
            assert_eq!(read(RX_CTL), 0);
            assert_eq!(r[91], 1);
            front::meter::sweep(&mut r[100..]);
            front::reference(&mut r[50..54]);
        }
        #[cfg(feature = "auto6-lab")]
        {
            assert_eq!(read(RX_CTL), 0);
            assert_eq!(r[91], 1);
        }
        front::end_reference();
    }
    #[cfg(feature = "synth-lab")]
    radio.exit(&mut r[26..]);
    #[cfg(feature = "phy-lab")]
    {
        r[23] = u32::from(frontend.stop());
        #[cfg(feature = "bbseq6-lab")]
        bbseq::capture(sys, r, 12);
        #[cfg(feature = "auto6-lab")]
        {
            r[166] = state();
            r[170] = front::sample() >> 9;
        }
    }
    write(READY, 0);
    delay(10);
    if !pulse(sys) || !idle() {
        return;
    }
    write(RX_CTL, 0);
    if read(RX_CTL) != 0 {
        return;
    }
    #[cfg(feature = "queue6-lab")]
    pending.verify_reset(r);
    r[15] = 1;
    #[cfg(any(feature = "stream6-lab", feature = "speed6-lab", feature = "edge6-lab"))]
    if let Some(c) = capture {
        c.inspect(r);
    }
    let mut status = chain.retire(target);
    // Preserve raw retirement diagnostics for the probe, but never report
    // a classified frame from a torn, inconsistent or damaged chain.
    if r[3] != 3
        || status[2] != 0
        || completions(bank, r[11], r[12], r[13], r[14], status[0]).is_none()
    {
        status[1] = 0;
        status[3..5].fill(0);
        status[9..11].fill(0);
    }
    #[cfg(feature = "beacon6-lab")]
    {
        r[171] = status[10];
    }
    #[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
    {
        r[DETAIL + 15] = r[11];
        r[DETAIL + 16] = status[0] & 3;
        r[DETAIL + 17..DETAIL + 22].copy_from_slice(&status[5..10]);
        r[DETAIL + 22] = status[1] | status[3];
    }
    r[16..19].copy_from_slice(&status[..3]);
    r[24] = status[3];
    #[cfg(feature = "ref6-lab")]
    {
        r[87] = status[4];
    }
    #[cfg(feature = "gain-lab")]
    {
        r[161] = status[4];
    }
}
pub(crate) type Report = [Row; COUNT];
pub(crate) const EMPTY: Report = [[0; WIDTH]; COUNT];

/// Construct the receipt in place. Returning a full report by value can
/// allocate a second stack copy that overlaps the LP image on large labs.
pub fn start(mut feed: impl FnMut(), target: &[u8], rows: &mut Report) {
    // SAFETY: exclusive startup before LP, ADC or timer initialization.
    let (sys, lp, pmu, hp) = unsafe {
        (
            &*esp32c6::MODEM_SYSCON::ptr(),
            &*esp32c6::MODEM_LPCON::ptr(),
            &*esp32c6::PMU::ptr(),
            &*esp32c6::HP_SYS::ptr(),
        )
    };
    debug_assert!(rows.iter().flatten().all(|&x| x == 0));
    let clk = sys.clk_conf1();
    let force = sys.clk_conf1_force_on();
    let initial = clk.read().bits();
    let fo = force.read().bits();
    let map = sys.clk_conf_power_st().read().bits();
    let state = lp.clk_conf_power_st().read().bits();
    let pwr = lp.clk_conf().read().clk_wifipwr_en().bit();
    let reset = sys.modem_rst_conf().read().bits();
    let radio = pmu.rf_pwc().read().bits();
    let owner = hp.sram_usage_conf().read().bits();
    // The vendor reference can leave the Wi-Fi clock group fully gated.
    // Only the comparison image accepts this exact second reset profile.
    let after = cfg!(feature = "ref6-lab")
        && initial == 0xf9f800
        && radio == 0x0c000000
        && map == 0x44666600
        && state == 0x44660000;
    let cold = cfg!(feature = "cold6-lab");
    let clocks_ok = if cold {
        initial == 0 && fo == 0 && radio == 0x0c000000 && map == 0x44666600 && state == 0x44660000
    } else {
        (after || initial == 0xf9fdff) && fo == 0xf97dff
    };
    if !clocks_ok
        || reset != 0
        || radio & 0x3000_0000 != 0
        || owner != 0
        || map & 0x4040_4000 != 0x4040_4000
        || state & 0x4004_0000 != 0x4004_0000
        || !pwr
        || lp.wifi_lp_clk_conf().read().bits() != 1
    {
        #[cfg(feature = "rfsel6-lab")]
        {
            let mut msg = *b"RFSTOP P0000\n";
            msg[8] += match initial {
                0 => 0,
                0xf9fdff => 1,
                0xf9f800 => 2,
                GATES => 3,
                _ => 9,
            };
            msg[9] += match fo {
                0 => 0,
                0xf97dff => 1,
                GATES => 3,
                _ => 9,
            };
            msg[10] +=
                u8::from(radio != 0x0c000000) + 2 * u8::from(reset != 0) + 4 * u8::from(owner != 0);
            msg[11] += u8::from(map != 0x44666600)
                + 2 * u8::from(state != 0x44660000)
                + 4 * u8::from(!pwr || lp.wifi_lp_clk_conf().read().bits() != 1);
            crate::port::stop_diagnostic(msg);
        }

        return;
    }
    for (i, r) in rows.iter_mut().enumerate() {
        r[0] = (i % 2) as u32;
        #[cfg(feature = "phy-lab")]
        {
            r[20] = u32::from(matches!(i, 1 | 2));
        }
        #[cfg(feature = "cold6-lab")]
        {
            let first = if cfg!(feature = "sync6-lab") {
                23
            } else if cfg!(feature = "ready6-lab") {
                21
            } else if cfg!(feature = "queue6-lab") {
                19
            } else if cfg!(feature = "beacon6-lab") {
                17
            } else if cfg!(feature = "swap6-lab") {
                15
            } else if cfg!(feature = "auto6-lab") {
                13
            } else if cfg!(feature = "preset6-lab") {
                11
            } else if cfg!(feature = "direct6-lab") {
                9
            } else if cfg!(feature = "quiet6-lab") {
                7
            } else if cfg!(feature = "split6-lab") {
                5
            } else if cfg!(feature = "agc6-lab") {
                4
            } else if cfg!(feature = "clock6-lab") {
                2
            } else {
                0
            };
            r[88] = if r[20] == 1 {
                first + i as u32 - 1
            } else {
                255
            };
            r[89] = initial;
            r[90] = fo;
        }
        // SAFETY: retain the existing FE and baseband gates. Add MAC
        // enable and force the corresponding digital gates for this run.
        unsafe {
            clk.modify(|_, w| w.bits(initial | GATES));
            force.modify(|_, w| w.bits(fo | GATES));
        }
        delay(20);
        r[1] = clk.read().bits();
        r[2] = force.read().bits();
        if r[1] == GATES && r[2] == GATES {
            run(
                sys,
                i % 2,
                r,
                target,
                if after { 107 } else { 99 },
                &mut feed,
            );
        }
        // SAFETY: exact restoration of the two exclusively owned clock words.
        unsafe {
            force.modify(|_, w| w.bits(fo));
            clk.modify(|_, w| w.bits(initial));
        }
        r[19] = u32::from(
            clk.read().bits() == initial
                && force.read().bits() == fo
                && lp.clk_conf().read().clk_wifipwr_en().bit() == pwr
                && sys.modem_rst_conf().read().bits() == reset
                && pmu.rf_pwc().read().bits() == radio
                && hp.sram_usage_conf().read().bits() == owner,
        );
        #[cfg(any(feature = "speed6-lab", feature = "edge6-lab"))]
        if r[FLOW_BASE + 8..FLOW_BASE + 11] != [1, 0, 0] {
            break;
        }
        #[cfg(feature = "rfsel6-lab")]
        {
            // Do not report an incomplete window as a generic later failure.
            // Index and failed checkpoint only, no payloads or identities.
            let mut failure = front::HeldRx::fault();
            #[cfg(feature = "noise6-lab")]
            {
                use slos_rt::c6_noise::BASE;
                if r[BASE] != r[BASE + 4] || r[BASE + 11] != 0 {
                    failure = 74;
                }
            }
            #[cfg(any(feature = "stream6-lab", feature = "speed6-lab", feature = "edge6-lab"))]
            {
                use self::FLOW_BASE as BASE;
                if r[BASE + 8..BASE + 11] != [1, 0, 0] {
                    failure = 75;
                }
            }
            if failure != 0 {
                let mut msg = *b"RFSTOP E0000\n";
                for b in msg[8..12].iter_mut().rev() {
                    *b += (failure % 10) as u8;
                    failure /= 10;
                }
                crate::port::stop_diagnostic(msg);
                loop {
                    core::hint::spin_loop();
                }
            }
            let checks = [
                r[15] == 1,
                r[18] == 0,
                r[19] == 1,
                r[23] == 1,
                r[91] == 1,
                r[92] == 250,
                r[101] == 1,
            ];
            if let Some(j) = checks.iter().position(|&v| !v) {
                let mut code = *b"RFSTOP W0000\n";
                code[8] += i as u8;
                code[9] += j as u8;
                code[10] += (r[92].min(99) / 10) as u8;
                code[11] += (r[92].min(99) % 10) as u8;
                crate::port::stop_diagnostic(code);
                loop {
                    core::hint::spin_loop();
                }
            }
        }

        #[cfg(feature = "cold6-lab")]
        if r[91] != 1 || r[92] != 250 {
            break;
        }
        #[cfg(feature = "meter6-lab")]
        if r[101] != 1 {
            break;
        }
        if r[15] != 1 || r[18] != 0 || r[19] != 1 || (cfg!(feature = "phy-lab") && r[23] != 1) {
            break;
        }
        feed();
    }
}
