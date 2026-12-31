//! Independent AP-side fixture over USB. No actual radio or network traffic.
use super::{Read, Result, Write};

fn fcs(bytes: &[u8]) -> [u8; 4] {
    // Nibble lookup, independent of the device's bitwise implementation.
    const LUT: [u32; 16] = [
        0, 0x1db71064, 0x3b6e20c8, 0x26d930ac, 0x76dc4190, 0x6b6b51f4, 0x4db26158, 0x5005713c,
        0xedb88320, 0xf00f9344, 0xd6d6a3e8, 0xcb61b38c, 0x9b64c2b0, 0x86d3d2d4, 0xa00ae278,
        0xbdbdf21c,
    ];
    let mut crc = !0u32;
    for &v in bytes {
        crc ^= u32::from(v);
        for _ in 0..2 {
            crc = (crc >> 4) ^ LUT[(crc & 15) as usize];
        }
    }
    (!crc).to_le_bytes()
}
fn data(seq: u16, len: usize) -> Vec<u8> {
    let mut frame = vec![
        8, 2, 0, 0, 2, 0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 3,
    ];
    frame.extend_from_slice(&(seq << 4).to_le_bytes());
    frame.extend((0..len - 24).map(|i| (i * 29 + usize::from(seq)) as u8));
    if len >= 32 {
        frame[24..32].copy_from_slice(&[0xaa, 0xaa, 3, 0, 0, 0, 0x88, 0xb5]);
    }
    frame
}
fn exchange(p: &mut (impl Read + Write), raw: &[u8], corrupt: bool, reason: u8) -> Result<Vec<u8>> {
    let mut req = b"SLOSM".to_vec();
    req.extend_from_slice(&((raw.len() + 4) as u16).to_le_bytes());
    req.extend_from_slice(raw);
    let mut crc = fcs(raw);
    if corrupt {
        crc[0] ^= 1;
    }
    req.extend_from_slice(&crc);
    p.write_all(&req)?;
    let mut head = [0; 2];
    p.read_exact(&mut head)?;
    let n = usize::from(u16::from_le_bytes(head));
    if n == 0 {
        let mut code = [0];
        p.read_exact(&mut code)?;
        if reason != 0 && code[0] == reason {
            return Ok(vec![]);
        }
        return Err(format!("unexpected MAC refusal {}", code[0]).into());
    }
    if reason != 0 || n != raw.len() + 4 {
        return Err("MAC response length or missing refusal".into());
    }
    let mut out = vec![0; n];
    p.read_exact(&mut out)?;
    Ok(out)
}
pub(super) fn run(p: &mut (impl Read + Write)) -> Result<()> {
    // Truncated body followed by two out-of-range lengths. No partial echo.
    for (req, expected) in [
        (b"SLOSM\x1c\0\x08".as_slice(), 0),
        (b"SLOSM\x1b\0", 1),
        (b"SLOSM\xe1\x05", 1),
    ] {
        p.write_all(req)?;
        let mut ack = [0; 3];
        p.read_exact(&mut ack)?;
        if ack != [0, 0, expected] {
            return Err("bad framing recovery".into());
        }
    }
    let mut total = 0;
    for seq in 0..64u16 {
        let len = [24, 32, 59, 60, 61, 124, 512, 1500][seq as usize % 8];
        let raw = data(seq, len);
        let out = exchange(p, &raw, false, 0)?;
        let mut expected = vec![
            8, 1, 0, 0, 2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 3,
        ];
        expected.extend_from_slice(&(((4094 + seq) & 4095) << 4).to_le_bytes());
        expected.extend_from_slice(&raw[24..]);
        expected.extend_from_slice(&fcs(&expected));
        if out != expected {
            return Err(format!("MAC header, body or FCS mismatch {seq}").into());
        }
        total += len;
        if seq == 1 {
            exchange(p, &raw, true, 2)?;
            for (offset, mask, reason) in [
                (1, 8, 6),
                (1, 3, 3),
                (1, 64, 3),
                (0, 128, 3),
                (9, 8, 4),
                (15, 8, 4),
                (22, 1, 5),
                (1, 4, 5),
            ] {
                let mut bad = raw.clone();
                bad[offset] ^= mask;
                exchange(p, &bad, false, reason)?;
            }
        }
    }
    println!(
        "MAC link=usb rx=64 tx=64 raw_bytes_each={total} min=24 max=1500 refused=11 expired=1 wrap=1 rf=0"
    );
    Ok(())
}
#[test]
fn known_crc() {
    assert_eq!(fcs(b"123456789"), 0xcbf43926u32.to_le_bytes());
}
