//! Finite capture statistics. Activity does not establish radio reception.
/// Sign-extend the low ten bits of a packed component.
pub const fn signed10(bits: u32) -> i16 {
    ((bits as i16) << 6) >> 6
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Window {
    last: Option<(i16, i16)>,
    pub written: u32,
    pub changes: [u32; 2],
    pub rails: u32,
    pub nonzero: u32,
}

impl Window {
    /// Skip untouched words and never count a transition across a hole.
    pub fn push(&mut self, sample: Option<(i16, i16)>, low: i16, high: i16) {
        if let Some((i, q)) = sample {
            self.nonzero = self.nonzero.saturating_add(u32::from(i != 0 || q != 0));
            self.written = self.written.saturating_add(1);
            if let Some((x, y)) = self.last {
                self.changes[0] = self.changes[0].saturating_add(u32::from(x != i));
                self.changes[1] = self.changes[1].saturating_add(u32::from(y != q));
            }
            self.rails = self.rails.saturating_add(
                u32::from(i <= low || i >= high) + u32::from(q <= low || q >= high),
            );
        }
        self.last = sample;
    }
}

/// Integer statistics of up to 4096 signed ten-bit pairs. Accumulate
/// offset-binary codes (signed value + 512), without retaining payload.
#[derive(Default)]
pub struct Moments {
    count: u32,
    sides: [[u32; 4]; 2],
    overflow: bool,
}
impl Moments {
    pub fn push(&mut self, word: u32) {
        if self.count >= 4096 {
            self.overflow = true;
            return;
        }
        for (row, code) in self.sides.iter_mut().zip([word, word >> 10]) {
            let x = (code & 1023) ^ 512;
            if self.count == 0 {
                row[0] = x;
            }
            row[0] = row[0].min(x);
            row[1] = row[1].max(x);
            row[2] += x;
            row[3] += x * x;
        }
        self.count += 1;
    }
    pub fn finish(self) -> Option<[[u32; 4]; 2]> {
        (self.count == 4096 && !self.overflow).then_some(self.sides)
    }
}
