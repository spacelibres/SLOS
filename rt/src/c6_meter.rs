//! Audit frozen C6 measurements. A moving timer is not carrier detection.
use crate::{c6_cold, c6_reference::fields};

#[derive(Debug, PartialEq, Eq)]
pub struct Audit {
    pub gain: [u32; 79],
    pub duration_us: [[u32; 3]; 4],
    pub counts: [[[u32; 2]; 3]; 4],
    pub policy: [[u32; 3]; 4],
    pub rx_info: [[u32; 4]; 4],
}

impl Audit {
    pub fn distinct(&self) -> usize {
        self.gain
            .iter()
            .enumerate()
            .filter(|(i, x)| !self.gain[..*i].contains(x))
            .count()
    }
    /// Observed digital responses only. Matching projections do not imply
    /// that the gain SRAM words are identical.
    pub fn changes(&self, other: &Self) -> (usize, u32) {
        let mut mask = 0;
        let mut n = 0;
        for (&a, &b) in self.gain.iter().zip(&other.gain) {
            mask |= a ^ b;
            n += usize::from(a != b);
        }
        (n, mask)
    }
}

pub fn verify(mode: &str, records: [&str; 26], cold: &c6_cold::Audit) -> Option<Audit> {
    let unit = match mode {
        "meter6" | "tap6" | "split6" | "focus46" | "quiet6" => 1_000,
        "span6" => 15_000,
        _ => return None,
    };
    let mut out = timers(&records[..16], cold, unit, true)?;
    verify_indices(&records, cold, &mut out)?;
    Some(out)
}

/// No index rows are accepted on either 0.0.47 image.
pub fn passive47(records: [&str; 16], cold: &c6_cold::Audit) -> Option<Audit> {
    if !matches!(cold.path[1][0], 9 | 11 | 13 | 15 | 17 | 19 | 21 | 23) {
        return None;
    }
    timers(&records, cold, 1_000, false)
}

fn timers(records: &[&str], cold: &c6_cold::Audit, unit: u32, sweep: bool) -> Option<Audit> {
    let mut out = Audit {
        gain: [0; 79],
        duration_us: [[0; 3]; 4],
        counts: [[[0; 2]; 3]; 4],
        policy: [[0; 3]; 4],
        rx_info: [[0; 4]; 4],
    };
    for i in 0..4 {
        let [
            w,
            initial,
            restored,
            p0,
            p1,
            p2,
            changes,
            info,
            stat0,
            stat1,
            ports,
            visits,
            unstable,
            diffs,
            idle,
            recovered,
            end,
        ] = fields(records[i], "METER", i)?;
        let active = sweep && matches!(i, 1 | 2);
        let n = if active { 158 } else { 0 };
        if w != i as u32
            || initial != 0x8001_0000
            || restored != 1
            || (p0 | p1 | p2) & !0x452 != 0
            || changes != 0
            || info > 3
            || ports != 250
            || [visits, unstable, diffs, idle, recovered] != [n, 0, 0, n, u32::from(active)]
            || end > 250
            || (end == 0) != (cold.path[i][8] == 0)
        {
            return None;
        }
        out.policy[i] = [p0, p1, p2];
        out.rx_info[i] = [info, stat0, stat1, end];
        for j in 0..3 {
            let id = 4 + i * 3 + j;
            let [
                window,
                target,
                start,
                staged,
                armed,
                prior,
                first,
                edges,
                low,
                high,
                last,
                a,
                b,
            ] = fields(records[id], "CCA", id)?;
            let nominal = unit * if j == 1 { 4 } else { 1 };
            let schedule = 20_000 + 80_000 * j as u32;
            // Start bits are self-clearing. Require a low sample and a new high
            // edge after arming, not just a previously latched completion.
            if window != w
                || target != 80 * nominal
                || !(schedule..schedule + 100).contains(&start)
                || staged != 0x8000_0000 | target
                || armed != staged
                || [prior, first, edges, low, last] != [1, 0, 1, 1, 1]
                || high == 0
                || (high - 1).abs_diff(nominal) > 20
                || a > target
                || b > target
            {
                return None;
            }
            out.duration_us[i][j] = high - 1;
            out.counts[i][j] = [a, b];
        }
    }
    Some(out)
}
fn verify_indices(records: &[&str; 26], cold: &c6_cold::Audit, out: &mut Audit) -> Option<()> {
    for i in 0..2 {
        let mut gain = [0; 79];
        for j in 0..5 {
            let id = 16 + 5 * i + j;
            let mut line = records[id].split_ascii_whitespace();
            if line.next()? != "INDEX"
                || line.next()?.parse::<usize>().ok()? != id
                || line.next()?.parse::<usize>().ok()? != i + 1
            {
                return None;
            }
            for v in &mut gain[16 * j..(16 * j + 16).min(79)] {
                *v = line.next()?.parse::<u32>().ok()?;
                if *v > 0x3ffff {
                    return None;
                }
            }
            if line.next().is_some() {
                return None;
            }
        }
        if [gain[0], gain[50], gain[78], gain[0]] != cold.trial.steps[i]
            || (i == 1 && out.gain != gain)
        {
            return None;
        }
        out.gain = gain;
    }
    Some(())
}

