//! Bounded, chip-synchronous long-preamble DSSS (1 Mbit/s, SERVICE=0).
//! Input starts 0..10 chips before SYNC, one complex sample per chip.
//! No resampling, carrier tracking or hardware access. Diagnostics report
//! aggregates only. The link module lends verified data frames to the MAC.
use crate::{
    c6_wifi::{self, Kind},
    wifi::{FCS, HEADER, MAX_RAW},
};
pub mod burst;
pub mod fixture;
pub mod link;
pub type Chip = [i8; 2];
const BARKER: [i32; 11] = [1, -1, 1, 1, -1, 1, 1, 1, -1, -1, -1];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Truncated,
    Sync,
    Delimiter,
    HeaderCrc,
    Unsupported,
    Length,
    Fcs,
    Frame,
    Channel,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    pub offset: usize,
    pub octets: usize,
    pub kind: Kind,
    pub channel: Option<u8>,
}

pub fn header_crc(fields: [u8; 4]) -> u16 {
    let mut crc = u16::MAX;
    for byte in fields {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 != 0 { 0x8408 } else { 0 };
        }
    }
    !crc
}

fn correlate(symbol: &[Chip]) -> [i32; 2] {
    let mut z = [0; 2];
    for (&[i, q], sign) in symbol.iter().zip(BARKER) {
        z[0] += sign * i32::from(i);
        z[1] += sign * i32::from(q);
    }
    z
}
fn dot(a: [i32; 2], b: [i32; 2]) -> i32 {
    a[0] * b[0] + a[1] * b[1]
}

pub fn decode(chips: &[Chip]) -> Result<Report, Error> {
    if chips.len() < 192 * 11 {
        return Err(Error::Truncated);
    }
    let offset = (0..11)
        .max_by_key(|&p| {
            chips[p..]
                .as_chunks::<11>()
                .0
                .iter()
                .take(32)
                .map(|s| {
                    let z = correlate(s);
                    dot(z, z)
                })
                .sum::<i32>()
        })
        .ok_or(Error::Sync)?;
    let mut symbols = chips[offset..].as_chunks::<11>().0.iter();
    demod(offset, || symbols.next().map(|s| correlate(s)))
}

fn demod(offset: usize, symbol: impl FnMut() -> Option<[i32; 2]>) -> Result<Report, Error> {
    demod_checked(offset, symbol, |_| true)
}
fn demod_checked(
    offset: usize,
    symbol: impl FnMut() -> Option<[i32; 2]>,
    fits: impl FnOnce(usize) -> bool,
) -> Result<Report, Error> {
    demod_into(offset, symbol, fits, &mut [0; MAX_RAW + FCS])
}

fn demod_into(
    offset: usize,
    mut symbol: impl FnMut() -> Option<[i32; 2]>,
    fits: impl FnOnce(usize) -> bool,
    buf: &mut [u8; MAX_RAW + FCS],
) -> Result<Report, Error> {
    let mut prev = symbol().ok_or(Error::Truncated)?;
    let mut history = 0u8;
    let mut bit = || {
        let z = symbol().ok_or(Error::Truncated)?;
        let d = dot(prev, z);
        if d == 0 {
            return Err(Error::Sync);
        }
        prev = z;
        let raw = u8::from(d < 0);
        let decoded = (raw ^ (history >> 3) ^ (history >> 6)) & 1;
        history = (history << 1) | raw;
        Ok(decoded)
    };
    // First symbol supplies the phase reference. Seven more fill the descrambler.
    for i in 1..128 {
        if bit()? != 1 && i >= 8 {
            return Err(Error::Sync);
        }
    }
    let mut byte = || {
        let mut x = 0u8;
        for i in 0..8 {
            x |= bit()? << i;
        }
        Ok(x)
    };
    if [byte()?, byte()?] != [0xa0, 0xf3] {
        return Err(Error::Delimiter);
    }
    let hdr = [byte()?, byte()?, byte()?, byte()?];
    if header_crc(hdr).to_le_bytes() != [byte()?, byte()?] {
        return Err(Error::HeaderCrc);
    }
    if hdr[..2] != [10, 0] {
        return Err(Error::Unsupported);
    }
    let duration = usize::from(u16::from_le_bytes([hdr[2], hdr[3]]));
    let octets = duration / 8;
    if duration % 8 != 0 || !(HEADER + FCS..=MAX_RAW + FCS).contains(&octets) {
        return Err(Error::Length);
    }
    if !fits(octets) {
        return Err(Error::Truncated);
    }
    for dst in &mut buf[..octets] {
        *dst = byte()?;
    }
    let body = c6_wifi::checked_mpdu(&buf[..octets]).ok_or(Error::Fcs)?;
    let kind = c6_wifi::classify_body(body).ok_or(Error::Frame)?;
    let channel = if kind == Kind::Beacon {
        Some(c6_wifi::body_channel(body).ok_or(Error::Channel)?)
    } else {
        None
    };
    Ok(Report {
        offset,
        octets,
        kind,
        channel,
    })
}
