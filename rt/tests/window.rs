use slos_rt::window::{Window, signed10};

#[test]
fn all_ten_bit_pairs_survive_sign_extension_and_upper_metadata() {
    for i in -512i16..=511 {
        for q in -512i16..=511 {
            let word = 0xabc0_0000 | ((q as u32 & 1023) << 10) | (i as u32 & 1023);
            assert_eq!((signed10(word), signed10(word >> 10)), (i, q));
        }
    }
}

#[test]
fn complete_transfer_can_be_silent() {
    let mut w = Window::default();
    for _ in 0..1024 {
        w.push(Some((0, 0)), -512, 511)
    }
    assert_eq!(
        (w.written, w.changes, w.nonzero, w.rails),
        (1024, [0, 0], 0, 0)
    );
}

#[test]
fn nonzero_constant_is_distinct_from_activity() {
    let mut w = Window::default();
    for _ in 0..1024 {
        w.push(Some((0, -1)), -512, 511)
    }
    assert_eq!(
        (w.written, w.changes, w.nonzero, w.rails),
        (1024, [0, 0], 1024, 0)
    );
}

#[test]
fn holes_break_adjacency_and_rails_count_components() {
    let mut w = Window::default();
    for pair in [
        Some((-512, 511)),
        None,
        Some((0, 0)),
        Some((0, 1)),
        Some((511, -512)),
    ] {
        w.push(pair, -512, 511);
    }
    assert_eq!(
        (w.written, w.changes, w.nonzero, w.rails),
        (4, [1, 2], 3, 4)
    );
}

#[test]
fn offset_moments_cover_all_ten_bit_codes_and_ignore_metadata() {
    let mut m = slos_rt::window::Moments::default();
    for n in 0..4096 {
        let x = n % 1024;
        m.push(0xfff0_0000 | x | ((1023 - x) << 10));
    }
    let sum = (0..1024).sum::<u32>() * 4;
    let sq = (0..1024).map(|x| x * x).sum::<u32>() * 4;
    assert_eq!(m.finish(), Some([[0, 1023, sum, sq]; 2]));
}

#[test]
fn moment_limit_handles_both_rails_and_rejects_wrong_counts() {
    for n in [0, 4095, 4096, 4097] {
        let mut m = slos_rt::window::Moments::default();
        for _ in 0..n {
            m.push(511 | (512 << 10))
        }
        assert_eq!(
            m.finish(),
            (n == 4096).then_some([[1023, 1023, 4096 * 1023, 4096 * 1023 * 1023], [0; 4]])
        );
    }
}
