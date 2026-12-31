//! Independent integer checks for the fixed C6 FE observation.
//! Digital consistency only. The physical input and absolute timing are unknown.
use crate::window::signed10;

pub const RECORDS: usize = 48;
pub const PHASES: usize = 4;
pub const WORDS: usize = 8192;
pub const RANGE: usize = 1024;
pub const ANCHOR: usize = 320;

/// Invert gate order in the last two phases to balance acquisition order.
pub fn plan(phase: usize, i: usize) -> Option<(u32, u32, u32)> {
    if phase >= PHASES || i >= RECORDS {
        return None;
    }
    let id = [70, 77, 79, 80, 83, 85][i % 6];
    let n = [1024, 4096][(i / 6) % 2];
    let gate = if phase < 2 { i / 12 } else { 3 - i / 12 };
    Some((id, gate as u32, n))
}

#[derive(Default, Clone, Copy)]
struct Totals {
    high: i64,
    low: i64,
    energy: i64,
}
impl Totals {
    fn apply(&mut self, word: u32, sign: i64) {
        let high = i64::from(signed10(word >> 10));
        let low = i64::from(signed10(word));
        self.high += high * sign;
        self.low += low * sign;
        self.energy += (high * high + low * low) * sign;
    }
    fn encode(self) -> [u32; 3] {
        [self.high as u32, self.low as u32, self.energy as u32]
    }
}
/// Inspect only a retired bank. Slide through offsets 0..=1024. The anchor
/// is fixed in advance, independently of the best alignment or the data.
pub fn compare(words: &[u32], field: u32, completed: bool, regs: [u32; 3]) -> Option<[u32; 17]> {
    if words.len() != WORDS || !matches!(field, 1024 | 4096) || (!completed && regs != [0; 3]) {
        return None;
    }
    let [a, b, e] = regs;
    if (a | b) & 63 != 0 {
        return None;
    }
    let x = i64::from(a as i32) / 64;
    let y = i64::from(b as i32) / 64;
    let energy = i64::from(e);
    let n = field as usize + 1;
    let mut all = Totals::default();
    let mut roll = Totals::default();
    let mut row = [0u32; 17];
    let mut best = i64::MAX;
    for (j, &word) in words.iter().enumerate() {
        if word >> 20 != 0 {
            return None;
        }
        all.apply(word, 1);
        if j >= n + RANGE {
            continue;
        }
        roll.apply(word, 1);
        if j >= n {
            roll.apply(words[j - n], -1);
        }
        if j + 1 < n {
            continue;
        }
        let offset = j + 1 - n;
        if offset == ANCHOR {
            row[3..6].copy_from_slice(&roll.encode());
        }
        if !completed {
            continue;
        }
        let v = roll;
        let sums = v.high == x && v.low == y;
        let power = v.energy / 8 == energy;
        let score = (v.high - x).abs() + (v.low - y).abs() + (v.energy / 8 - energy).abs();
        if score < best {
            row[6..9].copy_from_slice(&v.encode());
            row[9] = offset as u32;
            best = score;
        }
        row[10] += u32::from(sums && power);
        row[11] += u32::from(sums);
        row[12] += u32::from(sums && (v.energy + 4) / 8 == energy);
        row[13] += u32::from(v.high == y && v.low == x && power);
        let mut shorter = v;
        shorter.apply(word, -1);
        row[14] += u32::from(shorter.high == x && shorter.low == y && shorter.energy / 8 == energy);
        row[15] += u32::from(power);
        row[16] += 1;
    }
    row[..3].copy_from_slice(&all.encode());
    Some(row)
}