/// Fixed observation order: off, on, on, off. Each row contains a poll
/// count, maximum inter-read interval (us) and three six-bit masks.
/// Nonzero or changing metadata alone cannot establish synchronization.
pub fn ends(line: &str) -> Option<[[u32; 5]; 4]> {
    let words: [u32; 20] = fields(line, "ENDS", 0)?;
    let mut out = [[0; 5]; 4];
    for (dst, src) in out.iter_mut().zip(words.as_chunks::<5>().0) {
        dst.copy_from_slice(src);
        let [n, gap, baseline, seen, changed] = *dst;
        if n != 7500
            || !(32..=96).contains(&gap)
            || (baseline | seen | changed) > 63
            || (baseline ^ seen) & !changed != 0
            || changed & !(baseline | seen) != 0
        {
            return None;
        }
    }
    Some(out)
}

/// Last selector forced in each experiment is reversed. Never infer gain
/// memory contents or analog gain from this 18-bit response.
pub fn release46(line: &str, i: usize, a: &Audit) -> Option<[u32; 14]> {
    let r: [u32; 14] = fields(line, "RELEASE", i)?;
    if i >= 2 {
        return None;
    }
    for j in 0..2 {
        let k = 4 * j;
        let index = if i == j { 16 } else { 0 };
        if r[k] != index
            || r[k + 1] != a.gain[index as usize]
            || r[k + 2] > 0x3ffff
            || r[k + 3] > 0x3ffff
        {
            return None;
        }
    }
    check_tracking(r)
}
pub fn automatic46(line: &str, i: usize) -> Option<[u32; 14]> {
    let r: [u32; 14] = fields(line, "AUTO", i)?;
    if i > 1
        || r[0] != i as u32
        || r[1] | r[2] | r[5] > 0x3ffff
        || r[3..5] != [0, 0]
        || r[6..8] != [0x8d, 1]
    {
        return None;
    }
    check_tracking(r)
}
fn check_tracking(r: [u32; 14]) -> Option<[u32; 14]> {
    let [policy, first, changes, different, last, delta]: [u32; 6] = r[8..].try_into().ok()?;
    if policy | delta > 31
        || first | last > 0x3ffff
        || changes > 7500
        || different > 7500
        || (changes == 0 && (first != last || different != if first == r[5] { 0 } else { 7500 }))
        || (different == 0 && last != r[5])
        || (different == 7500 && last == r[5])
    {
        return None;
    }
    Some(r)
}

