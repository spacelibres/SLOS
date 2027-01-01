//! Compare digital index control with the separate front-end response.
//! No gain-table writes, TX, search, calibration or signal export.
use super::{AUTO, CLOCK, FIELDS, GAIN, LATCH, SELECT, change, delay, power, read};

#[cfg(feature = "table6-lab")]
pub(in crate::port::wifi) mod bank;
const N: usize = 79;
const INDEX: u32 = 0xff00_0000;
const FORCE: u32 = 1 << 23;
const INHIBIT: u32 = 1 << 29;
const OWNER: u32 = 1 << 27;
fn fields() -> u32 {
    read(FIELDS) & 0x3ffff
}
fn gate_ok() -> bool {
    power().rf_pwc().read().bits() >> 28 & 3 == 2 && read(CLOCK) & 0xc000 == 0xc000
}

fn sweep(out: &mut [u32], reverse: bool, table: Option<&mut [u32]>) {
    let mut up = [0u32; N];
    let latch = read(LATCH);
    let ctrl = read(GAIN);
    let mut seen = 0;
    let mut mismatch = 0;
    let mut nonzero = 0;
    let mut unstable = 0;
    change(GAIN, INHIBIT, INHIBIT);
    delay(4);
    for step in 0..2 * N {
        let pos = if step < N { step } else { 2 * N - 1 - step };
        let index = if reverse { N - 1 - pos } else { pos };
        let code = (index as u32) << 24;
        change(LATCH, INDEX | FORCE, code);
        delay(4);
        if read(LATCH) & (INDEX | FORCE) != code || !gate_ok() {
            break;
        }
        change(LATCH, FORCE, FORCE);
        delay(16);
        let a = fields();
        delay(20);
        let b = fields();
        if read(LATCH) & (INDEX | FORCE) != code | FORCE || read(GAIN) & INHIBIT == 0 || !gate_ok()
        {
            break;
        }
        unstable += u32::from(a != b);
        nonzero += u32::from(b != 0);
        if step < N {
            up[index] = b;
        } else {
            mismatch += u32::from(b != up[index]);
        }
        seen += 1;
    }
    change(LATCH, INDEX | FORCE, latch);
    change(GAIN, INHIBIT, ctrl);
    delay(20);
    if let Some(table) = table {
        table.copy_from_slice(&up);
    }
    let changes = up.windows(2).filter(|v| v[0] != v[1]).count() as u32;
    out.copy_from_slice(&[seen, up[0], up[N - 1], changes, mismatch, nonzero, unstable]);
}
pub(in crate::port::wifi) fn begin(row: &mut [u32], reverse: bool) {
    let stamp = read(LATCH);
    let ctrl = read(GAIN);
    let mode = read(SELECT);
    let auto = read(AUTO);
    if !gate_ok() || stamp & FORCE != 0 || ctrl & INHIBIT != 0 || mode & 3 != 1 || auto & OWNER != 0
    {
        return;
    }
    row[19] = stamp >> 8 & 127;
    row[20] = read(0x600a713c) >> 18 & 127;
    row[21] = read(0x600a7094) >> 2 & 127;
    sweep(&mut row[..7], reverse, None);
    change(SELECT, 1, 0);
    change(AUTO, OWNER, OWNER);
    delay(50);
    if read(SELECT) & 1 == 0 && read(AUTO) & OWNER != 0 && gate_ok() {
        let (stats, table) = row[..102].split_at_mut(23);
        sweep(&mut stats[7..14], reverse, Some(table));
    }
    // Release the forced index before the actual RX window.
    row[14] = u32::from(
        read(LATCH) == stamp
            && read(GAIN) == ctrl
            && read(SELECT) == mode & !1
            && read(AUTO) == auto | OWNER
            && gate_ok(),
    );
    // A low force bit can leave the last gain code latched. Observe it
    // before explicitly selecting the same reference in both orders.
    row[22] = fields();
    delay(1000);
    row[102] = fields();
    row[103] = stamp >> 24;
    if row[14] == 1 {
        change(GAIN, INHIBIT, INHIBIT);
        change(LATCH, INDEX | FORCE, 0);
        delay(4);
        change(LATCH, FORCE, FORCE);
        delay(36);
        let held = read(LATCH) & (INDEX | FORCE) == FORCE && fields() == row[23];
        change(LATCH, FORCE, 0);
        delay(4);
        change(LATCH, INDEX, stamp);
        change(GAIN, INHIBIT, ctrl);
        delay(50);
        row[104] = u32::from(held && read(LATCH) == stamp && read(GAIN) == ctrl && gate_ok());
    }
    row[15] = fields();
    row[105] = row[15];
}
pub(in crate::port::wifi) fn observe(row: &mut [u32]) {
    let f = fields();
    row[16] += u32::from(f != row[15]);
    row[17] += u32::from(f != 0);
    row[15] = f;
}
pub(in crate::port::wifi) fn finish(row: &mut [u32]) {
    change(AUTO, OWNER, 0);
    change(SELECT, 1, 1);
    delay(5);
    if gate_ok() && read(SELECT) & 3 == 1 && read(AUTO) & OWNER == 0 {
        super::pair([0x189, 0x100]);
        delay(20);
        row[18] = u32::from(super::sample() == slos_rt::c6_wifi::RX_ACTIVE);
    }
}
