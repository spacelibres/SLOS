//! Independent shift register and MSB-first CRC implementation for the fixed samples.
use slos_rt::dsss::fixture::{SIZE, sample};
#[test]
fn reference_phases() {
    for kind in 0..10 {
        let mut packet = vec![0u8; 44];
        packet[0] = if kind == 1 { 8 } else { 128 };
        packet[4..10].fill(255);
        packet[10] = 2;
        packet[16] = 2;
        packet[32] = 100;
        packet[34] = 1;
        packet[36..].copy_from_slice(&[0, 0, 1, 1, 130, 3, 1, if kind == 7 { 11 } else { 6 }]);
        if kind == 8 {
            packet[43] = 0;
            packet[42] = 2;
        }
        let mut fcs = u32::MAX;
        for b in &packet {
            for i in 0..8 {
                let fb = (fcs >> 31) ^ ((b >> i) as u32 & 1);
                fcs = (fcs << 1) ^ (0x04c11db7 * fb);
            }
        }
        packet.extend((!fcs).reverse_bits().to_le_bytes());
        if kind == 5 {
            packet[39] ^= 1;
        }
        let mut hdr = vec![
            if kind == 6 { 20u8 } else { 10 },
            0,
            if kind == 4 { 129 } else { 128 },
            1,
        ];
        let mut crc = u16::MAX;
        for b in &hdr {
            for i in 0..8 {
                let fb = (crc >> 15) ^ ((b >> i) as u16 & 1);
                crc = (crc << 1) ^ (0x1021 * fb);
            }
        }
        hdr.extend((!crc).reverse_bits().to_le_bytes());
        if kind == 3 {
            hdr[4] ^= 1;
        }
        let mut v = vec![255u8; 16];
        v.extend([if kind == 2 { 161 } else { 160 }, 243]);
        v.extend(hdr);
        v.extend(packet);
        if kind == 9 {
            v[8] ^= 1
        }
        let mut reg = [1u8, 1, 0, 1, 1, 0, 0];
        let mut phase = 0;
        for b in &mut v {
            let mut out = 0;
            for i in 0..8 {
                let raw = ((*b >> i) & 1) ^ reg[3] ^ reg[6];
                reg.rotate_right(1);
                reg[0] = raw;
                phase ^= raw;
                out |= phase << i;
            }
            *b = out;
        }
        let mut buf = [[0; 2]; SIZE];
        let chips = sample(&mut buf, kind, 0).unwrap();
        for (n, &[i, q]) in chips.iter().enumerate() {
            let reversed = v[n / 88] >> ((n / 11) % 8) & 1 != 0;
            let positive = [
                true, false, true, true, false, true, true, true, false, false, false,
            ][n % 11]
                ^ reversed;
            assert_eq!((i > 0, q > 0), (positive, positive));
        }
    }
}
