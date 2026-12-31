//! Observe the circular write cursor. No SRAM reads while hardware owns it.
use super::{SOURCE, now, read};
pub(super) fn track(start: u64) -> [u32; 4] {
    let mut prev = read(SOURCE) & 0x3fff;
    let first = prev;
    let t0 = now();
    let mut last = t0;
    let mut wraps = 0;
    let mut peak = 0;
    loop {
        let p = read(SOURCE) & 0x3fff;
        let t = now();
        let delta = p.wrapping_sub(prev) & 0x3fff;
        // Even at 80 words/us this is far shorter than one lap.
        if t - last > 10 {
            peak = u32::MAX;
        }
        last = t;
        peak = peak.max(delta);
        wraps += u32::from(p < prev);
        if wraps == 8 || t - start >= 12000 {
            return [wraps, (t - t0) as u32, (wraps * 16384 + p) - first, peak];
        }
        prev = p;
    }
}
