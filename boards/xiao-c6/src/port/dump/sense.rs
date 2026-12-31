//! Bounded startup-only digital estimator. No calibration, RF gain or TX.
use super::{now, read, write};

const MODE: usize = 0x600a_0470;
const CTRL: usize = 0x600a_0474;
const STATUS: usize = 0x600a_04a0;

fn done() -> u32 {
    (read(STATUS) >> 16) & 1
}
fn monitor() -> u32 {
    (read(0x600a_708c) >> 12) & 127
}
fn results() -> [u32; 7] {
    core::array::from_fn(|i| read(0x600a_0478 + i * 4))
}

pub(super) fn measure(profile: u32) -> [u32; 5] {
    trial(profile, 1, 2000)
}
fn trial(profile: u32, arm_us: u64, budget: u64) -> [u32; 5] {
    let mode = read(MODE);
    let old = read(CTRL);
    assert_eq!(old & 3, 0);
    let len = if profile & 1 == 0 { 1024 } else { 4096 };
    let config = (old & !0x19_fffc) | 0x10_0000 | (len << 2);
    let select = (mode & !0x0c00_0000) | 0x0400_0000;
    let before = results();
    let initial = done();
    let mut low = monitor();
    let mut high = low;
    write(MODE, select);
    write(CTRL, config);
    write(CTRL, config | 1);
    let arm = now();
    while now() - arm < arm_us {
        core::hint::spin_loop()
    }
    let armed = done();
    let start = now();
    write(CTRL, config | 3);
    let latched = read(CTRL) == config | 3 && read(MODE) == select;
    let first = done();
    let mut last = first;
    while last == 0 && now() - start < budget {
        let v = monitor();
        low = low.min(v);
        high = high.max(v);
        last = done();
    }
    let elapsed = (now() - start) as u32;
    let after = results();
    write(CTRL, config | 1);
    let stop = now();
    while now() - stop < 1 {
        core::hint::spin_loop()
    }
    write(CTRL, config);
    write(CTRL, old);
    write(MODE, mode);
    assert_eq!(read(CTRL), old);
    assert_eq!(read(MODE), mode);
    let flags = initial | (armed << 1) | (first << 2) | (last << 3) | (u32::from(latched) << 4);
    let mut activity = 0;
    for i in 0..7 {
        activity |= u32::from(after[i] != 0) << i;
        activity |= u32::from(after[i] != before[i]) << (i + 8);
    }
    [profile, flags, elapsed, activity, low | (high << 8)]
}

/// Isolate timeout, arm delay and integration length, leaving mode/clock alone.
#[cfg(feature = "handoff-lab")]
pub(super) fn contrast(mode: u32, out: &mut [u32; 17]) {
    out[0] = mode;
    let source = read(0x600a_0910) & 0xc300;
    out[1] = source;
    for (i, (profile, arm, limit)) in [(mode, 1, 8000), (mode, 64, 2000), (mode ^ 1, 1, 2000)]
        .into_iter()
        .enumerate()
    {
        let [_, flags, us, activity, span] = trial(profile, arm, limit);
        let offset = 2 + 5 * i;
        out[offset..offset + 5].copy_from_slice(&[
            flags,
            us,
            activity,
            span,
            read(0x600a_0910) & 0xc300,
        ]);
    }
}
