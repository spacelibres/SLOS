//! C6 passive filter projection and early DMA publication evidence.
//! No device addresses are taken from host input.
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
    if sum != count
        || combined != seen
        || est > count
        || (count == 0 && (min | max) != 0)
        || (count > 0 && (min < 49 || min > max || max > 16383))
        || lines.next()? != "END REF50"
        || lines.next().is_some()
    {
        return None;
    }
    Some(Reference {
        checks,
        filters,
        target,
        buckets,
    })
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
