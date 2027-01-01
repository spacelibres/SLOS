//! Independent shift register and MSB-first CRC implementation for the fixed samples.
use slos_rt::dsss::fixture::{SIZE, sample};
#[test]
fn reference_phases() {
    for kind in 0..11 {
        let mut packet = vec![0u8; 44];
        packet[0] = if kind == 1 { 8 } else { 128 };
        packet[4..10].fill(255);
        packet[10] = 2;
        packet[16] = 2;
        packet[32] = 100;
        if kind == 10 {
            packet[32] = 77;
            packet[24] = 53;
            packet[22] = 32;
        }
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
        if kind == 10 {
            assert_eq!(v, slos_rt::dsss::burst::lab::PHASE);
            continue;
        }
        if kind == 7 {
            independent_samples(&v);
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

/// Host-only, continuous phase and time. A different beacon from the board
/// fixture, a floating point oscillator, fractional onset and independent noise.
fn independent_samples(v: &[u8]) {
    use slos_rt::dsss::burst::{Clock, acquire};
    use slos_rt::dsss::burst::{acquire_compact, acquire_fast};
    let mut counts = [[0usize; 3]; 6];
    let mut worst = [[0u128; 3]; 6];
    let mut total = 0;
    for clock in [Clock::M16, Clock::M22, Clock::M40, Clock::M80] {
        for ppm in [-175, -88, 0, 72, 185] {
            for hz in [-87000, 0, 93500] {
                for (start, frac) in [(0, 0.02), (237, 0.45), (512, 0.98)] {
                    let fs = f64::from(clock.mhz()) * (1_000_000.0 + f64::from(ppm));
                    let mut record = vec![[0i8; 2]; start + (fs * 0.000576).ceil() as usize + 3];
                    let mut state = 0x57acfe9bu32;
                    let mut noise = || {
                        state ^= state << 13;
                        state ^= state >> 17;
                        state ^= state << 5;
                        (state % 19) as i8 - 9
                    };
                    for (n, xy) in record.iter_mut().enumerate() {
                        *xy = [noise(), noise()];
                        if n < start {
                            continue;
                        }
                        let t = ((n - start) as f64 + frac) / fs;
                        let k = (t * 11e6) as usize;
                        if k >= 6336 {
                            continue;
                        }
                        let sign = [1, -1, 1, 1, -1, 1, 1, 1, -1, -1, -1][k % 11];
                        let amp = f64::from(sign)
                            * if (v[k / 88] >> ((k / 11) % 8)) & 1 == 0 {
                                54.0
                            } else {
                                -54.0
                            };
                        let (q, i) = (std::f64::consts::TAU * f64::from(hz) * t + 1.03).sin_cos();
                        xy[0] += (i * amp).round() as i8;
                        xy[1] += (q * amp).round() as i8;
                    }
                    let mut damaged = record.clone();
                    for (n, xy) in damaged[start..].iter_mut().enumerate() {
                        if (((n as f64 + frac) / fs) * 1e6) as usize == 400 {
                            *xy = xy.map(|v| -v);
                        }
                    }
                    for (case, input) in [&record[..], &damaged[..], &record[..record.len() - 400]]
                        .into_iter()
                        .enumerate()
                    {
                        let mut results = [None; 6];
                        for offset in 0..6 {
                            let j = (total + offset) % 6;
                            let start_time = std::time::Instant::now();
                            let result = if j == 5 {
                                slos_rt::dsss::burst::acquire_shared(input, clock)
                            } else if j == 4 {
                                slos_rt::dsss::burst::acquire_fixed(input, clock)
                            } else if j == 3 {
                                slos_rt::dsss::burst::acquire_cached(input, clock, &mut [0; 5])
                            } else {
                                [acquire, acquire_fast, acquire_compact][j](input, clock)
                            };
                            let ns = start_time.elapsed().as_nanos();
                            worst[j][case] = worst[j][case].max(ns);
                            if let Ok(ref hit) = result {
                                counts[j][case] += 1;
                                assert_eq!(
                                    (hit.frame.channel, hit.start_sample, hit.frame.octets),
                                    (Some(11), start, 48)
                                );
                            }
                            results[j] = Some(result);
                        }
                        assert_eq!(
                            results[4], results[5],
                            "{clock:?} {ppm} {hz} {frac} case={case}"
                        );
                        assert_eq!(
                            results[3], results[4],
                            "{clock:?} {ppm} {hz} {frac} case={case}"
                        );
                        assert_eq!(
                            results[2], results[3],
                            "{clock:?} {ppm} {hz} {frac} case={case}"
                        );
                        assert_eq!(
                            results[1], results[2],
                            "{clock:?} {ppm} {hz} {frac} case={case}"
                        );
                        assert_eq!(
                            results[0].unwrap().ok().map(|a| a.frame),
                            results[1].unwrap().ok().map(|a| a.frame)
                        );
                    }
                    total += 1;
                }
            }
        }
    }
    println!("independent cases={total} accepted={counts:?} peak_ns={worst:?}");
    assert_eq!(total, 180);
    assert_eq!(counts, [[180, 0, 0]; 6]);
}
