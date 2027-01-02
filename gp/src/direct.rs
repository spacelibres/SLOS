//! One pending application block, plus the bounded RT FIFO. Reassociation
//! does not reset either the delivery cursor or the authenticated poll counter.
pub const BLOCKS: u32 = 2048;
pub const PERIOD_US: u32 = 10000;

#[derive(Default)]
pub struct Window {
    high: u64,
    committed: u32,
    offered: bool,
}
impl Window {
    pub fn cursor(&self) -> u32 {
        self.committed
    }
    pub fn offer(&mut self) {
        self.offered = self.committed < BLOCKS;
    }
    /// Only call after the peer's request has been authenticated.
    /// true releases the pending block. Retries hold the same block.
    pub fn poll(&mut self, serial: u64, next: u32) -> Option<bool> {
        if serial <= self.high {
            return None;
        }
        if next != self.committed && !(self.offered && next == self.committed + 1) {
            return None;
        }
        self.high = serial;
        let release = next != self.committed;
        if release {
            self.committed = next;
            self.offered = false
        }
        Some(release)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_replay_skip_or_double_release() {
        let mut s = Window::default();
        for n in 0..BLOCKS {
            let c = u64::from(n) * 4 + 1;
            assert_eq!(s.poll(c, n + 1), None);
            assert_eq!(s.poll(c, n), Some(false));
            s.offer();
            assert_eq!(s.poll(c, n + 1), None);
            assert_eq!(s.poll(c + 1, n + 2), None);
            assert_eq!(s.poll(c + 2, n), Some(false));
            assert_eq!(s.poll(c + 1, n + 1), None);
            assert_eq!(s.poll(c + 3, n + 1), Some(true));
        }
        s.offer();
        assert_eq!(s.poll(u64::MAX, BLOCKS + 1), None);
        assert_eq!(s.cursor(), BLOCKS);
    }
}
