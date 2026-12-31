//! Bounded startup-only digital estimator. No calibration, tuning or TX.
use super::{now, read, write};

#[cfg(feature = "domain-lab")]
pub(super) mod domain;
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

/// A bounded overlap trial. Temporarily enable the private FE clock.
/// The digital writer is already running at entry. Sample once per handoff.
#[cfg(feature = "handoff-lab")]
pub(super) struct Overlap {
    ctrl: u32,
    mode: u32,
    start: u64,
    before: [u32; 7],
    running: bool,
}
#[cfg(feature = "handoff-lab")]
impl Overlap {
    pub(super) fn begin(id: u32, out: &mut [u32; 17]) -> Self {
        let ctrl = read(CTRL);
        let mode = read(MODE);
        assert_eq!(ctrl & 3, 0);
        let before = results();
        out[0] = id;
        out[1] = done();
        // SAFETY: exclusive startup, enable only the previously idle FE clock.
        let sys = unsafe { &*esp32c6::MODEM_SYSCON::ptr() };
        assert_eq!(sys.clk_conf1().read().bits(), 0xf97dff);
        assert_eq!(sys.clk_conf1_force_on().read().bits(), 0xf97dff);
        sys.clk_conf1()
            .modify(|_, w| w.clk_fe_cal_160m_en().set_bit());
        super::bus::delay(4);
        out[2] = sys.clk_conf().read().bits() & 0x8020_0000;
        out[3] = sys.clk_conf1().read().bits();
        out[4] = sys.clk_conf1_force_on().read().bits();
        out[5] = read(0x600a_0910) & 0xc300;
        let len = if id & 1 == 0 { 1024 } else { 4096 };
        let config = (ctrl & !0x19_fffc) | 0x10_0000 | (len << 2);
        let selected = (mode & !0x0c00_0000) | 0x0400_0000;
        write(MODE, selected);
        write(CTRL, config);
        write(CTRL, config | 1);
        let at = now();
        while now() - at < 1 {
            core::hint::spin_loop()
        }
        out[6] = done();
        write(CTRL, config | 3);
        let start = now();
        out[7] = done();
        out[8] = u32::from(read(CTRL) == config | 3 && read(MODE) == selected);
        Self {
            ctrl,
            mode,
            start,
            before,
            running: true,
        }
    }
    pub(super) fn observe(&mut self, out: &mut [u32; 17]) {
        if !self.running {
            return;
        }
        let k = out[9];
        out[10] |= done() << k;
        out[11] |= u32::from(read(super::CTRL) & super::ENABLE != 0) << k;
        out[12] |= u32::from(read(CTRL) & 3 == 3) << k;
        out[13] |= monitor() << (7 * k);
        out[9] += 1;
        if k == 3 {
            out[14] = (now() - self.start) as u32;
            for (i, (a, b)) in self.before.iter().zip(results()).enumerate() {
                out[15] |= (u32::from(*a != b) << i) | (u32::from(b != 0) << (i + 8));
            }
            self.restore();
            out[16] = u32::from(read(CTRL) == self.ctrl && read(MODE) == self.mode);
        }
    }
    fn restore(&mut self) {
        if self.running {
            let config = read(CTRL) & !3;
            write(CTRL, config | 1);
            let at = now();
            while now() - at < 1 {
                core::hint::spin_loop()
            }
            write(CTRL, config);
            write(CTRL, self.ctrl);
            write(MODE, self.mode);
            super::bus::delay(2);
            assert_eq!(done(), 0);
            // SAFETY: restore the one gate acquired by begin.
            let sys = unsafe { &*esp32c6::MODEM_SYSCON::ptr() };
            sys.clk_conf1()
                .modify(|_, w| w.clk_fe_cal_160m_en().clear_bit());
            assert_eq!(sys.clk_conf1().read().bits(), 0xf97dff);
            self.running = false;
        }
    }
}
#[cfg(feature = "handoff-lab")]
impl Drop for Overlap {
    fn drop(&mut self) {
        self.restore()
    }
}

/// Independent follow-up after the unchanged timing trials. Fixed RX-only
/// latch comparison, never changes channel, oscillator or transmit gates.
#[cfg(feature = "handoff-lab")]
pub(super) fn latch(id: u32, row: &mut [u32; 17]) {
    use super::bus::delay;
    const GATE: usize = 0x600a_0904;
    const LATCH: usize = 0x600a_702c;
    const APPLY: u32 = 1 << 23;
    let saved = read(LATCH);
    let ctrl = read(CTRL);
    let mode = read(MODE);
    let forced = read(GATE) & 1;
    assert_eq!(forced, u32::from(matches!(id, 77 | 79 | 80 | 83)));
    assert_eq!(ctrl & 3, 0);
    assert_eq!(saved & APPLY, 0);
    let before = results();
    let len = if id & 1 == 0 { 1024 } else { 4096 };
    let config = (ctrl & !0x19_fffc) | 0x10_0000 | (len << 2);
    let selected = (mode & !0x0c00_0000) | 0x0400_0000;
    // SAFETY: read-only clock and reset snapshot in exclusive startup.
    let sys = unsafe { &*esp32c6::MODEM_SYSCON::ptr() };
    row[0] = id;
    row[1] = forced;
    row[2] = read(0x600a_0910) & 0xc300;
    row[3] = sys.modem_rst_conf().read().bits() & 0x8000_4100;
    row[4] = done();
    row[5] = monitor();
    write(MODE, selected);
    write(CTRL, config | 1);
    delay(1);
    row[6] = done();
    write(CTRL, config | 3);
    row[7] = done();
    let start = now();
    if forced != 0 {
        let level = (saved & 0x00ff_ffff) | (70 << 24);
        write(LATCH, level);
        write(LATCH, level | APPLY);
        row[8] = u32::from(read(LATCH) == level | APPLY);
        delay(1);
        write(LATCH, level);
        row[8] |= u32::from(read(LATCH) == level) << 1;
    }
    row[9] = done();
    let (mut lo, mut hi) = (monitor(), monitor());
    let mut polled = 0;
    let mut status = 0;
    while now() - start < 2000 {
        let v = monitor();
        lo = lo.min(v);
        hi = hi.max(v);
        polled += 1;
        status |= done();
    }
    row[10] = status;
    row[11] = polled;
    row[12] = (now() - start) as u32;
    row[13] = lo | (hi << 8);
    for (i, (a, b)) in before.into_iter().zip(results()).enumerate() {
        row[14] |= (u32::from(a != b) << i) | (u32::from(b != 0) << (8 + i));
    }
    write(CTRL, config | 1);
    delay(1);
    write(CTRL, config);
    write(CTRL, ctrl);
    write(MODE, mode);
    if forced != 0 {
        write(LATCH, saved);
    }
    row[15] = done();
    assert_eq!(
        (read(LATCH), read(CTRL), read(MODE), read(GATE) & 1),
        (saved, ctrl, mode, forced)
    );
    row[16] = 1;
}
