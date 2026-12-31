//! One opt-in stream of synthetic records. No input data or tunable length.
use super::{Tx, now, stats};
use core::fmt::Write;

#[derive(Default)]
pub(super) struct Trial {
    used: bool,
    index: Option<u32>,
    start: Option<(u64, u32, u32)>,
    longest: (u64, u32, u32),
}
impl Trial {
    pub(super) fn start(&mut self) -> bool {
        if self.used {
            return false;
        }
        self.used = true;
        self.index = Some(0);
        true
    }
    /// Count only a continuous run of non-ready observations with queued
    /// bytes. No time spent formatting or generating payload is counted.
    pub(super) fn observe(&mut self, blocked: bool, blocks: u32) {
        if self.index.is_none() {
            return;
        }
        if blocked {
            self.start.get_or_insert_with(|| (now(), stats().0, blocks));
        } else if let Some((t, ack, b)) = self.start.take() {
            let dt = now() - t;
            if dt > self.longest.0 {
                self.longest = (dt, stats().0.wrapping_sub(ack), blocks.wrapping_sub(b));
            }
        }
    }
    pub(super) fn produce(&mut self, tx: &mut Tx) -> bool {
        let Some(i) = self.index else { return false };
        if i == 4096 {
            self.index = None;
            let (us, acks, feeds) = self.longest;
            writeln!(tx, "PAUSE {us} {acks} {feeds} rf=0").unwrap();
        } else {
            tx.append(&i.to_le_bytes());
            tx.append(&[i as u8 ^ 0xa5; 188]);
            self.index = Some(i + 1);
        }
        true
    }
}
