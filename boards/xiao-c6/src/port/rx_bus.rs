//! C6 RX-only selector 1. Shared by the two mutually exclusive startup labs.
use crate::now;
use core::sync::atomic::{Ordering::SeqCst, fence};
const BUS: usize = 0x600a_0904;
const CLOCK: usize = 0x600a_0910;
fn read(reg: usize) -> u32 {
    // SAFETY: fixed aligned FE register with clock enabled during HP startup.
    unsafe { core::ptr::without_provenance::<u32>(reg).read_volatile() }
}
fn write(reg: usize, v: u32) {
    // SAFETY: HP has exclusive control of this RX command port.
    unsafe { core::ptr::without_provenance_mut::<u32>(reg).write_volatile(v) }
    fence(SeqCst);
}
fn delay(us: u64) {
    let start = now();
    while now() - start < us {
        core::hint::spin_loop()
    }
}

fn idle() {
    let start = now();
    while read(CLOCK) >> 31 != 0 {
        assert!(now() - start < 50, "RX bus busy")
    }
}

pub(super) fn pair(values: [u32; 2]) {
    assert!(
        matches!(values, [0 | 0x189, 0 | 0x100])
            || (cfg!(feature = "gaincode6-lab") && matches!(values, [0x189, 112 | 254]))
    );
    let saved = read(BUS);
    for (index, value) in values.into_iter().enumerate() {
        idle();
        let cmd = (saved & !0x1fffe) | 4 | (((index as u32) + 1) << 15) | (value << 6);
        write(BUS, cmd);
        write(BUS, cmd | 2);
        delay(2);
        write(BUS, cmd);
        delay(5);
        idle();
        assert_eq!(read(BUS), cmd);
    }
}
