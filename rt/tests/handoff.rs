use slos_rt::handoff::{Filter, MARK, TARGET, retire};

#[test]
fn scalar_reference_across_seams() {
    let mut filter = Filter::default();
    let mut bank = [MARK; 16384];
    let mut first = 0u32;
    let mut reference = Vec::new();
    let mut seen = Vec::new();
    let mut n = 0;
    let mut sum = [0i32; 2];
    let mut parts = Vec::new();
    for visit in 0..129 {
        let count = TARGET + 128 - visit;
        for j in 0..count {
            let pair = match visit {
                0 => [-512, 511],
                1 => [511, -512],
                2 => [0, 0],
                _ => [
                    (j * 119 % 1024) as i32 - 512,
                    ((visit + j * 307) % 1024) as i32 - 512,
                ],
            };
            bank[((first + j) & 16383) as usize] =
                (pair[0] as u32 & 1023) | ((pair[1] as u32 & 1023) << 10);
            sum[0] += pair[0];
            sum[1] += pair[1];
            n += 1;
            if n % 128 == 0 {
                parts.push(sum);
                sum = [0, 0];
            }
            if n % 1024 == 0 {
                let mut acc = [0i64; 2];
                for lag in 0..49usize {
                    let tap = i64::from(slos_rt::prefilter::TAPS[lag.abs_diff(24)]);
                    let pair = parts[(parts.len() - 1).saturating_sub(lag)];
                    for j in 0..2 {
                        acc[j] += tap * i64::from(pair[j]);
                    }
                }
                reference.push(acc.map(|x| ((x + x.signum() * 1024) / 2048) as i32));
            }
        }
        let end = (first + count) & 16383;
        let sampled = (end + 16384 + 16 - visit % 96) & 16383;
        let [length, edge, _, changes] = retire(
            &mut filter,
            &mut |v| seen.push(v),
            &mut bank,
            first,
            sampled,
        )
        .unwrap();
        assert_eq!((length, edge), (count, end));
        assert_eq!(changes != 0, visit >= 3);
        assert_eq!(seen, reference);
        assert_eq!(filter.pending(), n % 1024);
        assert!(bank.iter().all(|&v| v == MARK));
        first = end;
    }
}
#[test]
fn damaged_banks_never_emit() {
    let mut filter = Filter::default();
    let mut valid = [MARK; 16384];
    valid[..13330].fill(42);
    let mut init = valid;
    retire(&mut filter, &mut |_| {}, &mut init, 0, 13324).unwrap();
    for (index, bad) in [
        (0, MARK),
        (4096, MARK),
        (13300, MARK),
        (13329, 1 << 20),
        (13331, 0),
        (16383, 0),
    ] {
        let mut bank = valid;
        bank[index] = bad;
        assert!(retire(&mut filter, &mut |_| panic!(), &mut bank, 0, 13324).is_none());
        assert_eq!(filter.pending(), 18);
    }
    for (start, cursor) in [
        (1, 13324),
        (16383, 13324),
        (0, 13400),
        (0, 13200),
        (16384, 0),
        (0, u32::MAX),
    ] {
        let mut bank = valid;
        assert!(retire(&mut filter, &mut |_| panic!(), &mut bank, start, cursor).is_none());
    }
}
