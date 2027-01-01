//! Reuse a ranking score only when the eleven integer sample positions
//! are identical inside this record and anchor. No inter-frame state.
use super::{Acquisition, Chip, Clock, Error, Q, Timing, decode_ranked, fixed, onset};
const MASK: u32 = (Q as u32) - 1;

#[derive(Clone, Copy)]
struct Plan {
    ppm: i32,
    step: u32,
    thresholds: [u32; 10],
}

const fn plan(ppm: i32) -> Plan {
    let step = ((Q * 16 * ((1_000_000 + ppm) as u64) + 5_500_000) / 11_000_000) as u32;
    let mut thresholds = [0; 10];
    let mut i = 0;
    while i < 10 {
        let cut = Q as u32 - (((i as u32 + 1) * step) & MASK);
        let mut j = i;
        while j > 0 && thresholds[j - 1] > cut {
            thresholds[j] = thresholds[j - 1];
            j -= 1;
        }
        thresholds[j] = cut;
        i += 1;
    }
    // For these nine rates only, all ten changes are distinct. Prove
    // both endpoints of every monotone integer interval at build time.
    let mut key = 0;
    while key <= 10 {
        let lo = if key == 0 { 0 } else { thresholds[key - 1] };
        let hi = if key == 10 { Q as u32 } else { thresholds[key] };
        assert!(lo < hi);
        let mut j = 0;
        while j <= 10 {
            let tap = (16 * j + key as u32) / 11;
            assert!((lo + j * step) >> 20 == tap && (hi - 1 + j * step) >> 20 == tap);
            j += 1;
        }
        key += 1;
    }
    Plan {
        ppm,
        step,
        thresholds,
    }
}
const PLANS: [Plan; 9] = [
    plan(0),
    plan(-100),
    plan(100),
    plan(-200),
    plan(200),
    plan(-50),
    plan(50),
    plan(-150),
    plan(150),
];

#[inline(always)]
fn energy(window: &[Chip; 16], key: usize) -> i32 {
    let z = match key {
        0 => fixed::<0>(window),
        1 => fixed::<1>(window),
        2 => fixed::<2>(window),
        3 => fixed::<3>(window),
        4 => fixed::<4>(window),
        5 => fixed::<5>(window),
        6 => fixed::<6>(window),
        7 => fixed::<7>(window),
        8 => fixed::<8>(window),
        9 => fixed::<9>(window),
        _ => fixed::<10>(window),
    };
    super::super::dot(z, z)
}

pub(super) fn rank(body: &[Chip]) -> Result<([Timing; 3], u32), Error> {
    let symbols = (body.len() / 16).min(192 + 8 * 1504);
    if symbols < 191 {
        return Err(Error::Truncated);
    }
    let mut scores = [0i32; 27];
    let mut hits = 0;
    for n in 1..=8 {
        let chip = (n * symbols / 9 * 11) as u64;
        let mut seen = [(usize::MAX, 0); 32];
        for (slots, p) in scores.as_chunks_mut::<3>().0.iter_mut().zip(&PLANS) {
            let t = chip * u64::from(p.step) + u64::from(p.step / 2);
            for (score, position) in slots.iter_mut().zip([t, t - 262144, t + 262144]) {
                let base = (position >> 20) as usize;
                let frac = position as u32 & MASK;
                let key = p.thresholds.partition_point(|&cut| cut <= frac);
                let id = base * 11 + key;
                let entry = &mut seen[id % 32];
                if entry.0 == id {
                    hits += 1;
                } else {
                    let window = body
                        .get(base..)
                        .and_then(|x| x.first_chunk::<16>())
                        .ok_or(Error::Truncated)?;
                    *entry = (id, energy(window, key));
                }
                *score += entry.1;
            }
        }
    }
    // Preserve the reference tie order, including zero scores.
    let mut best = [Timing::default(); 3];
    for (slots, p) in scores.as_chunks::<3>().0.iter().zip(&PLANS) {
        for (&score, bias) in slots.iter().zip([0, -262144, 262144]) {
            let phase = (p.step as i32 / 2 + bias) as u32;
            let mut trial = Timing {
                step: p.step,
                phase,
                ppm: p.ppm,
                score,
            };
            for slot in &mut best {
                if trial.score > slot.score {
                    core::mem::swap(slot, &mut trial);
                }
            }
        }
    }
    Ok((best, hits))
}

/// Same decision and FCS checks as acquire_fixed. The specialized ranker
/// only applies to M16. Other clocks use the ordinary fixed path.
pub fn acquire_shared(input: &[Chip], clock: Clock) -> Result<Acquisition, Error> {
    if clock != Clock::M16 {
        return super::acquire_fixed(input, clock);
    }
    let start = onset(input)?;
    let body = &input[start..];
    let (best, _) = rank(body)?;
    decode_ranked::<true, true, true>(body, clock, start, best, &mut [0; 5])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranked_equivalence() {
        let mut buf = [[0i8; 2]; 19200];
        let mut state = 11u32;
        for xy in &mut buf {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            *xy = [state as i8, (state >> 24) as i8];
        }
        for n in 190..=1200 {
            let body = &buf[..16 * n];
            assert_eq!(
                rank(body).map(|p| p.0),
                super::super::candidates::<true>(body, Clock::M16)
            );
        }
        buf.fill([0; 2]);
        assert_eq!(rank(&buf).unwrap().0, [Timing::default(); 3]);
    }
}