/// A zero timestamp is absent. Nonzero observations are microseconds + 1.
/// The hardware owns both buffers throughout the poll loop.
pub fn trace47(line: &str, i: usize, phy: &str, path: &[u32; 12]) -> Option<[u32; 5]> {
    trace_for_mode("", line, i, phy, path)
}
pub fn trace_for_mode(
    mode: &str,
    line: &str,
    i: usize,
    phy: &str,
    path: &[u32; 12],
) -> Option<[u32; 5]> {
    let r: [u32; 5] = fields(line, "TRACE", i)?;
    let [next, last, event, polls, tail] = r;
    let field = |k| phy.split_ascii_whitespace().nth(k)?.parse::<u32>().ok();
    let elapsed = field(18)?;
    if i >= 4
        || !(250000..=250100).contains(&elapsed)
        || polls == 0
        || tail > 0x3ffff
        || (if matches!(
            mode,
            "gaincode6"
                | "pbus6"
                | "rfsel6"
                | "aux6"
                | "cfg6"
                | "track6"
                | "sdm6"
                | "noise6"
                | "stream6"
                | "pace6"
        ) && matches!(i, 1 | 2)
        {
            field(2)?
                != crate::c6_agc_watch::gate(crate::c6_agc_watch::release(mode, 22 + i as u32))
                || Some(tail) != crate::c6_gain_plan::for_window(mode, i)
        } else {
            field(2)? == 241 && (i != 2 || tail != 201472)
        })
        || next.max(last).max(event) > elapsed + 1
        || (next == 0 && (path[10] != 0 || field(20)? != field(17)?))
        || (last == 0 && (path[11] != 0 || field(21)? & crate::c6_queue::OFFSET_MASK != 0))
        || (event == 0) != (field(19)? == 0)
        || (matches!(i, 0 | 3) && tail != 0)
    {
        return None;
    }
    Some(r)
}

pub fn transfer47(line: &str, i: usize, cold: &c6_cold::Audit) -> Option<[u32; 14]> {
    let r: [u32; 14] = fields(line, "AUTO", i)?;
    if !matches!(cold.path[1][0], 9 | 11)
        || i >= 2
        || r[0] != 0
        || r[1] != cold.trial.steps[i][3]
        || r[2] | r[5] > 0x3ffff
        || r[3..5] != [0, 0]
        || r[6..8] != [0x8d, 1]
    {
        return None;
    }
    check_tracking(r)
}

/// Register checkpoints for the first or second active window. No
/// selector values are assumed to follow a changing antenna signal.
pub fn gates48(line: &str, i: usize, cold: &c6_cold::Audit) -> Option<[u32; 14]> {
    let g: [u32; 14] = fields(line, "GATES", i)?;
    if !matches!(cold.path[1][0], 13 | 15 | 17 | 19 | 21 | 23) || i >= 2 {
        return None;
    }
    let manual = cold.trial.steps[i][0] != 0;
    let [staged, tuned, held] = if manual {
        [125, 189, 205]
    } else {
        [13, 141, 141]
    };
    (g[..10] == [0, 1, staged, tuned, held, 141, 129, 129, 141, 0]
        && g[10..13].iter().all(|v| *v <= 0x3ffff)
        && g[13] == 0)
        .then_some(g)
}
pub fn transfer48(
    line: &str,
    i: usize,
    cold: &c6_cold::Audit,
    gates: [u32; 14],
) -> Option<[u32; 14]> {
    let r: [u32; 14] = fields(line, "AUTO", i)?;
    if !matches!(cold.path[1][0], 13 | 15 | 17 | 19 | 21 | 23)
        || i >= 2
        || r[0] != 0
        || r[1] != cold.trial.steps[i][3]
        || (r[2] | r[5]) > 0x3ffff
        || r[3] != gates[4]
        || r[4] != 0
        || r[6] != gates[5]
        || (matches!(cold.trial.samples[i][0].control, 100 | 68)
            && (r[9] != cold.trial.samples[i][0].selectors
                || r[10] != 0
                || r[12] != r[9]
                || r[13] != 0))
        || r[7] != 1
    {
        return None;
    }
    check_tracking(r)
}
