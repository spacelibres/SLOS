//! C6 symmetric prefilter. Each tap weights one consecutive group of 128.
//! The center tap is followed by the coefficients at distances 1..24.
pub const TAPS: [i32; 25] = [
    1994, 1937, 1777, 1529, 1223, 892, 567, 277, 45, -120, -217, -252, -238, -194, -135, -74, -23,
    14, 35, 42, 40, 31, 21, 12, 6,
];
pub const GROUP: u32 = 128;
pub const WINDOW: u32 = 49 * GROUP;
pub const STRIDE: u32 = 1024;
pub const LIMIT: i32 = 684672;
#[inline(always)]
fn round(v: i32) -> i32 {
    v.wrapping_add(1024).wrapping_sub(i32::from(v < 0)) >> 11
}
/// Keep a mirrored window for sequential access without a per-tap modulus.
#[derive(Clone, Copy)]
pub(crate) struct History {
    buf: [[i32; 2]; 98],
    head: usize,
    started: bool,
}
impl Default for History {
    fn default() -> Self {
        Self {
            buf: [[0; 2]; 98],
            head: 0,
            started: false,
        }
    }
}
impl History {
    #[inline(always)]
    pub(crate) fn enter(&mut self, pair: [i32; 2]) {
        if !self.started {
            self.buf.fill(pair);
            self.started = true;
        }
        self.buf[self.head] = pair;
        self.buf[49 + self.head] = pair;
        self.head = if self.head == 48 { 0 } else { self.head + 1 };
    }
    #[inline(never)]
    pub(crate) fn output(&self) -> [i32; 2] {
        let w: &[[i32; 2]; 49] = self.buf[self.head..][..49].try_into().unwrap();
        let mut i = w[24][0].wrapping_mul(TAPS[0]);
        let mut q = w[24][1].wrapping_mul(TAPS[0]);
        // Valid inputs are bounded by 65536 * 21396. Use wrapping arithmetic
        // until retire has rejected malformed high bits in the detached bank.
        macro_rules! mac {
            ($k:literal) => {{
                let a = w[24 - $k];
                let b = w[24 + $k];
                i = i.wrapping_add(a[0].wrapping_add(b[0]).wrapping_mul(TAPS[$k]));
                q = q.wrapping_add(a[1].wrapping_add(b[1]).wrapping_mul(TAPS[$k]));
            }};
        }
        mac!(1);
        mac!(2);
        mac!(3);
        mac!(4);
        mac!(5);
        mac!(6);
        mac!(7);
        mac!(8);
        mac!(9);
        mac!(10);
        mac!(11);
        mac!(12);
        mac!(13);
        mac!(14);
        mac!(15);
        mac!(16);
        mac!(17);
        mac!(18);
        mac!(19);
        mac!(20);
        mac!(21);
        mac!(22);
        mac!(23);
        mac!(24);
        [round(i), round(q)]
    }
}
/// Scalar convolution in chronological sample order, independent of the bank
/// reducer. Missing prehistory repeats the first 128 samples as a group.
pub fn reference(bin: u32, index: u32) -> [i32; 2] {
    let mut acc = [0i64; 2];
    let last = index.wrapping_mul(8).wrapping_add(7);
    for lag in 0..WINDOW {
        let age = lag / GROUP;
        let at = last.saturating_sub(age).wrapping_mul(GROUP) + lag % GROUP;
        let [x, y] = crate::relay::tone(bin, at);
        let c = i64::from(TAPS[age.abs_diff(24) as usize]);
        acc[0] += c * i64::from(x);
        acc[1] += c * i64::from(y);
    }
    acc.map(|s| ((s + 1024 * s.signum()) / 2048) as i32)
}

/// Scalar convolution in chronological sample order, independent of the bank
/// reducer. Missing prehistory repeats the first 256 samples as a group.
pub fn reference_v29(bin: u32, index: u32) -> [i32; 2] {
    const GROUP: u32 = 256;
    const WINDOW: u32 = 25 * GROUP;
    const TAPS: [i32; 13] = [
        1996, 1780, 1227, 569, 45, -219, -242, -138, -26, 34, 40, 22, 6,
    ];
    let mut acc = [0i64; 2];
    let last = index.wrapping_mul(4).wrapping_add(3);
    for lag in 0..WINDOW {
        let age = lag / GROUP;
        let at = last.saturating_sub(age).wrapping_mul(GROUP) + lag % GROUP;
        let [x, y] = crate::relay::tone(bin, at);
        let c = i64::from(TAPS[age.abs_diff(12) as usize]);
        acc[0] += c * i64::from(x);
        acc[1] += c * i64::from(y);
    }
    acc.map(|s| ((s + 1024 * s.signum()) / 2048) as i32)
}
