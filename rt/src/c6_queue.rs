//! C6 passive filter projection and early DMA publication evidence.
//! No device addresses are taken from host input.
/// Low address bits supplied by RX_LAST.
pub const OFFSET_MASK: u32 = 0x000f_ffff;
pub const REGION: u32 = 0x4080_0000;
/// Reconstruct only for comparison with locally assigned slots. Never dereference.
pub const fn last_address(last: u32, region: u32) -> u32 {
    (region & !OFFSET_MASK) | (last & OFFSET_MASK)
}

/// Resolve the stopped two-descriptor chain, never an arbitrary pointer.
/// An empty chain has a zero LAST offset and no event. The report requires
/// the RX success event alone for a return, even if hardware can coalesce
/// other causes. Never credit a TX completion or a pointer by itself.
pub fn completions(
    bank: usize,
    events: u32,
    next: u32,
    last: u32,
    region: u32,
    changes: u32,
) -> Option<u32> {
    if bank > 1 {
        return None;
    }
    let head = 0x20100 + 0x20000 * bank as u32;
    let (count, expected_next, expected_last) = match changes {
        0 => (0, head, 0),
        0x11 => (1, head + 32, head),
        0x33 => (2, 0, head + 32),
        _ => return None,
    };
    (events == if count == 0 { 0 } else { 1 << 14 }
        && next == expected_next
        && last_address(last, region) == (REGION | expected_last))
        .then_some(count)
}

pub const LISTEN: u32 = 1 << 17;
pub const MASK: u32 = LISTEN | 0x38f;
pub const fn passive(original: u32) -> u32 {
    (original & !MASK) | LISTEN
}

/// A stopped queue has its base latched, no events, LAST clear and the
/// correct READY state. NEXT may wait for READY before latching the head.
pub fn verify(line: &str, i: usize) -> Option<[u32; 10]> {
    verify_filter(line, i, i == 2)
}

pub fn verify51(line: &str, i: usize) -> Option<[u32; 10]> {
    verify_filter(line, i, matches!(i, 1 | 2))
}

fn verify_filter(line: &str, i: usize, listen: bool) -> Option<[u32; 10]> {
    let row = crate::c6_reference::fields(line, "QUEUE", i)?;
    let [
        early,
        ready,
        before,
        configured,
        armed,
        tail,
        stopped,
        restored,
        reset,
        verified,
    ] = row;
    let expected = if listen { LISTEN } else { before };
    (i < 4
        && matches!(early, 31 | 63)
        && ready == 63
        && before & !MASK == 0
        && configured == expected
        && armed == expected
        && tail == expected
        && stopped == 1
        && restored == before
        && reset == before
        && verified == 1)
        .then_some(row)
}

/// Aggregate callback record. Slot k counts exactly the interface mask k.
/// This cannot be used as evidence that a Rust DMA descriptor was returned.
#[derive(Debug, PartialEq, Eq)]
pub struct Reference {
    pub checks: [[u32; 13]; 5],
    pub filters: [[u32; 2]; 5],
    pub target: [u32; 5],
    pub buckets: [u32; 16],
}
pub fn reference(log: &str) -> Option<Reference> {
    reference_rows(log, false, None, None, None).map(|(legacy, _)| legacy)
}

