//! Startup only. Reapply offsets with the receiver powered, sweep one
//! control at a time, fit, freeze and retest. No host-selected values.
use super::{
    CLOCK, FRONT, Moments, PBUS_STATUS, RX, Rows, SETTINGS, SLOW, Saved, command, complete, delay,
    measure, read, tx_idle, values,
};
use slos_rt::dc::Response;
type Row = [u32; 11];

pub(super) fn group(s: &Saved, selected: [u32; 7]) -> Option<Row> {
    let mut stats = Moments::default();
    let mut changes = [0; 2];
    delay(3000);
    for _ in 0..4 {
        if !tx_idle() || values() != selected || read(CLOCK) & !PBUS_STATUS != s.clk | RX | FRONT {
            return None;
        }
        let d = measure(SLOW, Some(&mut stats));
        if !complete(&d)
            || d[1] != 463
            || d[2] != SLOW
            || !(62..=74).contains(&d[4])
            || d[6] == 0
            || d[7] == 0
            || d[8] != 0
            || !tx_idle()
            || values() != selected
        {
            return None;
        }
        changes[0] += d[6];
        changes[1] += d[7];
    }
    let [[il, ih, is, ii], [ql, qh, qs, qq]] = stats.finish()?;
    Some([4096, il, ih, is, ii, ql, qh, qs, qq, changes[0], changes[1]])
}

fn trim(i: usize, code: u32) -> Option<()> {
    (i < 4 && (240..=272).contains(&code) && command(i, code)).then_some(())
}

pub(super) fn pair([i, q]: [u32; 2]) -> Option<[u32; 7]> {
    trim(0, q)?;
    trim(1, i)?;
    let mut expected = SETTINGS;
    expected[..2].copy_from_slice(&[q, i]);
    Some(expected)
}

fn sums(r: &Row) -> [u32; 2] {
    [r[3], r[7]]
}

fn calibrate(s: &Saved, rows: &mut Rows) -> Option<()> {
    for i in 0..4 {
        trim(i, 255)?;
        trim(i, 256)?;
    }
    rows[21] = group(s, SETTINGS)?;
    let mut sweep = [[[0; 2]; 2]; 4];
    for (i, ends) in sweep.iter_mut().enumerate() {
        for (j, val) in [240, 272].into_iter().enumerate() {
            trim(i, val)?;
            let mut expected = SETTINGS;
            expected[i] = val;
            let row = group(s, expected)?;
            ends[j] = sums(&row);
            rows[13 + 2 * i + j] = row;
        }
        trim(i, 256)?;
    }
    let model = Response::fit(sweep)?;
    let first = model.step([256; 2], sums(&rows[21]))?;
    rows[22] = group(s, pair(first)?)?;
    let last = model.step(first, sums(&rows[22]))?;
    let frozen = pair(last)?;
    rows[23] = group(s, frozen)?;
    delay(20000);
    rows[24] = group(s, frozen)?;
    super::gain::held_burst(s, rows, frozen)?;
    rows[25] = group(s, pair([256; 2])?)?;
    rows[26] = [
        1, 240, 272, first[0], first[1], last[0], last[1], 256, 256, 20000, 1,
    ];
    Some(())
}

pub(super) fn run(s: &Saved, rows: &mut Rows) -> bool {
    calibrate(s, rows).is_some()
}
