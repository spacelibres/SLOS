//! C6 symmetric prefilter. Each tap weights one consecutive group of 256.
//! The center tap is followed by the coefficients at distances 1..12.
pub const TAPS: [i32; 13] = [
    1996, 1780, 1227, 569, 45, -219, -242, -138, -26, 34, 40, 22, 6,
];
pub const GROUP: u32 = 256;
pub const WINDOW: u32 = 25 * GROUP;
pub const STRIDE: u32 = 1024;
pub const LIMIT: i32 = 684288;
#[inline(always)]
fn round(v: i32) -> i32 {
    v.wrapping_add(1024).wrapping_sub(i32::from(v < 0)) >> 11
}
/// Keep a mirrored window for sequential access without a per-tap modulus.
#[derive(Clone, Copy)]
pub(crate) struct History {
    buf: [[i32; 2]; 50],
    head: usize,
    started: bool,
}
impl Default for History {
    fn default() -> Self {
        Self {
            buf: [[0; 2]; 50],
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
        self.buf[25 + self.head] = pair;
        self.head = if self.head == 24 { 0 } else { self.head + 1 };
    }
    #[inline(never)]
    pub(crate) fn output(&self) -> [i32; 2] {
        let w: &[[i32; 2]; 25] = self.buf[self.head..][..25].try_into().unwrap();
        let mut i = w[12][0].wrapping_mul(TAPS[0]);
        let mut q = w[12][1].wrapping_mul(TAPS[0]);
        // Valid inputs are bounded by 131072 * 10692. Use wrapping arithmetic
        // until retire has rejected malformed high bits in the detached bank.
        macro_rules! mac {
            ($k:literal) => {{
                let a = w[12 - $k];
                let b = w[12 + $k];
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
        [round(i), round(q)]
    }
}
/// Scalar convolution in chronological sample order, independent of the bank
/// reducer. Missing prehistory repeats the first 256 samples as a group.
pub fn reference(bin: u32, index: u32) -> [i32; 2] {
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
