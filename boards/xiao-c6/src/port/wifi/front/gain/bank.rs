//! XIAO C6 rev 0.2. Never commit a RAM entry without a restorable image.
//! Only input latches and four receive-side limit fields are exercised.
use super::{FORCE, GAIN, INDEX, INHIBIT, LATCH, N, change, delay, fields, gate_ok, read, sweep};

const CMD: usize = 0x600a_08c8;
const PORTS: [usize; 3] = [CMD + 4, CMD + 8, CMD + 12];
const SEED: [u32; 3] = [0x4020_0000, 0x0001_0080, 0];
const REGS: [usize; 4] = [LATCH, 0x600a_713c, 0x600a_7094, 0x600a_0958];
use slos_rt::c6_bank::{self, MASKS};
fn limits() -> [u32; 4] {
    REGS.map(read)
}
fn summary(v: [u32; 4]) -> u32 {
    u32::from_le_bytes(c6_bank::unpack(v))
}
fn set(v: [u32; 4]) {
    for i in 0..4 {
        change(REGS[i], MASKS[i], v[i]);
    }
}
fn ports(v: [u32; 3]) {
    for (a, d) in PORTS.into_iter().zip(v) {
        change(a, u32::MAX, d);
    }
}
fn select(index: u32) -> (u32, u32) {
    let ctrl = read(GAIN);
    let stamp = read(LATCH);
    change(GAIN, INHIBIT, INHIBIT);
    change(LATCH, INDEX | FORCE, index << 24);
    delay(4);
    change(LATCH, FORCE, FORCE);
    delay(36);
    let forced = fields();
    change(LATCH, FORCE, 0);
    delay(4);
    change(LATCH, INDEX, stamp);
    change(GAIN, INHIBIT, ctrl);
    delay(1000);
    (forced, fields())
}

pub(in crate::port::wifi) struct Limits {
    prior: [u32; 4],
    expected: [u32; 4],
}
pub(in crate::port::wifi) fn start(row: &mut [u32], adjust: bool) -> Option<Limits> {
    let (old, out) = row.split_at_mut(112);
    let prior = limits();
    let ctrl = read(GAIN);
    if old[104] != 1
        || !gate_ok()
        || read(CMD) != 0x7ff
        || PORTS.map(read) != [0; 3]
        || ctrl & INHIBIT != 0
        || prior[0] & FORCE != 0
        || summary(prior) != u32::from_le_bytes(c6_bank::BASE)
    {
        return None;
    }
    change(GAIN, INHIBIT, INHIBIT);
    // Keep both candidate commit bits (17 and 19) low, including on restore.
    // No address at or above 64. No user-controlled index.
    for i in 0..64u32 {
        let index = if adjust { 63 - i } else { i };
        let address = c6_bank::address(index).unwrap();
        change(CMD, u32::MAX, address);
        delay(5);
        out[0] += u32::from(read(CMD) == address);
        out[1] += u32::from(PORTS.map(read) != [0; 3]);
    }
    change(CMD, u32::MAX, 0x7ff);
    if read(CMD) != 0x7ff || !gate_ok() || out[..2] != [64, 0] {
        change(GAIN, INHIBIT, ctrl);
        return None;
    }
    ports(SEED);
    delay(4);
    out[2] = u32::from(PORTS.map(read) == SEED && read(CMD) == 0x7ff);
    change(GAIN, INHIBIT, ctrl);
    let mut stats = [0; 7];
    let mut values = [0; N];
    if out[2] == 1 {
        sweep(&mut stats, !adjust, Some(&mut values));
        out[3] = stats[0];
        out[4] = stats[4]
            + stats[6]
            + values
                .iter()
                .zip(&old[23..102])
                .filter(|(a, b)| a != b)
                .count() as u32;
    }
    change(GAIN, INHIBIT, INHIBIT);
    ports([0; 3]);
    delay(4);
    out[5] = u32::from(read(CMD) == 0x7ff && PORTS.map(read) == [0; 3]);
    out[6] = summary(prior);
    let expected = if adjust {
        c6_bank::adjusted(prior)
    } else {
        prior
    };
    if adjust && out[..6] == [64, 0, 1, 158, 0, 1] && gate_ok() {
        set(expected)
    }
    change(GAIN, INHIBIT, ctrl);
    delay(20);
    out[7] = summary(limits());
    if limits() == expected && gate_ok() {
        let (forced, free) = select(50);
        out[10] = forced;
        out[11] = free;
        out[12] = u32::from(forced == old[23 + 50] && free == forced);
    }
    let (first, release) = select(0);
    out[13] = u32::from(
        first == old[23] && release == first && read(GAIN) == ctrl && limits() == expected,
    );
    Some(Limits { prior, expected })
}
impl Limits {
    pub(in crate::port::wifi) fn observe(&self, out: &mut [u32]) {
        out[8] += u32::from(limits() == self.expected && gate_ok());
        out[14] += u32::from(read(CMD) == 0x7ff && PORTS.map(read) == [0; 3]);
    }
    pub(in crate::port::wifi) fn restore(self, out: &mut [u32]) {
        let ctrl = read(GAIN);
        out[15] = u32::from(limits() == self.expected);
        if self.prior != self.expected {
            change(GAIN, INHIBIT, INHIBIT);
            set(self.prior);
            change(GAIN, INHIBIT, ctrl);
        }
        delay(20);
        out[9] = u32::from(
            limits() == self.prior
                && read(GAIN) == ctrl
                && read(CMD) == 0x7ff
                && PORTS.map(read) == [0; 3]
                && gate_ok(),
        );
    }
}
