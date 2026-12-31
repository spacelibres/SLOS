//! Fixed S3 startup controls. See PORT.md for the history test and
//! the distinction between gain-word response and calibrated RF gain.
use super::super::{LONG, capture};
use super::{
    CLOCK, FRONT, Moments, PBUS_STATUS, RX, Rows, SETTINGS, SLOW, Saved, command, dc::group, delay,
    read, reset, tx_idle, values,
};

pub(super) const CODES: [u32; 8] = [1, 33, 33, 1, 1, 33, 33, 1];

fn offsets(value: u32) -> bool {
    (0..4).all(|i| command(i, value))
}
pub(super) fn center() -> bool {
    offsets(256) && values() == SETTINGS
}

fn burst(s: &Saved, expected: [u32; 7]) -> Option<[[u32; 11]; 2]> {
    let ready =
        || tx_idle() && values() == expected && read(CLOCK) & !PBUS_STATUS == s.clk | RX | FRONT;
    delay(3000);
    if !ready() {
        return None;
    }
    let mut stats = Moments::default();
    let d = capture(SLOW, LONG, Some(&mut stats));
    if !ready()
        || !matches!(
            d,
            [
                2,
                463,
                SLOW,
                1,
                254..=266,
                4096,
                1..=4095,
                1..=4095,
                0,
                1,
                _
            ]
        )
    {
        return None;
    }
    let [[il, ih, is, ii], [ql, qh, qs, qq]] = stats.finish()?;
    Some([d, [4096, il, ih, is, ii, ql, qh, qs, qq, d[6], d[7]]])
}
pub(super) fn held_burst(s: &Saved, rows: &mut Rows, expected: [u32; 7]) -> Option<()> {
    let [window, stats] = burst(s, expected)?;
    rows[45] = window;
    rows[46] = stats;
    Some(())
}

fn observe(s: &Saved, rows: &mut Rows) -> Option<()> {
    // Two deliberately contrasting histories. Never change the offset
    // outside the already tested interval while the receiver is enabled.
    for (n, v) in [240, 272].into_iter().enumerate() {
        let start = 29 + 3 * n;
        if !offsets(v) {
            return None;
        }
        let mut expected = SETTINGS;
        expected[..4].fill(v);
        rows[start] = group(s, expected)?;
        if !reset(7) {
            return None;
        }
        delay(3000);
        for (i, code) in SETTINGS.into_iter().enumerate() {
            if !command(i, code) {
                return None;
            }
        }
        rows[start + 1] = group(s, SETTINGS)?;
        if !center() {
            return None;
        }
        rows[start + 2] = group(s, SETTINGS)?;
    }
    let mut times = [0; 11];
    for (k, code) in CODES.into_iter().enumerate() {
        if !command(6, code) {
            return None;
        }
        let mut expected = SETTINGS;
        expected[6] = code;
        let [window, stats] = burst(s, expected)?;
        rows[35 + k] = stats;
        times[k] = window[4];
    }
    if values() != SETTINGS || !tx_idle() {
        return None;
    }
    rows[43][..3].copy_from_slice(&[1, 240, 272]);
    rows[43][3..].copy_from_slice(&CODES);
    times[8..].copy_from_slice(&[8, 4096, 1]);
    rows[44] = times;
    Some(())
}
pub(super) fn run(s: &Saved, rows: &mut Rows) -> bool {
    observe(s, rows).is_some()
}
