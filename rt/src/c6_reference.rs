//! Matched C6 windows. No network identifiers or packet bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub us: u32,
    pub power: u32,
    pub clocks: u32,
    pub forced: u32,
    pub control: u32,
    pub limits: [u8; 4],
    pub nrx: u32,
    pub queue: u32,
    pub selectors: u32,
    pub agc: u32,
}
pub(crate) fn fields<const N: usize>(line: &str, tag: &str, i: usize) -> Option<[u32; N]> {
    let mut w = line.split_ascii_whitespace();
    if w.next()? != tag || w.next()?.parse::<usize>().ok()? != i {
        return None;
    }
    let mut out = [0; N];
    for v in &mut out {
        *v = w.next()?.parse().ok()?;
    }
    w.next().is_none().then_some(out)
}
pub(crate) fn parse(line: &str, i: usize, j: usize) -> Option<Sample> {
    let [
        pos,
        us,
        power,
        clocks,
        forced,
        control,
        packed,
        nrx,
        queue,
        selectors,
        agc,
        valid,
    ] = fields(line, "OBS", i)?;
    let start = [50000, 125000, 200000][j];
    if pos != j as u32
        || !(start..start + 15000).contains(&us)
        || valid != 1
        || power > 15
        || clocks > 0x1ffff
        || clocks & 0x10600 != 0x10600
        || forced > 0x1ffff
        || control > 127
        || packed & 0x808080 != 0
        || nrx > 0x1fff_ffff
        || queue > 31
        || selectors > 0x3ffff
        || agc > 65535
    {
        return None;
    }
    Some(Sample {
        us,
        power,
        clocks,
        forced,
        control,
        limits: packed.to_le_bytes(),
        nrx,
        queue,
        selectors,
        agc,
    })
}
#[derive(Debug, PartialEq, Eq)]
pub struct Window {
    pub samples: [Sample; 3],
    pub elapsed: u32,
    pub aps: u32,
}
pub fn vendor(log: &str) -> Option<[Window; 2]> {
    let mut lines = log.lines();
    if lines.next()? != "REF 0.0.38 passive" {
        return None;
    }
    let mut scan = |i| {
        let samples = [
            parse(lines.next()?, i, 0)?,
            parse(lines.next()?, i, 1)?,
            parse(lines.next()?, i, 2)?,
        ];
        let [channel, ms, elapsed, aps] = fields(lines.next()?, "SCAN", i)?;
        if channel != 6
            || ms != 250
            || !(230000..=3000000).contains(&elapsed)
            || aps > u16::MAX as u32
        {
            return None;
        }
        Some(Window {
            samples,
            elapsed,
            aps,
        })
    };
    let pair = [scan(1)?, scan(2)?];
    (lines.next()? == "END REF" && lines.next().is_none()).then_some(pair)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Trial {
    pub samples: [[Sample; 3]; 2],
    pub steps: [[u32; 4]; 2],
    pub channel6: u32,
}
pub fn rust(rows: [&str; 8], phy: [&str; 4], retained: bool) -> Option<Trial> {
    let (limits, agc) = if retained {
        crate::c6_wifi::verify_retained(phy)?;
        ([79, 78, 78, 96], 1028)
    } else {
        crate::c6_wifi::verify_auto(phy)?;
        (crate::c6_bank::BASE, 0)
    };
    let mut steps = [[0; 4]; 2];
    let mut channel6 = 0;
    let mut window = |i: usize| {
        let p = i * 4;
        let w = [
            parse(rows[p], i + 1, 0)?,
            parse(rows[p + 1], i + 1, 1)?,
            parse(rows[p + 2], i + 1, 2)?,
        ];
        let [a, b, c, d, mask] = fields(rows[p + 3], "STEP", i + 1)?;
        let beacons = phy[i + 1]
            .split_ascii_whitespace()
            .nth(5)?
            .parse::<u32>()
            .ok()?;
        if a != d || [a, b, c].iter().any(|&x| x > 0x3ffff) || mask & !beacons != 0 {
            return None;
        }
        for s in w {
            if s.power != 10
                || s.clocks != 0x1ffff
                || s.forced != 0x1ffff
                || s.control != 75
                || s.nrx != crate::c6_synth::NRX6
                || s.limits != limits
                || s.agc != agc
                || s.queue & 7 != 5
            {
                return None;
            }
        }
        steps[i] = [a, b, c, d];
        channel6 += mask.count_ones();
        Some(w)
    };
    let samples = [window(0)?, window(1)?];
    Some(Trial {
        samples,
        steps,
        channel6,
    })
}
