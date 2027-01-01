//! Two linked fixed-size RX descriptors. No device-provided pointer is dereferenced.
//! Layout is a board hypothesis, see PORT.md. A valid FCS alone is not proof of RF.
use core::sync::atomic::{Ordering::SeqCst, fence};
unsafe extern "C" {
    static mut _reserve_start: [u32; 65536];
}
const SIZE: usize = 1700;
const SLOT: usize = 0x20000;
const MARK: u32 = 0x3cac_69e1;
const OWN: u32 = (1 << 31) | ((SIZE as u32) << 14) | SIZE as u32;
const FIRST: usize = 0x100;
const BUFFER: usize = 0x1000;
const PITCH: usize = 0x5000;

pub(super) struct Chain {
    base: usize,
}
impl Chain {
    pub(super) fn prepare(bank: usize) -> Self {
        let start = core::ptr::addr_of_mut!(_reserve_start) as usize;
        assert_eq!(start, 0x40820000);
        assert!(bank < 2);
        let chain = Self {
            base: start + bank * SLOT,
        };
        // Write canaries across the entire reserved half, including the unused gap.
        for off in (0..SLOT).step_by(4) {
            chain.store(off, MARK);
        }
        for i in 0..2 {
            let d = FIRST + i * 32;
            let buf = BUFFER + i * PITCH;
            for j in (0..SIZE).step_by(4) {
                chain.store(buf + j, 0);
            }
            chain.store(d + 4, (chain.base + buf) as u32);
            chain.store(d + 8, if i == 0 { chain.address() + 32 } else { 0 });
            fence(SeqCst);
            chain.store(d, OWN);
        }
        fence(SeqCst);
        chain
    }
    pub(super) fn address(&self) -> u32 {
        (self.base + FIRST) as u32
    }
    fn store(&self, off: usize, v: u32) {
        // SAFETY: private aligned offsets inside this linker-reserved half.
        // Only before publishing the base or after verified reset.
        unsafe { core::ptr::without_provenance_mut::<u32>(self.base + off).write_volatile(v) }
    }
    fn load(&self, off: usize) -> u32 {
        // SAFETY: same bounds as store, exclusively after reset.
        unsafe { core::ptr::without_provenance::<u32>(self.base + off).read_volatile() }
    }
    /// Only after MAC reset, zero NEXT and the original base readback.
    pub(super) fn retire(self, _target: &[u8]) -> [u32; 11] {
        fence(SeqCst);
        let mut status = [0; 11];
        for i in 0..2 {
            let d = FIRST + i * 32;
            let buf = BUFFER + i * PITCH;
            let ctrl = self.load(d);
            let n = ((ctrl >> 14) & 0x3fff) as usize;
            let returned =
                ctrl >> 30 == 1 && ctrl & 0x3fff == SIZE as u32 && (1..=SIZE).contains(&n);
            if returned {
                status[0] |= 1 << i;
            } else if ctrl != OWN {
                // Unknown ownership/length must never count as completion.
                status[0] |= 1 << (6 + i);
            }
            if self.load(d + 4) != (self.base + buf) as u32
                || self.load(d + 8) != if i == 0 { self.address() + 32 } else { 0 }
            {
                status[0] |= 1 << (i + 2);
            }
            if (0..SIZE).step_by(4).any(|j| self.load(buf + j) != 0) {
                status[0] |= 1 << (i + 4);
            }
            if returned {
                // SAFETY: RX is quiescent, use only the known local buffer.
                let bytes =
                    unsafe { core::slice::from_raw_parts((self.base + buf) as *const u8, n) };
                #[cfg(any(feature = "quiet6-lab", feature = "split6-lab"))]
                {
                    status[5 + i] = n as u32;
                    if let Some((len, valid)) = slos_rt::c6_wifi::length_and_fcs(bytes) {
                        status[7 + i] = len;
                        status[9] |= u32::from(valid) << i;
                    }
                }
                match slos_rt::c6_wifi::classify(bytes) {
                    Some(slos_rt::c6_wifi::Kind::Data) => status[1] |= 1 << i,
                    Some(slos_rt::c6_wifi::Kind::Beacon) if cfg!(feature = "phy-lab") => {
                        status[3] |= 1 << i;
                        #[cfg(any(feature = "gain-lab", feature = "ref6-lab"))]
                        if slos_rt::c6_wifi::beacon_channel(bytes) == Some(6) {
                            status[4] |= 1 << i;
                            #[cfg(feature = "beacon6-lab")]
                            if slos_rt::c6_wifi::target_beacon(bytes, _target) {
                                status[10] |= 1 << i;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for off in (0..SLOT).step_by(4) {
            if !(0..2).any(|i| {
                let d = FIRST + i * 32;
                let buf = BUFFER + i * PITCH;
                (d..d + 12).contains(&off) || (buf..buf + SIZE).contains(&off)
            }) && self.load(off) != MARK
            {
                status[2] += 1;
            }
            self.store(off, 0);
        }
        fence(SeqCst);
        status
    }
}