/// Callback totals bracket the ten adjacent-read counter projections.
/// Keep the control nibble, power, queue state and selector on each row.
pub type CounterSamples = [[u32; 16]; 4];
pub fn reference58(log: &str) -> Option<(Reference, CounterSamples)> {
    reference_rows(log, true, None, None, None)
}
pub type AnalogSamples = [crate::c6_analog::Pair; 4];
pub fn reference61(log: &str) -> Option<(Reference, CounterSamples, AnalogSamples)> {
    let mut a = [[0; crate::c6_analog::WORDS]; 4];
    let (reference, samples) = reference_rows(log, true, Some(&mut a), None, None)?;
    Some((reference, samples, a))
}
pub fn reference66(
    log: &str,
) -> Option<(
    Reference,
    CounterSamples,
    AnalogSamples,
    crate::c6_digital::Capture,
)> {
    let mut a = [[0; crate::c6_analog::WORDS]; 4];
    let mut d = crate::c6_digital::Capture::new();
    let (legacy, samples) = reference_rows(log, true, Some(&mut a), Some(&mut d), None)?;
    Some((legacy, samples, a, d))
}
pub fn reference69(
    log: &str,
) -> Option<(
    Reference,
    CounterSamples,
    AnalogSamples,
    crate::c6_pbus::Capture,
)> {
    let mut a = [[0; crate::c6_analog::WORDS]; 4];
    let mut p = crate::c6_pbus::Capture::default();
    let (rx, counts) = reference_rows(log, true, Some(&mut a), None, Some(&mut p))?;
    Some((rx, counts, a, p))
}
fn reference_rows(
    log: &str,
    counters: bool,
    mut analog: Option<&mut AnalogSamples>,
    mut digital: Option<&mut crate::c6_digital::Capture>,
    mut pbus: Option<&mut crate::c6_pbus::Capture>,
) -> Option<(Reference, CounterSamples)> {
    let mut samples = [[0; 16]; 4];
    use crate::c6_reference::fields;
    let mut lines = log.lines();
    let mut checks = [[0; 13]; 5];
    let mut filters = [[0; 2]; 5];
    for i in 0..5 {
        let row = fields(lines.next()?, "CHECK", i)?;
        let [
            power,
            clocks,
            forced,
            control,
            limits,
            nrx,
            queue,
            selector,
            agc,
            stable,
            p0,
            p1,
            p2,
        ] = row;
        let [filter, ctrl] = fields(lines.next()?, "FILTER", i)?;
        if stable != 1
            || clocks > 0x1ffff
            || clocks & 0x10600 != 0x10600
            || forced > 0x1ffff
            || power > 15
            || control > 127
            || limits & 0x808080 != 0
            || nrx > 0x1fff_ffff
            || queue > 31
            || selector > 0x3ffff
            || agc > 65535
            || (p0 | p1 | p2) & !0x452 != 0
            || (i != 0 && nrx != crate::c6_synth::NRX6)
            || (matches!(i, 2 | 3) && (queue & 7 != 5 || control & 64 == 0))
            || filter & !MASK != 0
            || ctrl & !4 != 0
        {
            return None;
        }
        checks[i] = row;
        filters[i] = [filter, ctrl];
        if counters && matches!(i, 1..=3) {
            for j in (i - 1)..=if i == 3 { 3 } else { i - 1 } {
                let r: [u32; 16] = fields(lines.next()?, "COUNT", j)?;
                if r[0] > r[1]
                    || (j > 0 && samples[j - 1][1] > r[0])
                    || r[2] > 15
                    || r[3] > 15
                    || r[4] > 31
                    || r[5] > 0x3ffff
                    || (j == 0 && r[1] != 0)
                    || (j > 0 && (r[3] != 15 || r[4] & 7 != 5))
                {
                    return None;
                }
                if r[6..11].iter().any(|v| v & 0xfc00_fc00 != 0) {
                    return None;
                }
                if let Some(a) = analog.as_mut() {
                    a[j] = crate::c6_analog::parse(lines.next()?, j, r[3])?;
                    if let Some(d) = digital.as_mut() {
                        d.inputs[j] = crate::c6_digital::input(lines.next()?, j, a[j])?;
                    }
                    if let Some(p) = pbus.as_mut() {
                        p.timed[j] = crate::c6_pbus::Sample::parse(lines.next()?, "PBUS", j)?;
                    }
                    if j > 0 && a[j][1] & 8192 == 0 {
                        return None;
                    }
                }
                samples[j] = r;
            }
        }
    }
    let target = fields(lines.next()?, "TARGET", 6)?;
    let buckets: [u32; 16] = fields(lines.next()?, "IFACE", 0)?;
    let [count, min, max, est, combined] = target;
    let mut sum = 0u32;
    let mut seen = 0u32;
    for (mask, n) in buckets.into_iter().enumerate() {
        sum = sum.checked_add(n)?;
        if n != 0 {
            seen |= mask as u32
        }
    }
    if let Some(d) = digital.as_mut() {
        d.read_calls(&mut lines, count)?;
    }
    if let Some(p) = pbus.as_mut() {
        p.read_calls(&mut lines, count)?;
    }
    if sum != count
        || combined != seen
        || est > count
        || (count == 0 && (min | max) != 0)
        || (count > 0 && (min < 49 || min > max || max > 16383))
        || (counters && samples[3][1] > count)
        || lines.next()?
            != if pbus.is_some() {
                "END REF69"
            } else if digital.is_some() {
                "END REF66"
            } else if analog.is_some() {
                "END REF61"
            } else if counters {
                "END REF58"
            } else {
                "END REF50"
            }
        || lines.next().is_some()
    {
        return None;
    }
    Some((
        Reference {
            checks,
            filters,
            target,
            buckets,
        },
        samples,
    ))
}

/// Projected READY, RX enable and reload, disable mask, IRQ bit, buffer
/// low byte and timing field. Check restoration against the initial byte.
/// A zero disable mask cannot by itself establish that frames reached DMA.
pub fn ready51(line: &str, i: usize, buffer_trial: bool) -> Option<[[u32; 5]; 4]> {
    checkpoints(
        line,
        i,
        i == 2 || (buffer_trial && i == 1),
        buffer_trial && i == 2,
    )
}

pub(crate) fn checkpoints(
    line: &str,
    i: usize,
    ready_first: bool,
    change: bool,
) -> Option<[[u32; 5]; 4]> {
    let row: [u32; 20] = crate::c6_reference::fields(line, "READYRX", i)?;
    let stages = core::array::from_fn(|j| core::array::from_fn(|k| row[5 * j + k]));
    let flags = [u32::from(ready_first), 5, 5, 1];
    let saved = row[3];
    let armed = if change { 0 } else { saved };
    (i < 4
        && (!change || saved == 12)
        && [row[8], row[13], row[18]] == [armed, armed, saved]
        && stages
            .iter()
            .zip(flags)
            .all(|(&[status, disabled, irq, buf, timing], expected)| {
                status == expected
                    && disabled & !0xf0 == 0
                    && irq <= 1
                    && buf <= 255
                    && timing <= 65535
            }))
    .then_some(stages)
}
