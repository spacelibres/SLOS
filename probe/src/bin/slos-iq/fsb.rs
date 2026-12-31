//! FSB1 host adapter for a narrowly specified external receiver. No ADC fallback.
//! SpaceXway file records use 160 MHz ticks. S3 wire records use 240 MHz.
use super::Result;

pub const COUNT: usize = 16380;
pub const MAX_RECORD: usize = 13 + 56 + 2 * COUNT;
#[cfg(test)]
pub const WIRE: usize = 52 + COUNT + 4;
#[cfg(test)]
pub const RECORD: usize = 13 + WIRE;
pub const LIMIT: usize = 128;
const TICKS: u64 = COUNT as u64 * 10;

pub(super) fn crc(data: &[u8]) -> u32 {
    let mut value = !0u32;
    for &byte in data {
        value ^= byte as u32;
        for _ in 0..8 {
            value = (value >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(value & 1))
        }
    }
    !value
}
fn read32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}
fn read64(data: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(data[at..at + 8].try_into().unwrap())
}
fn check(data: &[u8]) -> Result<()> {
    let bytes = match data.get(37) {
        Some(4) => COUNT,
        Some(8) => COUNT * 2,
        _ => return Err("expected IQ4 or IQ8".into()),
    };
    if data.len() != 56 + bytes
        || &data[..4] != b"FSB1"
        || read32(data, 48) != bytes as u32
        || data[32..34] != (COUNT as u16).to_le_bytes()
        || data[36] != 6
        || (data[37] == 8 && data[38] != 2)
        || data[38] > 6
        || read32(data, 44) > 2 * COUNT as u32
    {
        return Err("unsupported snapshot dimensions, rate or IQ encoding".into());
    }
    if crc(&data[..data.len() - 4]) != read32(data, data.len() - 4) {
        return Err("wire CRC mismatch".into());
    }
    Ok(())
}
pub fn wrap(raw: &mut [u8], utc: f64, output: &mut Vec<u8>) -> Result<()> {
    check(raw)?;
    let tick = ((2 * read64(raw, 8) as u128 + 1) / 3) as u64;
    let duration = (2 * read32(raw, 24) as u64 / 3) as u32;
    raw[8..16].copy_from_slice(&tick.to_le_bytes());
    raw[24..28].copy_from_slice(&duration.to_le_bytes());
    let size = raw.len();
    let hash = crc(&raw[..size - 4]);
    raw[size - 4..].copy_from_slice(&hash.to_le_bytes());
    output.push(b'F');
    output.extend_from_slice(&((size + 8) as u32).to_le_bytes());
    output.extend_from_slice(&utc.to_le_bytes());
    output.extend_from_slice(raw);
    Ok(())
}

// Wire format is signed I and inverted Q. Widen before negating -8.
fn pair(x: u8) -> (i32, i32) {
    (i32::from((x << 4) as i8 >> 4), -i32::from(x as i8 >> 4))
}
pub(super) fn unpack(word: &[u8]) -> (i32, i32) {
    match word {
        [x] => pair(*x),
        [i, q] => (i32::from(*i as i8), -i32::from(*q as i8)),
        _ => unreachable!("validated sample width"),
    }
}
#[derive(Debug)]
pub struct Report {
    pub mhz: u16,
    pub bits: u8,
    pub snapshots: usize,
    pub clipped: u64,
    pub edge_components: u64,
    pub dead_ticks: u64,
    pub i_rms: f64,
    pub q_rms: f64,
    pub gain: (u8, u8),
    pub shifts: (u8, u8),
}
pub fn inspect(file: &[u8]) -> Result<Report> {
    let bits = *file.get(50).ok_or("truncated file")?;
    let width = match bits {
        4 => 1,
        8 => 2,
        _ => return Err("unexpected format".into()),
    };
    let stride = 13 + 56 + COUNT * width;
    let records = file.chunks_exact(stride);
    if !records.remainder().is_empty() || !(1..=LIMIT).contains(&records.len()) {
        return Err("invalid recording size".into());
    }
    let mut last: Option<(u64, u64)> = None;
    let mut dead_ticks = 0u64;
    let mut clipped = 0u64;
    let mut edge_components = 0;
    let mut energy = [0f64; 2];
    let mut gain = (u8::MAX, 0u8);
    let mut shifts = gain;
    let mhz = u16::from_le_bytes(file[47..49].try_into()?);
    if mhz == 0 {
        return Err("zero center frequency".into());
    }
    for (index, record) in records.clone().enumerate() {
        let utc = f64::from_le_bytes(record[5..13].try_into()?);
        if record[0] != b'F'
            || read32(record, 1) as usize != stride - 5
            || !utc.is_finite()
            || utc <= 0.0
        {
            return Err("invalid envelope".into());
        }
        let raw = &record[13..];
        check(raw)?;
        if read32(raw, 4) != index as u32 || raw[34..36] != mhz.to_le_bytes() {
            return Err("missing, reordered or retuned snapshot".into());
        }
        let t = read64(raw, 8);
        let us = read64(raw, 16);
        let duration = read32(raw, 24) as u64;
        if !(TICKS - 64..=480000).contains(&duration) {
            return Err("invalid burst duration".into());
        }
        if let Some((prev, previous_us)) = last {
            let delta = t.checked_sub(prev).ok_or("cycle regression")?;
            if us <= previous_us || delta < TICKS {
                return Err("overlapping or stale snapshots".into());
            }
            dead_ticks += delta - TICKS;
        }
        last = Some((t, us));
        gain = (gain.0.min(raw[39]), gain.1.max(raw[39]));
        shifts = (shifts.0.min(raw[38]), shifts.1.max(raw[38]));
        clipped += u64::from(read32(raw, 44));
        let mut moments = [(0i64, 0i64); 2];
        for word in raw[52..raw.len() - 4].chunks_exact(width) {
            let (i, q) = unpack(word);
            let half = 1i32 << (bits - 1);
            edge_components +=
                u64::from(i == -half || i == half - 1) + u64::from(q == half || q == 1 - half);
            for ((sum, squares), v) in moments.iter_mut().zip([i, q]) {
                *sum += i64::from(v);
                *squares += i64::from(v * v);
            }
        }
        for (e, (sum, squares)) in energy.iter_mut().zip(moments) {
            let variance = COUNT as i64 * squares - sum * sum;
            if variance == 0 {
                return Err("constant I or Q channel".into());
            }
            *e += variance as f64 / (COUNT * COUNT) as f64;
        }
    }
    let [i_rms, q_rms] = energy.map(|v| (v / records.len() as f64).sqrt());
    Ok(Report {
        bits,
        mhz,
        snapshots: records.len(),
        clipped,
        edge_components,
        dead_ticks,
        i_rms,
        q_rms,
        gain,
        shifts,
    })
}

