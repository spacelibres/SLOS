//! Single contiguous arc of 20-bit words in a detached C6 dump bank.
use crate::ring::untouched;
const MASK: u32 = 16383;
pub const MARK: u32 = 0xd96a99c3;
pub const TARGET: u32 = 13312;

/// One filtered pair per 1,024 positions. History and phase cross bank changes.
#[derive(Default, Clone, Copy)]
pub struct Filter {
    history: crate::prefilter::History,
    phase: u32,
    fill: u32,
    packed: u32,
    low: u32,
}
impl Filter {
    fn push<const LIVE: bool>(
        &mut self,
        uniform: Option<u32>,
        mut part: &mut [u32],
        emit: &mut impl FnMut([i32; 2]),
    ) -> [u32; 2] {
        let (mut any, mut all) = (0, u32::MAX);
        while !part.is_empty() {
            let take = part.len().min((128 - self.fill) as usize);
            let (group, tail) = part.split_at_mut(take);
            let delta = any & !all;
            let [x, y, sum, low] = if let Some(word) = uniform {
                constant(group, word)
            } else if LIVE && delta & 1023 != 0 && delta & 0xffc00 != 0 {
                match <&mut [u32; 128]>::try_from(&mut *group) {
                    Ok(array) => full_group(array),
                    Err(_) => fold::<false>(group),
                }
            } else {
                fold::<true>(group)
            };
            any |= x;
            all &= y;
            self.packed = self.packed.wrapping_add(sum);
            self.low += low;
            self.fill += take as u32;
            if self.fill == 128 {
                let q = self.packed.wrapping_sub(self.low) >> 10;
                self.history
                    .enter([self.low as i32 - 65536, q as i32 - 65536]);
                self.phase = (self.phase + 1) & 7;
                if self.phase == 0 {
                    emit(self.history.output());
                }
                self.packed = 0;
                self.low = 0;
                self.fill = 0;
            }
            part = tail;
        }
        [any, all]
    }
    pub fn pending(&self) -> u32 {
        self.phase * 128 + self.fill
    }
}
/// The sink is called only after the full arc and both guards pass. At most
/// 14 outputs fit per call, including carry. Failed calls preserve filter phase.
/// Find the exclusive end near the sampled cursor, then validate the entire bank.
/// Returns [count, exclusive end, OR of payload, bitwise changes]. On failure
/// quarantine both banks. Reuse is only valid after a successful return.
pub fn retire(
    filter: &mut Filter,
    emit: &mut impl FnMut([i32; 2]),
    bank: &mut [u32; 16384],
    first: u32,
    sampled: u32,
) -> Option<[u32; 4]> {
    process::<false>(filter, emit, bank, first, sampled, false)
}
/// Low-latency capture. The last element gives witness bits for changing lanes,
/// not an exhaustive bitmask. In a fixed control every sample must be identical.
pub fn live(
    filter: &mut Filter,
    emit: &mut impl FnMut([i32; 2]),
    bank: &mut [u32; 16384],
    first: u32,
    sampled: u32,
    fixed: bool,
) -> Option<[u32; 4]> {
    process::<true>(filter, emit, bank, first, sampled, fixed)
}
fn process<const LIVE: bool>(
    filter: &mut Filter,
    emit: &mut impl FnMut([i32; 2]),
    bank: &mut [u32; 16384],
    first: u32,
    sampled: u32,
    fixed: bool,
) -> Option<[u32; 4]> {
    if first > MASK || sampled > MASK {
        return None;
    }
    let end = (0..96)
        .map(|i| (sampled + 16368 + i) & MASK)
        .find(|&i| bank[i as usize] == MARK)?;
    let count = end.wrapping_sub(first) & MASK;
    if !(TARGET..=TARGET + 128).contains(&count) {
        return None;
    }
    let uniform = fixed.then(|| bank[first as usize]);
    let (left, right) = bank.split_at_mut(first as usize);
    let head = right.len().min(count as usize);
    let (a, post) = right.split_at_mut(head);
    let (b, pre) = left.split_at_mut(count as usize - head);
    if !untouched(pre, MARK) || !untouched(post, MARK) {
        return None;
    }
    let mut next = *filter;
    let mut batch = [[0i32; 2]; 14];
    let mut used = 0;
    let mut stage = |pair| {
        batch[used] = pair;
        used += 1;
    };
    let [x, y] = next.push::<LIVE>(uniform, a, &mut stage);
    let [s, t] = next.push::<LIVE>(uniform, b, &mut stage);
    let any = x | s;
    if any >> 20 != 0 {
        return None;
    }
    *filter = next;
    for &pair in &batch[..used] {
        emit(pair)
    }
    Some([count, end, any, any ^ (y & t)])
}
#[inline(never)]
fn fold<const ALL: bool>(part: &mut [u32]) -> [u32; 4] {
    let (mut packed, mut low) = (0u32, 0u32);
    // Toggle each lane's sign bit to bias by +512. For valid words the
    // packed sum fits in 30 bits. Subtract the low sum before shifting,
    // including its carry into Q. Invalid words are discarded before emit.
    macro_rules! sum {
        ($w:expr) => {{
            let v = $w ^ 0x80200;
            packed = packed.wrapping_add(v);
            low = low.wrapping_add(v & 1023);
        }};
    }
    let (mut any, mut all) = (0, u32::MAX);
    let (chunks, tail) = part.as_chunks_mut::<8>();
    for words in chunks {
        let [a, b, c, d, e, f, g, h] = *words;
        any |= a | b | c | d | e | f | g | h;
        if ALL {
            all &= a & b & c & d & e & f & g & h;
        }
        sum!(a);
        sum!(b);
        sum!(c);
        sum!(d);
        sum!(e);
        sum!(f);
        sum!(g);
        sum!(h);
        // Explicit stores keep the size-optimized RV32 build out of a fill loop.
        words[0] = MARK;
        words[1] = MARK;
        words[2] = MARK;
        words[3] = MARK;
        words[4] = MARK;
        words[5] = MARK;
        words[6] = MARK;
        words[7] = MARK;
    }
    for w in tail {
        any |= *w;
        if ALL {
            all &= *w;
        }
        sum!(*w);
        *w = MARK;
    }
    [any, all, packed, low]
}

