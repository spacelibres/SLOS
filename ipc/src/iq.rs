//! IQS1 wire frames. No native struct casts, allocation or instrument control.
//! Layout documented by ESPARGOS esp-sdr 3ab3b65b, docs/iq-stream.md.
pub const HEADER: usize = 24;
pub const MAX_FRAME: usize = HEADER + 1024 + 4;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Header,
    Length,
    Crc,
    Format,
    Order,
    Overflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub bits: u8,
    pub decimation: u16,
    pub shift: u8,
}
impl Format {
    pub fn valid(self) -> bool {
        matches!(self.bits, 8 | 16)
            && self.decimation.is_power_of_two()
            && (64..=1024).contains(&self.decimation)
            && self.shift <= 24
    }
}
#[derive(Debug)]
pub struct Frame<'a> {
    pub sequence: u32,
    pub first: u64,
    pub count: u16,
    pub flags: u8,
    pub gain: u8,
    pub format: Format,
    data: &'a [u8],
}
fn u16_at(h: &[u8], k: usize) -> u16 {
    u16::from_le_bytes([h[k], h[k + 1]])
}
impl<'a> Frame<'a> {
    /// Validate before using a device-supplied length to read any payload.
    pub fn size(h: &[u8]) -> Result<usize, Error> {
        if h.len() < HEADER || &h[..4] != b"IQS1" || h[19] & !3 != 0 {
            return Err(Error::Header);
        }
        if !Self::format(h).valid() {
            return Err(Error::Format);
        }
        let payload = usize::from(u16_at(h, 16)) * (h[18] as usize / 4);
        if !(1..=1024).contains(&payload) {
            return Err(Error::Length);
        }
        Ok(HEADER + payload + 4)
    }
    fn format(h: &[u8]) -> Format {
        Format {
            bits: h[18],
            decimation: u16_at(h, 20),
            shift: h[23],
        }
    }
    pub fn decode(raw: &'a [u8]) -> Result<Self, Error> {
        if Self::size(raw)? != raw.len() {
            return Err(Error::Length);
        }
        let (data, crc) = raw.split_at(raw.len() - 4);
        if crate::stream::crc32(data).to_le_bytes() != crc {
            return Err(Error::Crc);
        }
        let first = u64::from_le_bytes(raw[8..16].try_into().unwrap());
        let count = u16_at(raw, 16);
        first.checked_add(u64::from(count)).ok_or(Error::Overflow)?;
        Ok(Self {
            sequence: u32::from_le_bytes(raw[4..8].try_into().unwrap()),
            first,
            count,
            flags: raw[19],
            gain: raw[22],
            format: Self::format(raw),
            data: &data[HEADER..],
        })
    }
    /// Components as recorded. Widen before conjugating inverted Q.
    pub fn pairs(&self) -> impl ExactSizeIterator<Item = (i16, i16)> + '_ {
        self.data
            .chunks_exact(usize::from(self.format.bits / 4))
            .map(|p| {
                if p.len() == 2 {
                    (i16::from(p[0] as i8), i16::from(p[1] as i8))
                } else {
                    (
                        i16::from_le_bytes([p[0], p[1]]),
                        i16::from_le_bytes([p[2], p[3]]),
                    )
                }
            })
    }
}
