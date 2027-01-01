//! C6 running counters. Neither a changed counter nor a queue pointer
//! constitutes a returned frame. Only the post-reset audit can accept one.
use crate::{
    c6_reference::{Sample, fields},
    c6_sync,
};

pub const TICKS: [u32; 5] = [0, 50, 125, 200, 249];
pub const WORDS: usize = 17;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub us: [u32; 2],
    pub queue: [u32; 2],
    pub events: [u32; 2],
    pub control: u32,
    pub pairs: [u32; 10],
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Window {
    pub samples: [Reading; 5],
    pub changed: [u32; 4],
    pub ambiguous: [u32; 4],
}

/// NEXT and LAST can move between reads. Bound them separately by the
/// stopped, verified completion count. Do not require an atomic pair.
fn progress(q: u32) -> Option<[u32; 2]> {
    if q & !0xf0 != 5 {
        return None;
    }
    let next = match q >> 4 & 3 {
        1 => 0,
        2 => 1,
        0 => 2,
        _ => return None,
    };
    let last = q >> 6;
    (last <= 2).then_some([next, last])
}

pub fn verify(rows: [&str; 5], i: usize, phy: &str, obs: Option<&[Sample; 3]>) -> Option<Window> {
    if i >= 4 || obs.is_some() != matches!(i, 1 | 2) {
        return None;
    }
    let field = |j| phy.split_ascii_whitespace().nth(j)?.parse::<u32>().ok();
    let elapsed = field(18)?;
    let events = field(19)?;
    let returned = field(24)? & 3;
    let limit = match returned {
        0 => 0,
        1 => 1,
        3 => 2,
        _ => return None,
    };
    if events != if limit == 0 { 0 } else { 1 << 14 } || !(250000..=250100).contains(&elapsed) {
        return None;
    }
    let mut last = [0; 2];
    let mut seen = 0;
    let mut result = Window::default();
    for (j, row) in rows.into_iter().enumerate() {
        let r: [u32; WORDS] = fields(row, "LIVE", 5 * i + j)?;
        let t = TICKS[j] * 1000 + 500;
        if r[0] < t || r[0] > r[1] || r[1] >= t + 500 || r[1] >= elapsed || r[6] > 15 {
            return None;
        }
        if let (Some(samples), 1..=3) = (obs, j) {
            let s = samples[j - 1];
            let count = match s.queue {
                13 => 0,
                29 => 1,
                21 => 2,
                _ => return None,
            };
            if s.us < t || s.us > r[0] || count < last[1] || count > limit {
                return None;
            }
            last[1] = count;
        }
        for [q, e] in [[r[2], r[3]], [r[4], r[5]]] {
            let p = progress(q)?;
            if p[0] < last[0]
                || p[1] < last[1]
                || p[0].max(p[1]) > limit
                || e & !events != 0
                || seen & !e != 0
            {
                return None;
            }
            last = p;
            seen = e;
        }
        let sample = Reading {
            us: [r[0], r[1]],
            queue: [r[2], r[4]],
            events: [r[3], r[5]],
            control: r[6],
            pairs: r[7..].try_into().ok()?,
        };
        if j > 0 {
            let prior = &result.samples[j - 1];
            let (changed, ambiguous) =
                c6_sync::compare(prior.pairs, sample.pairs, prior.control == sample.control)?;
            result.changed[j - 1] = changed;
            result.ambiguous[j - 1] = ambiguous;
        }
        result.samples[j] = sample;
    }
    Some(result)
}
