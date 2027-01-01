//! C6 baseband ADC. All transitions occur with RX stopped. Nothing
//! here measures sample rate or proves RF lock.
use crate::c6_reference::fields;

pub const WORDS: usize = 13;
pub const SELECT: u32 = 1 << 29;
pub const DIV: u32 = 3 << 2;
pub const STATUS: u32 = 0xff00;
pub const INPUT_SHORT: u32 = 1 << 26;
pub const LOCK: u32 = 1 << 15;
pub type Snapshot = [u32; 3]; // reg4,8,9,10 packed twice, then digital control

/// Require two matching control reads. Keep both status bytes for analysis.
pub fn valid([a, b, _]: Snapshot) -> bool {
    (a ^ b) & !STATUS == 0 && matches!(a as u8, 0x63 | 0x6b)
}

/// Compare only two evidenced states. Require both lock indications,
/// reset released, normal ADC input and the baseline digital selection.
pub fn alternate(s: Snapshot) -> Option<Snapshot> {
    let [a, b, d] = s;
    if !valid(s) || a as u8 != 0x63 || a & INPUT_SHORT != 0 || a & b & LOCK == 0 || d & SELECT == 0
    {
        return None;
    }
    Some([a | 8, b | 8, d & !SELECT])
}

pub fn same(obs: Snapshot, target: Snapshot) -> bool {
    valid(obs) && (obs[0] ^ target[0]) & !STATUS == 0 && obs[2] == target[2]
}

/// The backend accepts just two constant pairs, never an external register.
pub trait RatePort {
    fn read(&mut self) -> Option<Snapshot>;
    fn divider(&mut self, alternate: bool) -> bool;
    fn digital(&mut self, alternate: bool) -> bool;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fault {
    Unrecognized,
    RolledBack,
    RecoveryFailed,
}

/// Recheck actual state after every operation, including a reported
/// timeout. A lost acknowledgement can still have changed the divider.
pub fn restore(port: &mut impl RatePort, before: Snapshot) -> Result<Snapshot, Fault> {
    alternate(before).ok_or(Fault::Unrecognized)?;
    for _ in 0..2 {
        let Some(actual) = port.read() else { continue };
        if same(actual, before) {
            return Ok(actual);
        }
        if !valid(actual)
            || (actual[0] ^ before[0]) & !(DIV | STATUS) != 0
            || (actual[2] ^ before[2]) & !SELECT != 0
        {
            return Err(Fault::RecoveryFailed);
        }
        if actual[2] & SELECT == 0 {
            port.digital(false);
        }
        if actual[0] as u8 == 0x6b {
            port.divider(false);
        }
        if let Some(s) = port.read().filter(|&v| same(v, before)) {
            return Ok(s);
        }
    }
    Err(Fault::RecoveryFailed)
}

pub fn apply(port: &mut impl RatePort, before: Snapshot) -> Result<Snapshot, Fault> {
    let target = alternate(before).ok_or(Fault::Unrecognized)?;
    let ready = |s: Snapshot, t| same(s, t) && s[0] & s[1] & LOCK != 0;
    if !port.read().is_some_and(|v| ready(v, before)) {
        return Err(Fault::Unrecognized);
    }
    let intermediate = [target[0], target[1], before[2]];
    if port.divider(true)
        && port.read().is_some_and(|v| ready(v, intermediate))
        && port.digital(true)
        && let Some(actual) = port.read().filter(|&v| ready(v, target))
    {
        return Ok(actual);
    }
    restore(port, before)?;
    Err(Fault::RolledBack)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Audit {
    pub samples: [Snapshot; 4],
    pub polls: u32,
}

pub fn verify(line: &str, mode: &str, i: usize) -> Option<Audit> {
    if !matches!(i, 1 | 2)
        || !matches!(
            mode,
            "bbadc6" | "rate6" | "speed6" | "pace6" | "edge6" | "flip6"
        )
    {
        return None;
    }
    let row: [u32; WORDS] = fields(line, "BBADC", i)?;
    let samples: [Snapshot; 4] = row[..12].as_chunks::<3>().0.try_into().ok()?;
    let [before, armed, tail, after] = samples;
    let polls = row[12];
    let changed = matches!(mode, "rate6" | "speed6" | "pace6") && i == 2;
    let expected = if changed { alternate(before)? } else { before };
    if !valid(before)
        || before[0] as u8 != 0x63
        || before[2] & SELECT == 0
        || !same(armed, expected)
        || !same(tail, expected)
        || !same(after, before)
        || polls != 250
        || (changed && samples.iter().any(|[a, b, _]| a & b & LOCK == 0))
    {
        return None;
    }
    Some(Audit { samples, polls })
}

/// Both checks apply in manual mode. A matching clock bit alone is insufficient.
pub fn running_mode(
    line: &str,
    i: usize,
    receipts: &[Audit],
    mode: &str,
) -> Option<crate::c6_analog::Pair> {
    let pair = running(line, i, receipts)?;
    match mode {
        "pace6" => crate::c6_gain_plan::running_mode(line, i, mode).filter(|v| *v == pair),
        "edge6" | "flip6" if pair[1] & 0x30 == 0 => Some(pair),
        "speed6" | "rate6" | "bbadc6" => Some(pair),
        _ => None,
    }
}

pub fn running(line: &str, i: usize, receipts: &[Audit]) -> Option<crate::c6_analog::Pair> {
    let pair = crate::c6_analog::pure(line, i)?;
    if matches!(i / 5, 1 | 2) {
        let d = receipts.get(i / 5 - 1)?.samples[1][2];
        if (pair[1] >> 12) & 1 != (d >> 29) & 1 {
            return None;
        }
    }
    Some(pair)
}
