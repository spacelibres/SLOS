//! Bounded replay of four HP-to-LP batches. Private payloads never enter logs.
use super::{MODES, TONES, parse, step};
use crate::prefilter::{LIMIT, reference};

/// A public pressure checkpoint binds the two acknowledged batches just
/// before the gap and the first two after it. Each side spans 26 or 27 pairs.
pub(super) fn recovery(index: usize, s: &[u32; 17], p: &[u32; 17]) -> Option<()> {
    if !(14..16).contains(&index)
        || p[0] != index as u32
        || s[1] != 1
        || s[8] >= s[9]
        || s[9] > s[2]
    {
        return None;
    }
    let first_lost = s[15].checked_add(s[8])?;
    let resumed = s[15].checked_add(s[9])?;
    let mut next = p[1];
    let mut digest = p[3];
    if next <= s[15] || !(26..=27).contains(&first_lost.checked_sub(next)?) {
        return None;
    }
    for (j, b) in p[1..].as_chunks::<4>().0.iter().enumerate() {
        if j == 2 {
            if next != first_lost {
                return None;
            }
            next = resumed;
        }
        if b[0] != next || !(13..=14).contains(&b[1]) || b[2] != digest {
            return None;
        }
        digest = b[3];
        next = next.checked_add(b[1])?;
    }
    ((26..=27).contains(&next.checked_sub(resumed)?)
        && next <= s[15].checked_add(s[2])?.checked_add(1)?)
    .then_some(())
}

/// Call only with a validated public transcript. Rows 0..13 are terminal
/// windows, 14..15 straddle pressure gaps. No state survives a failed read.
pub fn check_window<'a>(
    index: usize,
    summary: &str,
    checkpoint: Option<&str>,
    mut lines: impl Iterator<Item = &'a str>,
) -> Option<u32> {
    let group = match index {
        0..=13 => index,
        14..=15 => index - 8,
        _ => return None,
    };
    let synthetic = group >= 8;
    let id = if synthetic {
        TONES[group - 8]
    } else {
        MODES[group]
    };
    let s = parse(summary, if synthetic { "C6V " } else { "C6L " })?;
    if s[0] != id || s[10] != s[11] || s[16] != 0 || s[1] != u32::from(matches!(group, 6 | 7)) {
        return None;
    }
    let proof = if index >= 14 {
        let p = parse(checkpoint?, "C6P ")?;
        recovery(index, &s, &p)?;
        Some(p)
    } else if checkpoint.is_some() {
        return None;
    } else {
        None
    };
    let end = s[15].checked_add(s[2])?.checked_add(1)?;
    let (mut count, mut next, mut digest) = (0, 0, 0);
    let mut previous = None;
    for batch in 0..4 {
        let a = parse(lines.next()?, "C6F ")?;
        let b = parse(lines.next()?, "C6F ")?;
        if a[..2] != [index as u32, batch as u32] || !(13..=14).contains(&a[3]) {
            return None;
        }
        if let Some(p) = proof {
            if a[2..6] != p[1 + 4 * batch..5 + 4 * batch] {
                return None;
            }
            if batch == 2 {
                next = s[15].checked_add(s[9])?;
            }
        }
        if batch == 0 {
            next = a[2];
            digest = a[4];
        }
        if a[2] != next || a[4] != digest || next <= s[15] {
            return None;
        }
        let mut data = [0; 28];
        data[..11].copy_from_slice(&a[6..]);
        data[11..].copy_from_slice(&b);
        let n = 2 * a[3] as usize;
        if data[n..].iter().any(|&v| v != 0) {
            return None;
        }
        for &pair in data[..n].as_chunks::<2>().0 {
            if next >= end || pair.iter().any(|&v| v > 2 * LIMIT as u32) {
                return None;
            }
            let v = pair.map(|v| v as i32 - LIMIT);
            if synthetic {
                if v != reference(id, next - s[15] - 1) {
                    return None;
                }
            } else if matches!(id, 70 | 85) {
                if v != [0, 0] {
                    return None;
                }
            } else if matches!(id, 77 | 83) && (v == [0, 0] || previous.is_some_and(|old| old != v))
            {
                return None;
            }
            previous = Some(v);
            digest = step(digest, next, v);
            next = next.checked_add(1)?;
            count += 1;
        }
        if digest != a[5] {
            return None;
        }
    }
    if proof.is_none() && (end != next || digest != s[10] || !(52..=53).contains(&count)) {
        return None;
    }
    lines.next().is_none().then_some(count)
}