#[inline(never)]
fn constant(part: &mut [u32], word: u32) -> [u32; 4] {
    if word >> 20 != 0 || !untouched(part, word) {
        return [MARK, 0, 0, 0];
    }
    let n = part.len() as u32;
    let v = word ^ 0x80200;
    let (chunks, tail) = part.as_chunks_mut::<8>();
    for c in chunks {
        c[0] = MARK;
        c[1] = MARK;
        c[2] = MARK;
        c[3] = MARK;
        c[4] = MARK;
        c[5] = MARK;
        c[6] = MARK;
        c[7] = MARK;
    }
    tail.fill(MARK);
    [word, word, n * v, n * (v & 1023)]
}

/// The common changing-lane case processes an entire group without a
/// per-eight-word loop branch. Every word participates in format checking.
#[inline(never)]
fn full_group(words: &mut [u32; 128]) -> [u32; 4] {
    let (mut packed, mut low, mut any) = (0u32, 0u32, 0u32);
    macro_rules! take {
        ($i:expr) => {{
            let w = words[$i];
            any |= w;
            let v = w ^ 0x80200;
            packed = packed.wrapping_add(v);
            low = low.wrapping_add(v & 1023);
            words[$i] = MARK;
        }};
    }
    macro_rules! row {
        ($j:expr) => {{
            take!($j + 0);
            take!($j + 1);
            take!($j + 2);
            take!($j + 3);
            take!($j + 4);
            take!($j + 5);
            take!($j + 6);
            take!($j + 7);
            take!($j + 8);
            take!($j + 9);
            take!($j + 10);
            take!($j + 11);
            take!($j + 12);
            take!($j + 13);
            take!($j + 14);
            take!($j + 15);
        }};
    }
    row!(0);
    row!(16);
    row!(32);
    row!(48);
    row!(64);
    row!(80);
    row!(96);
    row!(112);
    [any, u32::MAX, packed, low]
}

/// Replay bounded summaries, without inferring a physical rate or input source.
/// Output is [segments, words, elapsed_us, peak_cost_us, min_headroom_words].
pub fn verify<'a>(rows: impl Iterator<Item = &'a str>) -> Option<[u32; 5]> {
    verify_modes(rows, [70, 77, 79, 80, 83, 85], |_| {})
}

pub(crate) fn verify_modes<'a, const N: usize>(
    mut rows: impl Iterator<Item = &'a str>,
    modes: [u32; N],
    mut record: impl FnMut([u32; 17]),
) -> Option<[u32; 5]> {
    let mut total = [0, 0, 0, 0, TARGET];
    for mode in modes {
        let mut fields = rows
            .next()?
            .strip_prefix("C6H ")?
            .strip_suffix(" rf=0")?
            .split_ascii_whitespace();
        let mut r = [0u32; 17];
        for item in &mut r {
            *item = fields.next()?.parse().ok()?;
        }
        let [
            id,
            selector,
            n,
            words,
            us,
            lo,
            hi,
            cost,
            margin,
            packed_blocks,
            packed_changes,
            varying,
            nonzero,
            laps,
            end,
            error,
            est,
        ] = r;
        let (left, right) = (packed_blocks & 255, packed_changes & 255);
        let (blocks, changes) = (packed_blocks >> 8, packed_changes >> 8);
        let active = matches!(mode, 79 | 80);
        let steps = if active { 1024 } else { 64 };
        if fields.next().is_some()
            || id != mode
            || selector != crate::c6_signal::selector(mode)?
            || n != steps
            || !(TARGET..=TARGET + 128).contains(&lo)
            || !(lo..=TARGET + 128).contains(&hi)
            || words < (n - 1) * lo + hi
            || words > (n - 1) * hi + lo
            || us >= 900 * n
            || words.abs_diff(us * 16) > 128
            || !(1..TARGET / 16).contains(&cost)
            || !(1..=TARGET - 16).contains(&margin)
            || (TARGET - margin).abs_diff(cost * 16) > 128
            || blocks != words / 1024
            || changes >= blocks
            || (changes != 0) != active
            || left > right
            || right >= 96
            || varying != if active { n } else { 0 }
            || nonzero != if matches!(mode, 70 | 85) { 0 } else { n }
            || end > MASK
            || laps > n
            || words != laps * 16384 + end
            || error != 0
            || !(2000..=2010).contains(&(est & 65535))
            || !(2000..=2010).contains(&(est >> 16))
        {
            return None;
        }
        record(r);
        total[0] += n;
        total[1] += words;
        total[2] += us;
        total[3] = total[3].max(cost);
        total[4] = total[4].min(margin);
    }
    rows.next().is_none().then_some(total)
}
