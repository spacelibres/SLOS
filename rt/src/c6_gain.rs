//! C6 digital control evidence. A matching code does not establish gain in dB.
const N: usize = 79;
#[derive(Debug, PartialEq, Eq)]
pub struct Map {
    pub first: u32,
    pub last: u32,
    pub distinct: usize,
    classes: [u8; N],
}
fn words<'a>(row: &'a str, tag: &str, window: usize) -> Option<impl Iterator<Item = &'a str>> {
    let mut w = row.strip_suffix(" rf=0")?.split_ascii_whitespace();
    (w.next()? == tag && w.next()?.parse::<usize>().ok()? == window).then_some(w)
}
/// Verify each individual response in the two orders before discarding the table.
pub fn compare(rows: [&str; 8]) -> Option<Map> {
    let mut codes = [0; N];
    for (k, row) in rows.iter().enumerate() {
        let mut w = words(row, "TABLE", 1 + k / 4)?;
        let start = k % 4 * 20;
        if w.next()?.parse::<usize>().ok()? != start {
            return None;
        }
        for slot in &mut codes[start..(start + 20).min(N)] {
            let value = w.next()?.parse::<u32>().ok()?;
            if !(1..=0x3ffff).contains(&value) || k >= 4 && *slot != value {
                return None;
            }
            *slot = value;
        }
        if w.next().is_some() {
            return None;
        }
    }
    let mut classes = [0; N];
    for i in 0..N {
        classes[i] = codes[..i].iter().position(|&x| x == codes[i]).unwrap_or(i) as u8;
    }
    map(codes[0], codes[N - 1], classes)
}
fn map(first: u32, last: u32, classes: [u8; N]) -> Option<Map> {
    if !(1..=0x3ffff).contains(&first)
        || !(1..=0x3ffff).contains(&last)
        || first == last
        || classes[N - 1] == 0
    {
        return None;
    }
    let mut distinct = 0;
    for (i, &c) in classes.iter().enumerate() {
        let j = usize::from(c);
        if j > i || classes[j] != c || i > 0 && classes[i - 1] == c {
            return None;
        }
        distinct += usize::from(i == j);
    }
    Some(Map {
        first,
        last,
        distinct,
        classes,
    })
}
impl core::fmt::Display for Map {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "MAP 79 {} {} {} ", self.first, self.last, self.distinct)?;
        for c in self.classes {
            write!(f, "{c:02x}")?;
        }
        write!(f, " rf=0")
    }
}
pub fn replay(line: &str) -> Option<Map> {
    let mut w = words(line, "MAP", N)?;
    let first = w.next()?.parse().ok()?;
    let last = w.next()?.parse().ok()?;
    let distinct = w.next()?.parse::<usize>().ok()?;
    let raw = w.next()?;
    if w.next().is_some() || raw.len() != 2 * N || !raw.is_ascii() {
        return None;
    }
    let mut classes = [0; N];
    for (i, c) in classes.iter_mut().enumerate() {
        *c = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16).ok()?;
    }
    let m = map(first, last, classes)?;
    (distinct == m.distinct).then_some(m)
}
fn sample<const K: usize>(row: &str, tag: &str, i: usize) -> Option<[u32; K]> {
    let mut w = words(row, tag, i)?;
    let mut out = [0; K];
    for x in &mut out {
        *x = w.next()?.parse().ok()?
    }
    w.next().is_none().then_some(out)
}
#[derive(Debug, PartialEq, Eq)]
pub struct Audit {
    pub comparator: [u32; 4],
    pub channel6: u32,
}
/// Profile for the two active windows on rev 0.2. Require the same reference
/// after release, not just successful readback of the control registers.
pub fn verify(m: &Map, rows: [&str; 4], phy: [&str; 4], tuned: bool) -> Option<Audit> {
    crate::c6_wifi::verify_auto(phy)?;
    let mut audit = Audit {
        comparator: [0; 4],
        channel6: 0,
    };
    for i in 0..2 {
        let g = sample::<23>(rows[i], "GAIN", i + 1)?;
        let t = sample::<10>(rows[i + 2], "TRACK", i + 1)?;
        let end = [m.first, m.last][i];
        let beacon = phy[i + 1]
            .split_ascii_whitespace()
            .nth(5)?
            .parse::<u32>()
            .ok()?;
        if g[..7] != [158, 201472, 201472, 0, 0, 158, 0]
            || g[7..14] != [158, m.first, m.last, 78, 0, 158, 0]
            || g[14..] != [1, m.first, 0, 250, 1, 81, 66, 66, end]
            || t[..4] != [end, 48, 1, m.first]
            || t[8] != 0
            || t[9] & !beacon != 0
            || t[4..8].iter().copied().map(u64::from).sum::<u64>() != if tuned { 10 } else { 0 }
        {
            return None;
        }
        for (total, v) in audit.comparator.iter_mut().zip(&t[4..8]) {
            *total += v;
        }
        audit.channel6 += t[9].count_ones();
    }
    Some(audit)
}
