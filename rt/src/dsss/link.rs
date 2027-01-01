//! Long-preamble, SERVICE=0, 1 Mbit/s DSSS data path. No hardware access.
//! The producer and consumer exchange signed complex chips at one sample
//! per chip. The caller supplies timing and a separate MAC buffer per side.
use super::{BARKER, Chip, Error, Kind, demod_into, header_crc};
use crate::{
    c6_wifi::checked_mpdu,
    wifi::{self, Address, FCS, HEADER, MAX_RAW, Station},
};
use core::iter::FusedIterator;

pub mod lab;

pub const CAPACITY: usize = MAX_RAW + FCS;
const PREFIX: usize = 24; // 128 SYNC + 16 SFD + 48 PLCP header bits
pub const CHIPS_PER_BYTE: usize = 8 * BARKER.len();

/// Minimal station data subset. Address, duplicate and BSS checks remain
/// the responsibility of Station::receive on the downlink.
fn data(frame: &[u8]) -> bool {
    frame[0] == 8 && matches!(frame[1] & 0xc7, 1 | 2) && frame[22] & 15 == 0
}

/// Pull one chip at a time or fill arbitrarily sized output blocks.
/// One instance owns the scrambling and differential state of one PPDU.
pub struct DataTx<'a> {
    prefix: [u8; PREFIX],
    psdu: &'a [u8],
    history: u8,
    sign: i8,
    symbol: usize,
    chip: usize,
}

impl<'a> DataTx<'a> {
    /// Accept exactly one MAC frame including the original four-byte FCS.
    pub fn new(psdu: &'a [u8]) -> Result<Self, Error> {
        if !(HEADER + FCS..=CAPACITY).contains(&psdu.len()) {
            return Err(Error::Length);
        }
        let raw = checked_mpdu(psdu).ok_or(Error::Fcs)?;
        if !data(raw) {
            return Err(Error::Frame);
        }
        Ok(Self::build(psdu))
    }

    /// Form a station MPDU and append FCS exactly once. A full-size scratch
    /// buffer makes the operation infallible after the MAC commits its sequence.
    pub fn uplink(
        station: &mut Station,
        destination: Address,
        body: &[u8],
        scratch: &'a mut [u8; CAPACITY],
    ) -> Result<Self, wifi::Error> {
        let n = station.transmit(destination, body, scratch)?;
        let size = wifi::append_fcs(scratch, n)?;
        Ok(Self::build(&scratch[..size]))
    }

    /// Serialize one local AP response to a configured peer or group.
    pub fn downlink(
        ap: &mut wifi::ApPeer,
        destination: Address,
        body: &[u8],
        scratch: &'a mut [u8; CAPACITY],
    ) -> Result<Self, wifi::Error> {
        let n = ap.transmit(destination, body, scratch)?;
        let size = wifi::append_fcs(scratch, n)?;
        Ok(Self::build(&scratch[..size]))
    }

    fn build(psdu: &'a [u8]) -> Self {
        let [lo, hi] = ((psdu.len() * 8) as u16).to_le_bytes();
        let fields = [10, 0, lo, hi];
        let mut prefix = [0xff; PREFIX];
        prefix[16..18].copy_from_slice(&[0xa0, 0xf3]);
        prefix[18..22].copy_from_slice(&fields);
        prefix[22..].copy_from_slice(&header_crc(fields).to_le_bytes());
        // Z1..Z7 = 1101100, newest bit in bit 0.
        Self {
            prefix,
            psdu,
            history: 0b0011011,
            sign: 1,
            symbol: 0,
            chip: 0,
        }
    }

    /// A short return ends the packet. The unused suffix is untouched.
    pub fn fill(&mut self, dst: &mut [Chip]) -> usize {
        let n = self.len().min(dst.len());
        for (slot, chip) in dst[..n].iter_mut().zip(self) {
            *slot = chip;
        }
        n
    }
}

impl Iterator for DataTx<'_> {
    type Item = Chip;
    fn next(&mut self) -> Option<Chip> {
        if self.chip == 0 {
            let i = self.symbol / 8;
            let byte = if i < PREFIX {
                self.prefix[i]
            } else {
                *self.psdu.get(i - PREFIX)?
            };
            let bit = byte >> (self.symbol % 8);
            let raw = (bit ^ (self.history >> 3) ^ (self.history >> 6)) & 1;
            self.history = ((self.history << 1) | raw) & 127;
            if raw != 0 {
                self.sign = -self.sign;
            }
        }
        let value = self.sign * BARKER[self.chip] as i8;
        self.chip += 1;
        if self.chip == BARKER.len() {
            self.chip = 0;
            self.symbol += 1;
        }
        Some([value, 0])
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left =
            (PREFIX + self.psdu.len()) * CHIPS_PER_BYTE - self.symbol * BARKER.len() - self.chip;
        (left, Some(left))
    }
}
impl ExactSizeIterator for DataTx<'_> {}
impl FusedIterator for DataTx<'_> {}

/// Fixed private receive storage. No partial or stale bytes on the API.
pub struct DataRx([u8; CAPACITY]);
impl Default for DataRx {
    fn default() -> Self {
        Self::new()
    }
}
impl DataRx {
    pub const fn new() -> Self {
        Self([0; CAPACITY])
    }

    /// Start exactly at the first SYNC chip. On success consume only this
    /// PPDU and lend the checked frame (including FCS) to the MAC. On error
    /// the caller must reacquire timing. Do not log the contents.
    pub fn aligned(&mut self, chips: &mut impl Iterator<Item = Chip>) -> Result<&[u8], Error> {
        let symbol = || {
            let mut z = [0; 2];
            for s in BARKER {
                let [i, q] = chips.next()?;
                z[0] += s * i32::from(i);
                z[1] += s * i32::from(q);
            }
            Some(z)
        };
        let report = demod_into(0, symbol, |_| true, &mut self.0)?;
        let psdu = &self.0[..report.octets];
        if report.kind != Kind::Data || !data(psdu) {
            return Err(Error::Frame);
        }
        Ok(psdu)
    }
}
