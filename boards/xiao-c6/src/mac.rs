//! USB fixture for standard station data frames. Only compiled into mac-lab.
//! One request in flight. No interrupts, ADC code, RF or DMA mappings here.
use super::{Tx, Usb};
use slos_rt::wifi::{Error, FCS, HEADER, MAX_RAW, Station, append_fcs};
pub const CAP: usize = 2 + MAX_RAW + FCS;
pub struct Bridge {
    sta: Station,
    bytes: [u8; CAP],
    used: usize,
    need: usize,
    last: u64,
}
impl Bridge {
    pub fn new() -> Self {
        Self {
            sta: Station::new([2, 0, 0, 0, 0, 1], [2, 0, 0, 0, 0, 2], 4094).unwrap(),
            bytes: [0; CAP],
            used: 0,
            need: 0,
            last: 0,
        }
    }
    pub fn start(&mut self, now: u64) {
        self.need = 2;
        self.last = now;
    }
    fn clear(&mut self) {
        self.bytes[..self.used].fill(0);
        self.used = 0;
        self.need = 0;
    }
    fn reply(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        let frame = self.sta.receive(&self.bytes[2..self.used])?;
        let n = self.sta.transmit(frame.source, frame.body, &mut out[2..])?;
        let size = append_fcs(&mut out[2..], n)?;
        out[..2].copy_from_slice(&(size as u16).to_le_bytes());
        Ok(size + 2)
    }
    /// At most one buffered USB read per foreground iteration.
    pub fn poll(&mut self, now: u64, usb: &mut Usb, tx: &mut Tx) -> bool {
        if self.need == 0 {
            return false;
        }
        if now - self.last >= 50_000 {
            self.clear();
            tx.append(&[0, 0, 0]);
            return true;
        }
        if !usb.read_ready() {
            return true;
        }
        let count = usb
            .read_buffered(&mut self.bytes[self.used..self.need])
            .unwrap_or(0);
        if count == 0 {
            return true;
        }
        self.used += count;
        self.last = now;
        if self.used == self.need {
            if self.need == 2 {
                let n = u16::from_le_bytes([self.bytes[0], self.bytes[1]]) as usize;
                if (HEADER + FCS..=MAX_RAW + FCS).contains(&n) {
                    self.need += n;
                    return true;
                }
                tx.append(&[0, 0, Error::Length as u8]);
            } else {
                match self.reply(&mut tx.bytes) {
                    Ok(n) => tx.len = n,
                    Err(e) => tx.append(&[0, 0, e as u8]),
                }
            }
            self.clear();
        }
        true
    }
}