#[cfg(test)]
pub fn fixture(seq: u32) -> Vec<u8> {
    let mut b = vec![0u8; WIRE];
    b[..4].copy_from_slice(b"FSB1");
    b[4..8].copy_from_slice(&seq.to_le_bytes());
    b[8..16].copy_from_slice(&(u64::from(seq) * 1_200_000 + 240).to_le_bytes());
    b[16..24].copy_from_slice(&(u64::from(seq) * 5000 + 1).to_le_bytes());
    b[24..28].copy_from_slice(&245_700u32.to_le_bytes());
    b[32..34].copy_from_slice(&(COUNT as u16).to_le_bytes());
    b[34..36].copy_from_slice(&2437u16.to_le_bytes());
    b[36..40].copy_from_slice(&[6, 4, 0, 75]);
    b[48..52].copy_from_slice(&(COUNT as u32).to_le_bytes());
    for (i, w) in b[52..WIRE - 4].iter_mut().enumerate() {
        *w = i as u8
    }
    seal(&mut b);
    b
}
#[cfg(test)]
fn seal(b: &mut [u8]) {
    let c = crc(&b[..WIRE - 4]);
    b[WIRE - 4..].copy_from_slice(&c.to_le_bytes())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_quadrants() {
        for b in 0..=255u8 {
            let (i, q) = pair(b);
            assert!((-8..8).contains(&i) && (-7..=8).contains(&q));
            assert_eq!((i & 15) | ((-q & 15) << 4), b as i32)
        }
        assert_eq!(pair(0x87), (7, 8));
    }
    #[test]
    fn iq8_signed_edges_and_exact_length() {
        let mut raw = fixture(0);
        raw.resize(56 + COUNT * 2, 0);
        raw[37] = 8;
        raw[38] = 2;
        raw[48..52].copy_from_slice(&(2 * COUNT as u32).to_le_bytes());
        raw[52..].fill(0);
        raw[52..56].copy_from_slice(&[128, 127, 127, 128]);
        assert_eq!(unpack(&raw[52..54]), (-128, -127));
        assert_eq!(unpack(&raw[54..56]), (127, 128));
        let end = raw.len() - 4;
        let c = crc(&raw[..end]);
        raw[end..].copy_from_slice(&c.to_le_bytes());
        let mut data = vec![];
        wrap(&mut raw, 1., &mut data).unwrap();
        let r = inspect(&data).unwrap();
        assert_eq!((r.bits, r.edge_components, r.clipped), (8, 4, 0));
        assert!(inspect(&data[..RECORD]).is_err());
    }
    #[test]
    fn format_and_time() {
        assert_eq!(crc(b"123456789"), 0xcbf43926);
        let mut data = vec![];
        for n in 0..2 {
            wrap(&mut fixture(n), 1., &mut data).unwrap()
        }
        assert_eq!(inspect(&data).unwrap().dead_ticks, 800_000 - TICKS);
        assert_eq!(read64(&data, 13 + 8), 160);
        assert!(inspect(&data[..data.len() - 1]).is_err());
        data[105] ^= 1;
        assert!(inspect(&data).is_err());
    }
    #[test]
    fn valid_crc_does_not_hide_invalid_metadata_or_constant_iq() {
        for (offset, value) in [
            (4, 5),
            (8, 0),
            (16, 0),
            (34, 1),
            (36, 1),
            (37, 8),
            (38, 9),
            (47, 1),
        ] {
            let mut file = vec![];
            wrap(&mut fixture(0), 1., &mut file).unwrap();
            let mut next = fixture(1);
            if offset == 8 || offset == 16 {
                next[offset..offset + 8].fill(0)
            } else {
                next[offset] = value
            }
            seal(&mut next);
            assert!(wrap(&mut next, 1., &mut file).is_err() || inspect(&file).is_err());
        }
        let mut constant = fixture(0);
        for x in &mut constant[52..WIRE - 4] {
            *x &= 15
        }
        seal(&mut constant);
        let mut file = vec![];
        wrap(&mut constant, 1., &mut file).unwrap();
        assert!(inspect(&file).is_err());
    }
}
