//! C6 fixed passive measurements. No command to the gain-memory port.
//! Timings are relative to software arming. Do not infer PHY synchronization.
use super::super::read as mac;
#[cfg(not(feature = "direct6-lab"))]
use super::{AUTO, GAIN, LATCH, SELECT, delay};
use super::{FIELDS, change, read};

const PERIOD: usize = 0x600a7c58;
const STATUS: usize = PERIOD + 4;
const MASK: u32 = (1 << 27) - 1;
const ARM: u32 = 3 << 27;
#[cfg(not(feature = "direct6-lab"))]
const FORCE: u32 = 1 << 23;
#[cfg(not(feature = "direct6-lab"))]
const HOLD: u32 = 1 << 29;
#[cfg(not(feature = "direct6-lab"))]
const N: usize = 79;
const TARGET: [u32; 3] = if cfg!(feature = "span6-lab") {
    [1_200_000, 4_800_000, 1_200_000]
} else {
    [80_000, 320_000, 80_000]
};
const DEADLINE: u32 = if cfg!(feature = "span6-lab") {
    65_000
} else {
    40_000
};

fn ports_idle() -> bool {
    read(0x600a08c8) == 0x7ff && [0x600a08cc, 0x600a08d0, 0x600a08d4].map(read) == [0; 3]
}
/// Exercise existing latch controls twice per index. The 18-bit response
/// is a projection, not a copy of any of the three staging words.
#[cfg(not(feature = "direct6-lab"))]
pub(in crate::port::wifi) fn sweep(row: &mut [u32]) {
    let saved = [GAIN, LATCH, AUTO, SELECT].map(read);
    let [gain, latch, auto, select] = saved;
    if !ports_idle() || gain & HOLD != 0 || latch & FORCE != 0 {
        return;
    }
    change(GAIN, HOLD, HOLD);
    change(SELECT, 1, 0);
    change(AUTO, 1 << 27, 1 << 27);
    delay(50);
    for step in 0..2 * N {
        let i = if step < N { step } else { 2 * N - 1 - step };
        let code = (i as u32) << 24;
        change(LATCH, 0xff80_0000, code);
        delay(4);
        change(LATCH, FORCE, FORCE);
        delay(16);
        let a = read(FIELDS) & 0x3ffff;
        delay(20);
        let b = read(FIELDS) & 0x3ffff;
        if read(LATCH) & 0xff80_0000 != code | FORCE || read(GAIN) & HOLD == 0 {
            break;
        }
        row[10] += 1;
        row[11] += u32::from(a != b);
        if step < N {
            row[52 + i] = b;
        } else {
            row[12] += u32::from(row[52 + i] != b);
        }
        row[13] += u32::from(ports_idle());
    }
    change(LATCH, FORCE, 0);
    delay(4);
    change(LATCH, 0xff00_0000, latch);
    change(AUTO, 1 << 27, auto);
    change(SELECT, 1, select);
    change(GAIN, HOLD, gain);
    delay(50);
    row[14] = u32::from([GAIN, LATCH, AUTO, SELECT].map(read) == saved && ports_idle());
}

/// Only the policy bits used by the three RX interfaces. Never read addresses.
fn policies() -> [u32; 3] {
    [0xd8, 0xdc, 0xe0].map(|a| mac(a) & 0x452)
}
pub(in crate::port::wifi) struct Meter {
    original: u32,
    slot: usize,
    running: bool,
    last: u32,
}
impl Meter {
    pub(in crate::port::wifi) fn prepare(row: &mut [u32]) -> Self {
        let original = read(PERIOD);
        row[0] = original;
        row[2..5].copy_from_slice(&policies());
        Self {
            original,
            slot: 0,
            running: false,
            last: 0,
        }
    }
    pub(in crate::port::wifi) fn poll(&mut self, us: u32, rows: &mut [u32]) {
        if self.slot >= 3 || self.original & ARM != 0 || us < 20_000 + 80_000 * self.slot as u32 {
            return;
        }
        let p = self.slot * 12;
        let r = &mut rows[p..p + 12];
        if !self.running {
            let target = TARGET[self.slot];
            r[0] = target;
            r[1] = us;
            r[4] = read(STATUS) >> 27 & 1;
            change(PERIOD, MASK | ARM, target);
            r[2] = read(PERIOD);
            if r[2] != (self.original & !MASK) | target {
                self.slot = 3;
                return;
            }
            change(PERIOD, ARM, ARM);
            r[3] = read(PERIOD);
            self.last = read(STATUS) >> 27 & 1;
            r[5] = self.last;
            self.running = true;
        }
        let elapsed = us - r[1];
        let status = read(STATUS);
        let flag = status >> 27 & 1;
        if self.last != flag {
            r[6] += 1;
            self.last = flag;
        }
        // Encode time + 1 so zero means the event was never observed.
        if flag == 0 && r[7] == 0 {
            r[7] = elapsed + 1;
        }
        if flag == 1 && r[7] != 0 && r[8] == 0 {
            r[8] = elapsed + 1;
        }
        if elapsed >= DEADLINE {
            r[9] = flag;
            r[10] = status & MASK;
            r[11] = read(STATUS + 4) & MASK;
            change(PERIOD, MASK | ARM, self.original);
            self.slot += 1;
            self.running = false;
        }
    }
    pub(in crate::port::wifi) fn observe(&self, r: &mut [u32]) {
        r[5] += u32::from(r[2..5] != policies());
        r[6] |= u32::from(mac(0xe24) != 0) | u32::from(mac(0xe28) != 0) << 1;
        r[7] |= mac(0x354);
        r[8] |= mac(0x32c);
        r[9] += u32::from(ports_idle());
        r[15] += u32::from(mac(0xa8) >> 16 != 0);
    }
    pub(in crate::port::wifi) fn stop(self, row: &mut [u32]) {
        if self.original & ARM == 0 && read(PERIOD) != self.original {
            change(PERIOD, MASK | ARM, self.original);
        }
        row[1] = u32::from(read(PERIOD) == self.original);
    }
}

