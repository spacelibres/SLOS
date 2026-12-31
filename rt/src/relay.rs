//! Sequence-bound witness for C6 filtered sums. Error detection only.
#[inline(always)]
pub fn step(state: u32, index: u32, [i, q]: [i32; 2]) -> u32 {
    let left = state.rotate_left(7).wrapping_add(index) ^ i as u32;
    left.rotate_left(11).wrapping_add(q as u32)
}
/// Quarter-output-rate bins at the input. Complex signed codes, amplitude 400.
pub const TONES: [u32; 6] = [0, 1, 2, 4, 6, 9];
pub const VISITS: u32 = 8;
pub const LENGTH: u32 = 13329;
pub fn tone(bin: u32, tick: u32) -> [i32; 2] {
    // Quantize phase down to a 64-entry circle. Exact axes and odd symmetry.
    const QUARTER: [i32; 17] = [
        0, 39, 78, 116, 153, 189, 222, 254, 283, 309, 333, 353, 370, 383, 392, 398, 400,
    ];
    let phase = (bin.wrapping_mul(tick) >> 6) & 63;
    let sine = |index: u32| {
        let k = index & 31;
        let v = QUARTER[if k > 16 { 32 - k } else { k } as usize];
        if index & 32 != 0 { -v } else { v }
    };
    [sine(phase + 16), sine(phase)]
}
pub const MODES: [u32; 8] = [70, 77, 79, 80, 83, 85, 79, 80];
pub const SEED: u32 = 0x534c4f53;
pub const ROWS: usize = 3 * MODES.len() + TONES.len();
/// Independent scalar sum in stream order, without packed arithmetic or ring memory.
pub fn reference(bin: u32, index: u32) -> [i32; 2] {
    let mut sum = [0, 0];
    for t in 0..1024 {
        let [x, y] = tone(bin, index.wrapping_mul(1024).wrapping_add(t));
        sum[0] += x;
        sum[1] += y;
    }
    sum
}
#[derive(Default, Debug)]
pub struct Audit {
    pub capture: [u32; 5],
    pub generated: u32,
    pub received: u32,
    pub dropped: u32,
    pub peak_us: u32,
    pub gaps: [[u32; 2]; 2],
    pub synthetic: u32,
}
fn parse(line: &str, prefix: &str) -> Option<[u32; 17]> {
    let mut fields = line
        .strip_prefix(prefix)?
        .strip_suffix(" rf=0")?
        .split_ascii_whitespace();
    let mut row = [0; 17];
    for x in &mut row {
        *x = fields.next()?.parse().ok()?;
    }
    fields.next().is_none().then_some(row)
}
#[derive(Default)]
struct History {
    base: u32,
    state: u32,
}
impl History {
    fn check<const VERSION: u8>(
        &mut self,
        r: [u32; 17],
        id: u32,
        n: u32,
        blocks: u32,
        pressure: bool,
        synthetic: bool,
    ) -> Option<()> {
        let [
            kind,
            held,
            count,
            read,
            lost,
            pushed,
            acked,
            peak,
            first,
            resume,
            hp,
            lp,
            gaps,
            missing,
            us,
            base,
            error,
        ] = r;
        let expected_frames = if pressure { n - 8 } else { n };
        if kind != id
            || held != u32::from(pressure)
            || count != blocks
            || lost > blocks
            || read != blocks - lost
            || pushed != expected_frames
            || acked != pushed
            || peak != if pressure { 4 } else { 1 }
            || hp != lp
            || gaps != held
            || missing != lost
            || !(1..=52).contains(&us)
            || base != self.base
            || error != 0
        {
            return None;
        }
        if pressure {
            // Visits 257..268 suspended. First four are queued. Bound the gap
            // using the phase accumulated before visit 261 and after visit 268.
            let feasible = |visits: u32, end: u32| {
                (visits * 13312 / 1024 + 1..=visits * 13440 / 1024 + 1).contains(&end)
            };
            if !(104..=105).contains(&lost)
                || !feasible(260, first)
                || !feasible(268, resume)
                || first + lost != resume
            {
                return None;
            }
        } else if [lost, first, resume] != [0; 3] {
            return None;
        }
        // Blank profiles can be recomputed. Other live samples are private,
        // so only compare the two independently calculated rolling digests.
        if synthetic || matches!(id, 70 | 85) {
            let mut expected = self.state;
            for i in 0..blocks {
                let pair = if !synthetic {
                    [0, 0]
                } else if VERSION == 29 {
                    crate::prefilter::reference_v29(id, i)
                } else if VERSION >= 30 {
                    crate::prefilter::reference(id, i)
                } else {
                    reference(id, i)
                };
                expected = step(expected, base + i + 1, pair)
            }
            if expected != lp {
                return None;
            }
        }
        self.state = lp;
        self.base += blocks;
        Some(())
    }
}
pub fn verify<'a>(rows: impl Iterator<Item = &'a str>) -> Option<Audit> {
    verify_version::<28>(rows)
}
pub fn filtered<'a>(rows: impl Iterator<Item = &'a str>) -> Option<Audit> {
    verify_version::<29>(rows)
}
pub fn multi<'a>(rows: impl Iterator<Item = &'a str>) -> Option<Audit> {
    verify_version::<30>(rows)
}
/// v31: pulse the FE clock gate only during the concurrent estimator check.
pub fn online<'a>(rows: impl Iterator<Item = &'a str>) -> Option<Audit> {
    verify_version::<31>(rows)
}
fn verify_version<'a, const VERSION: u8>(mut rows: impl Iterator<Item = &'a str>) -> Option<Audit> {
    let mut a = Audit::default();
    let mut frames = [[0; 17]; 8];
    let mut output = frames.iter_mut();
    let mut pressure = [[0; 17]; 2];
    a.capture = crate::handoff::verify_modes(rows.by_ref().take(8), MODES, |x| {
        *output.next().unwrap() = x
    })?;
    let mut history = History {
        base: 0,
        state: SEED,
    };
    for (i, h) in frames.iter().enumerate() {
        let r = parse(rows.next()?, "C6L ")?;
        history.check::<VERSION>(r, h[0], h[2], h[9] >> 8, i >= 6, false)?;
        a.generated += r[2];
        a.received += r[3];
        a.dropped += r[4];
        a.peak_us = a.peak_us.max(r[14]);
        if i >= 6 {
            pressure[i - 6] = r;
            a.gaps[i - 6] = [r[8], r[9]];
        }
    }
    for id in MODES {
        let r = parse(rows.next()?, "C6E ")?;
        let clock = if matches!(id, 70 | 85) { 0 } else { 0xc000 };
        if r[..2] != [id, clock] {
            return None;
        }
        for (trial, budget) in r[2..].as_chunks::<5>().0.iter().zip([8000, 2000, 2000]) {
            if trial[0] != 16
                || !(budget..=budget + 10).contains(&trial[1])
                || trial[2..] != [0, 0x7f7f, clock]
            {
                return None;
            }
        }
    }
    for bin in TONES {
        let r = parse(rows.next()?, "C6V ")?;
        history.check::<VERSION>(r, bin, VISITS, VISITS * LENGTH / 1024, false, true)?;
        a.synthetic += r[3];
    }
    if VERSION >= 29 {
        for id in MODES {
            clocks(rows.next()?, id, VERSION == 31)?;
        }
    }
    if VERSION >= 30 {
        for id in MODES {
            let r = parse(rows.next()?, "C6T ")?;
            let forced = u32::from(matches!(id, 77 | 79 | 80 | 83));
            if r[..11]
                != [
                    id,
                    forced,
                    forced * 0xc000,
                    0,
                    0,
                    127,
                    0,
                    0,
                    forced * 3,
                    0,
                    0,
                ]
                || !(1000..=4000).contains(&r[11])
                || !(2000..=2010).contains(&r[12])
                || r[13..] != [0x7f7f, 0, 0, 1]
            {
                return None;
            }
        }
        for (i, summary) in pressure.iter().enumerate() {
            let proof = parse(rows.next()?, "C6P ")?;
            recovery(i + 14, summary, &proof)?;
        }
    }
    rows.next().is_none().then_some(a)
}

mod window;
pub use window::check_window;
use window::recovery;
fn clocks(line: &str, id: u32, enabled: bool) -> Option<()> {
    let r = parse(line, "C6K ")?;
    let rx = if matches!(id, 70 | 85) { 0 } else { 0xc000 };
    let aux = if enabled { 0xf9fdff } else { 0xf97dff };
    let done = if enabled { 15 } else { 0 };
    let result = if enabled && rx != 0 { 0x7070 } else { 0 };
    (r[..14]
        == [
            id, 0, 0x80200000, aux, 0xf97dff, rx, 0, 0, 1, 4, done, 15, 15, 0x0fffffff,
        ]
        && (3300..=3370).contains(&r[14])
        && r[15..] == [result, 1])
    .then_some(())
}
