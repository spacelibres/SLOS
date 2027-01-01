//! Frozen in-window observations. Never access DMA-owned memory here.
use super::{EVENTS, OFFSET_MASK, READY, RX_CTL, RX_LAST, RX_NEXT, Row, counters, now, read};
use slos_rt::c6_live::{TICKS, WORDS};
const BEGIN: usize = 245;
const _: () = assert!(
    BEGIN
        + TICKS.len() * WORDS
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
        == super::DETAIL
);

pub(crate) fn row(r: &Row, j: usize) -> &[u32] {
    let p = BEGIN + j * WORDS;
    &r[p..p + WORDS]
}

// Encode only membership in our fixed chain. No address is dereferenced.
fn queue(head: u32) -> u32 {
    let slot = |v| {
        if v == 0 {
            0
        } else if v == head {
            1
        } else if v == head + 32 {
            2
        } else {
            3
        }
    };
    let ready = read(READY) & 3;
    let enabled = u32::from(read(RX_CTL) == 0x8000_0000);
    let next = slot(read(RX_NEXT));
    let last = slot(read(RX_LAST) & OFFSET_MASK);
    ready | (enabled << 2) | (next << 4) | (last << 6)
}

pub(super) fn observe(r: &mut Row, start: u64, head: u32) {
    let Some(j) = TICKS.iter().position(|&tick| tick == r[25]) else {
        return;
    };
    let begin = (now() - start) as u32;
    let q0 = queue(head);
    let e0 = read(EVENTS);
    let (control, values) = counters::project(read);
    #[cfg(feature = "analog6-lab")]
    {
        let a = 343 + j * slos_rt::c6_analog::WORDS;
        r[a..a + slos_rt::c6_analog::WORDS].copy_from_slice(&super::analog::sample());
    }
    #[cfg(feature = "bbread6-lab")]
    {
        use slos_rt::c6_digital::{BASE, WORDS as N};
        const _: () = assert!(
            BASE + slos_rt::c6_digital::WINDOW
                + (cfg!(feature = "pace6-lab") as usize) * slos_rt::c6_bbadc::WORDS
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
                == super::DETAIL
        );
        let k = BASE + j * N;
        r[k..k + N].copy_from_slice(&super::digital::sample());
    }
    #[cfg(feature = "gaincode6-lab")]
    {
        use slos_rt::c6_gain_plan::{BASE, WORDS};
        let k = BASE + j * WORDS;
        let rf = || super::front::read(0x600a_0920) >> 9 & 0x3ffff;
        let bb = || super::front::read(0x600a_0914) & 0x3ffff;
        r[k..k + WORDS].copy_from_slice(&[rf(), bb(), bb(), rf()]);
    }
    #[cfg(feature = "pbus6-lab")]
    {
        use slos_rt::c6_pbus::{BASE, WORDS};
        let k = BASE + j * WORDS;
        r[k..k + WORDS].copy_from_slice(&super::pbus::sample());
    }
    let q1 = queue(head);
    let e1 = read(EVENTS);
    let end = (now() - start) as u32;
    r[11] |= e0 | e1;
    let p = BEGIN + j * WORDS;
    r[p..p + 7].copy_from_slice(&[begin, end, q0, e0, q1, e1, control]);
    r[p + 7..p + WORDS].copy_from_slice(&values);
}
