use slos_rt::{
    handoff::{Filter, MARK, retire},
    prefilter::reference,
    relay::{LENGTH, SEED, TONES, VISITS, step, tone},
};
#[test]
fn replay_stepped_tones() {
    let mut bank = [MARK; 16384];
    let mut state = SEED;
    for bin in TONES {
        let mut filter = Filter::default();
        let mut index = 0u32;
        let mut pos = 16381;
        for visit in 0..VISITS {
            for n in 0..LENGTH {
                let [x, y] = tone(bin, visit * LENGTH + n);
                bank[((pos + n) & 16383) as usize] = (x as u32 & 1023) | ((y as u32 & 1023) << 10);
            }
            let end = (pos + LENGTH) & 16383;
            let r = retire(
                &mut filter,
                &mut |v| {
                    assert_eq!(v, reference(bin, index));
                    index += 1;
                    state = step(state, index, v);
                },
                &mut bank,
                pos,
                end,
            )
            .unwrap();
            assert_eq!(r[..2], [LENGTH, end]);
            pos = end;
        }
        assert_eq!((index, filter.pending()), (104, 136));
        let [x, y] = reference(bin, 96);
        // Exact per-bin reference checks are independent of board timing.
        let norm = i64::from(x) * i64::from(x) + i64::from(y) * i64::from(y);
        let ppm = norm * 1_000_000 / (409600i64 * 409600);
        println!("bin={bin} i={x} q={y} power_ppm={ppm}");
        match bin {
            0 => assert_eq!(ppm, 1_000_000),
            1 => assert!((900000..1100000).contains(&ppm)),
            2 => assert!((100000..400000).contains(&ppm)),
            4 => assert_eq!(ppm, 0),
            6 | 9 => assert!(ppm < 4),
            _ => unreachable!(),
        }
    }
    assert_ne!(state, SEED);
}
#[test]
fn replay_blank_and_sequence_error() {
    let run = |flip| {
        (1..=832).fold(SEED, |state, n| {
            step(state, n + u32::from(n == flip), [0, 0])
        })
    };
    assert_eq!(run(0), 1779171239);
    assert_ne!(run(461), run(0));
}