/// Time ranges are measured in integer microseconds. SW and FE variances
/// are summed over the two lanes, in 1/4096 squared-code units.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Audit {
    pub completions: [u32; 4],
    pub elapsed: [[u32; 2]; 2],
    pub varying: u32,
    pub exact: u32,
    pub matched_sums: u32,
    pub worst_mean_q12: u32,
    pub worst_energy_q12: u32,
    pub by_phase: [[u32; 2]; PHASES],
}
impl Audit {
    pub fn summary(&self) -> impl core::fmt::Display + '_ {
        Summary(self)
    }
}
struct Summary<'a>(&'a Audit);
impl core::fmt::Display for Summary<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let a = self.0;
        let [off, en, force, both] = a.completions;
        let [[s, t], [u, v]] = a.elapsed;
        write!(
            f,
            "DOMAIN trials={} words={} done={off},{en},{force},{both} short_us={s}-{t} long_us={u}-{v} varying={} exact={} sums={} mean_q12={} energy_q12={} rf=0",
            PHASES * RECORDS,
            PHASES * RECORDS * WORDS,
            a.varying,
            a.exact,
            a.matched_sums,
            a.worst_mean_q12,
            a.worst_energy_q12
        )
    }
}
fn parse(line: &str, tag: &str) -> Option<[u32; 17]> {
    let mut iter = line
        .strip_prefix(tag)?
        .strip_suffix(" rf=0")?
        .split_ascii_whitespace();
    let mut out = [0; 17];
    for x in &mut out {
        *x = iter.next()?.parse().ok()?;
    }
    iter.next().is_none().then_some(out)
}
/// Check physical bounds before any products involving supplied counters.
fn variance(v: [i64; 3], n: i64, truncated: bool) -> Option<u32> {
    let [x, y, e] = v;
    // Each signed ten-bit code satisfies t² <= 511*512 - t.
    // Exact (unquantized) sums also preserve t² = t modulo two.
    let lane = -512 * n..=511 * n;
    if !lane.contains(&x)
        || !lane.contains(&y)
        || !(0..=2 * 511 * 512 * n - x - y).contains(&e)
        || (!truncated && (e - x - y) % 2 != 0)
    {
        return None;
    }
    let centered = e * n - x * x - y * y;
    // Allow up to seven discarded energy units in the hardware encoding.
    if centered < if truncated { -7 * n } else { 0 } {
        return None;
    }
    u32::try_from(centered.max(0) * 4096 / (n * n)).ok()
}
fn triple(a: &[u32]) -> [i64; 3] {
    [
        i64::from(a[0] as i32),
        i64::from(a[1] as i32),
        i64::from(a[2]),
    ]
}
fn score(a: [i64; 3], b: [i64; 3]) -> i64 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] / 8 - b[2] / 8).abs()
}
fn constant(blank: bool, enabled: bool, n: u32, j: &[u32; 17], a: &[u32; 17]) -> Option<()> {
    let val = if blank { 0i32 } else { -63 };
    let sum = |count: u32| (val * count as i32) as u32;
    let power = |count: u32| 2 * (val * val) as u32 * count;
    let m = if enabled { n } else { 0 };
    let hits = if enabled { RANGE as u32 + 1 } else { 0 };
    let x = sum(m).wrapping_mul(64);
    (j[10..13] == [x, x, power(m) / 8]
        && *a
            == [
                sum(8192),
                sum(8192),
                power(8192),
                sum(n),
                sum(n),
                power(n),
                sum(m),
                sum(m),
                power(m),
                0,
                hits,
                hits,
                hits,
                hits,
                if blank { hits } else { 0 },
                hits,
                hits,
            ])
    .then_some(())
}
/// Strict checker for this board and experiment. A changed signature is a
/// new observation to investigate, never automatically an RF success.
pub fn verify<'a>(mut rows: impl Iterator<Item = &'a str>) -> Option<Audit> {
    let mut report = Audit {
        elapsed: [[u32::MAX, 0]; 2],
        ..Audit::default()
    };
    for phase in 0..PHASES {
        for i in 0..RECORDS {
            let (id, gate, field) = plan(phase, i)?;
            let b = parse(rows.next()?, "C6B ")?;
            let j = parse(rows.next()?, "C6J ")?;
            let a = parse(rows.next()?, "C6A ")?;
            let blank = matches!(id, 70 | 85);
            let varying = matches!(id, 79 | 80);
            let enabled = gate != 0;
            let flags = 16
                | if blank {
                    0
                } else {
                    96 | (1 << 28) | if id == 77 { 0 } else { 1 << 27 }
                };
            if b != [
                3,
                8192,
                794688,
                491520,
                j[8],
                8192,
                b[6],
                b[7],
                0,
                if blank { 0 } else { 8192 },
                0,
                0,
                id,
                flags,
                b[14],
                crate::c6_signal::selector(id)?,
                b[16],
            ] || !(2000..=2010).contains(&b[14])
                || b[16] & 65535 != 0x7f7f
            {
                return None;
            }
            for k in 0..2 {
                let span = (b[16] >> (16 + 8 * k)) & 255;
                if b[6 + k] >= 8192 || (b[6 + k] > 0) != varying || (span > 0) != varying {
                    return None;
                }
            }
            let mode = if enabled { 24 } else { 16 };
            let mask = if enabled && !blank { 0x7070 } else { 0 };
            if j[..6]
                != [
                    id,
                    gate,
                    field,
                    0xf97dff | ((gate & 1) << 15),
                    0xf97dff | ((gate >> 1) << 15),
                    mode,
                ]
                || !(4..=10).contains(&j[6])
                || !(102..=109).contains(&j[8])
                || j[9] != mask
                || j[13..] != [1, 4, j[15], phase as u32]
            {
                return None;
            }
            if enabled {
                if j[7].abs_diff(if field == 1024 { 13 } else { 52 }) > 3
                    || j[6] + j[7] >= j[8]
                    || (j[15].checked_add(j[6])?).abs_diff(j[8]) > 3
                {
                    return None;
                }
                let range = &mut report.elapsed[usize::from(field == 4096)];
                range[0] = range[0].min(j[7]);
                range[1] = range[1].max(j[7]);
                report.completions[gate as usize] += 1;
            } else if j[7] != 0 || j[10..13] != [0; 3] || !(2000..=2010).contains(&j[15]) {
                return None;
            }
            if !varying {
                constant(blank, enabled, field + 1, &j, &a)?;
                continue;
            }
            let n = i64::from(field + 1);
            let all = triple(&a);
            let anchor = triple(&a[3..]);
            let full = variance(all, 8192, false)?;
            // The rest of the bank must be feasible too.
            let subset = |part: [i64; 3]| {
                variance(core::array::from_fn(|k| all[k] - part[k]), 8192 - n, false)?;
                variance(part, n, false)
            };
            let fixed = subset(anchor)?;
            if full == 0 || fixed == 0 {
                return None;
            }
            if !enabled {
                if a[6..] != [0; 11] {
                    return None;
                }
                continue;
            }
            let mut hw = triple(&j[10..]);
            if hw[0] % 64 != 0 || hw[1] % 64 != 0 || hw.contains(&0) {
                return None;
            }
            hw = [hw[0] / 64, hw[1] / 64, hw[2] * 8];
            let measured = variance(hw, n, true)?;
            let best = triple(&a[6..]);
            if measured == 0
                || subset(best)? == 0
                || score(best, hw) > score(anchor, hw)
                || a[9] > RANGE as u32
                || a[16] != RANGE as u32 + 1
                || a[10..16].iter().any(|&k| k > a[16])
                || (a[10] > 0) != (score(best, hw) == 0)
                || a[10] > a[11]
                || a[10] > a[15]
                || a[12] > a[11]
                || a[13] > a[15]
            {
                return None;
            }
            // Independent, fixed-offset comparison; the best fit cannot rescue it.
            let error = |k: usize| (anchor[k] - hw[k]).abs();
            let mean = error(0).max(error(1));
            if mean * 2 > n || error(2) > 128 * n || (anchor[0] - anchor[1]).abs() < 16 * n {
                return None;
            }
            report.worst_mean_q12 = report.worst_mean_q12.max((mean * 4096 / n) as u32);
            report.worst_energy_q12 = report.worst_energy_q12.max((error(2) * 4096 / n) as u32);
            report.varying += 1;
            report.exact += u32::from(a[10] != 0);
            report.matched_sums += u32::from(a[11] != 0);
            report.by_phase[phase][0] = report.by_phase[phase][0].checked_add(measured)?;
            report.by_phase[phase][1] = report.by_phase[phase][1].checked_add(fixed)?;
        }
    }
    rows.next().is_none().then_some(report)
}
