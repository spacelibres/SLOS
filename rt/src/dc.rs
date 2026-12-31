//! Bounded, receive-only DC trim. Units are offset-binary sums over 4096
//! pairs. The algorithm never infers frequency, signal origin or RF gain.
pub const CENTER: u32 = 512 * 4096;
const MAX: u32 = 1023 * 4096;
pub type Sums = [u32; 2]; // [I,Q]
pub type Sweep = [[Sums; 2]; 4]; // [control][low,high][I,Q]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Response {
    // Strong pair in [I, Q] order. Span is positive across 32 trim steps.
    span: [i32; 2],
}

impl Response {
    /// Reject ambiguous axes, insufficient slope or unbracketed zero.
    pub fn fit(sweep: Sweep) -> Option<Self> {
        let mut span = [0; 2];
        for (k, [lo, hi]) in sweep.into_iter().enumerate() {
            if lo.into_iter().chain(hi).any(|x| x > MAX) {
                return None;
            }
            let axis = 1 - k % 2;
            let cross = 1 - axis;
            let delta = hi[axis] as i32 - lo[axis] as i32;
            if !(12 * 4096..=48 * 4096).contains(&delta) || hi[cross].abs_diff(lo[cross]) > 3 * 4096
            {
                return None;
            }
            if k < 2 {
                if lo[axis] >= CENTER || hi[axis] <= CENTER {
                    return None;
                }
                span[axis] = delta;
            }
        }
        Some(Self { span })
    }

    /// Two independent integer corrections. Nearest code, ties away
    /// from zero. No extrapolation beyond measured endpoints.
    pub fn step(&self, current: [u32; 2], sums: Sums) -> Option<[u32; 2]> {
        let mut next = [0; 2];
        for axis in 0..2 {
            if !(240..=272).contains(&current[axis]) || sums[axis] > MAX {
                return None;
            }
            let e = CENTER as i32 - sums[axis] as i32;
            let span = self.span[axis];
            let correction = e.signum() * ((e.abs() * 32 + span / 2) / span);
            let target = current[axis] as i32 + correction;
            if !(240..=272).contains(&target) {
                return None;
            }
            next[axis] = target as u32;
        }
        Some(next)
    }
}
