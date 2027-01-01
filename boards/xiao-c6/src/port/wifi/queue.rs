//! Publish once while RX is stopped. Never read descriptor memory until reset.
use super::{EVENTS, READY, RX_BASE, RX_CTL, RX_LAST, RX_NEXT, Row, delay, read, write};
use slos_rt::c6_queue::{MASK, passive};
const FILTER: usize = 0xe4;

fn stopped(head: u32, ready: u32) -> u32 {
    let next = read(RX_NEXT);
    u32::from(read(RX_CTL) == 0)
        | (u32::from(read(RX_BASE) == 0x800000 | head) << 1)
        | (u32::from(read(RX_LAST) == 0 && read(EVENTS) == 0) << 2)
        | (u32::from(read(READY) == ready) << 3)
        | (u32::from(next == 0 || next == head) << 4)
        | (u32::from(next == head) << 5)
}
pub(super) struct Pending {
    head: u32,
    original: u32,
    selected: u32,
}
impl Pending {
    pub(super) fn publish(head: u32, r: &mut Row) -> Self {
        assert_eq!(
            [
                read(RX_CTL),
                read(RX_NEXT),
                read(RX_LAST),
                read(EVENTS),
                read(READY)
            ],
            [0; 5]
        );
        let original = read(FILTER);
        write(RX_BASE, 0x800000 | head);
        delay(5);
        r[172] = stopped(head, 0);
        assert!(matches!(r[172], 31 | 63));
        r[174] = original & MASK;
        Self {
            head,
            original,
            selected: if r[88] == 20 {
                passive(original)
            } else {
                original
            },
        }
    }
    pub(super) fn configure(&self, r: &mut Row) -> bool {
        r[173] = stopped(self.head, 1);
        if r[173] != 63 || read(FILTER) != self.original {
            return false;
        }
        if self.selected != self.original {
            write(FILTER, self.selected)
        }
        let current = read(FILTER);
        r[175] = current & MASK;
        current == self.selected && stopped(self.head, 1) == 63
    }
    pub(super) fn observe(&self) -> u32 {
        read(FILTER) & MASK
    }
    pub(super) fn withdraw(&self, r: &mut Row) {
        assert_eq!(read(RX_CTL), 0);
        r[178] = 1;
        if self.selected != self.original {
            write(FILTER, (read(FILTER) & !MASK) | (self.original & MASK));
        }
        r[179] = self.observe();
        assert_eq!(r[179], self.original & MASK);
    }
    pub(super) fn verify_reset(&self, r: &mut Row) {
        r[180] = self.observe();
        r[181] = u32::from(
            read(FILTER) == self.original
                && read(RX_CTL) == 0
                && read(RX_NEXT) == 0
                && read(RX_LAST) == 0
                && read(EVENTS) == 0
                && read(RX_BASE) == 0x800000,
        );
        assert_eq!(r[181], 1);
    }
}