/// Read-only RX end evidence. Never export metadata or hardware addresses.
pub(in crate::port::wifi) struct Ends {
    before: [u32; 6],
    #[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
    previous: [u32; 6],
    #[cfg(feature = "auto6-lab")]
    expected_gate: u32,
    last: u32,
}
fn end_fields() -> [u32; 6] {
    [
        mac(0xa8) & 0xffff00ff,
        mac(0xe24),
        mac(0xe28),
        mac(0x3b0),
        mac(0x3ac),
        mac(0x3a8),
    ]
}
fn mask(a: [u32; 6], b: [u32; 6]) -> u32 {
    let mut bits = 0;
    for i in 0..6 {
        bits |= u32::from(a[i] != b[i]) << i;
    }
    bits
}
impl Ends {
    pub(in crate::port::wifi) fn new(row: &mut [u32], _held: bool, _tracking: bool) -> Self {
        let before = end_fields();
        #[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
        {
            let r = &mut row[super::super::DETAIL - 231..super::super::DETAIL + 14 - 231];
            r[8] = policy46();
            r[9] = read(FIELDS) & 0x3ffff;
            r[12] = r[9];
        }
        row[2] = mask(before, [0; 6]);
        Self {
            before,
            last: 0,
            #[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
            previous: before,
            #[cfg(feature = "auto6-lab")]
            expected_gate: if _held {
                slos_rt::c6_agc_watch::gate(_tracking)
            } else {
                0x81
            },
        }
    }
    pub(in crate::port::wifi) fn poll(&mut self, us: u32, row: &mut [u32]) {
        // Exactly 7,500 deadlines in the first 240 ms. No retries after RX stop.
        if row[0] >= 7500 || us < (row[0] + 1) * 32 {
            return;
        }
        #[cfg(feature = "track6-lab")]
        {
            use slos_rt::c6_agc_watch::{BASE, WORDS, push};
            let k = BASE - 231;
            let raw = read(0x600a708c);
            #[cfg(feature = "noise6-lab")]
            {
                use slos_rt::c6_noise;
                let n = c6_noise::BASE - 231;
                c6_noise::push(
                    (&mut row[n..n + c6_noise::WORDS]).try_into().unwrap(),
                    raw,
                    read(super::noise::CTRL),
                );
            }
            push(
                (&mut row[k..k + WORDS]).try_into().unwrap(),
                raw,
                read(super::GAIN) & (1 << 29) != 0,
            );
        }
        let v = end_fields();
        #[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
        {
            // row starts at index 231. Transition counter follows the 14 diagnostic fields.
            row[super::super::DETAIL + 14 - 231] += u32::from(self.previous != v);
            self.previous = v;
            let r = &mut row[super::super::DETAIL - 231..super::super::DETAIL + 14 - 231];
            let value = read(FIELDS) & 0x3ffff;
            r[10] += u32::from(value != r[12]);
            r[11] += u32::from(value != r[5]);
            r[12] = value;
            r[13] |= r[8] ^ policy46();
            #[cfg(feature = "auto6-lab")]
            {
                r[4] |= (super::sample() & 0x1ff) ^ self.expected_gate;
            }
        }
        row[0] += 1;
        row[1] = row[1].max(us - self.last);
        self.last = us;
        row[3] |= mask(v, [0; 6]);
        row[4] |= mask(v, self.before);
    }
}

// Only read bits used in the C6 CCA and RX policy read-modify-write
// routines. No interrupt ACK, no policy modification.
#[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
fn policy46() -> u32 {
    (mac(0xc5c) >> 28) | ((mac(0xc40) & 4) << 2)
}

/// Reuse the sweep latch protocol. Both runs return to the same saved
/// controls before applying profile 5. Never write gain memory.
#[cfg(feature = "split6-lab")]
pub(in crate::port::wifi) fn release(reverse: bool, out: &mut [u32]) {
    let saved = [GAIN, LATCH, AUTO, SELECT].map(read);
    let [gain, latch, auto, select] = saved;
    assert_eq!(gain & HOLD | latch & FORCE | select & 1, 0);
    assert_ne!(auto & (1 << 27), 0);
    assert!(ports_idle());
    for (r, index) in
        out.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(if reverse { [0, 16] } else { [16, 0] })
    {
        change(GAIN, HOLD, HOLD);
        change(LATCH, 0xff80_0000, index << 24);
        delay(4);
        change(LATCH, FORCE, FORCE);
        delay(36);
        assert_eq!(read(LATCH) & 0xff80_0000, index << 24 | FORCE);
        r[0] = index;
        r[1] = read(FIELDS) & 0x3ffff;
        change(LATCH, FORCE, 0);
        delay(4);
        r[2] = read(FIELDS) & 0x3ffff;
        change(LATCH, 0xff00_0000, latch);
        change(GAIN, HOLD, gain);
        delay(50);
        r[3] = read(FIELDS) & 0x3ffff;
        assert_eq!([GAIN, LATCH, AUTO, SELECT].map(read), saved);
        assert!(ports_idle());
    }
}
