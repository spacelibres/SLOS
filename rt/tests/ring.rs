use slos_rt::ring::{Extent, WORDS, join};

fn scan(len: u32, occupied: impl Fn(u32) -> bool) -> Option<[u32; 3]> {
    let mut bank = Extent::default();
    for i in 0..len {
        bank.push(occupied(i));
    }
    bank.finish()
}

fn span(start: u32, n: u32) -> [u32; 3] {
    [start, (start + n) % WORDS, n]
}

#[test]
fn single_arc_in_physical_order() {
    for first in [0, 1, 8192, 10240, WORDS - 1] {
        for n in [1, 2, 9600, 10240, 11000, WORDS - 1] {
            assert_eq!(
                scan(WORDS, |i| (i + WORDS - first) % WORDS < n),
                Some(span(first, n))
            );
        }
    }
}

#[test]
fn reject_ambiguous_or_incomplete() {
    for n in [0, 1, WORDS - 1, WORDS + 1] {
        assert_eq!(scan(n, |i| i < 42), None);
    }
    for present in [false, true] {
        assert_eq!(scan(WORDS, |_| present), None);
    }
    assert_eq!(scan(WORDS, |i| i == 1 || i == 3), None);
    assert_eq!(scan(WORDS, |i| i != 1 && i != 3), None);
}

#[test]
fn join_every_rotation_including_zero_cut() {
    for start in 0..WORDS {
        for n in [9600, 10240, 11000] {
            let a = span(start, n);
            assert_eq!(join(a, span(a[1], n)), Some(2 * n));
            for offset in [1, WORDS - 1] {
                assert_eq!(join(a, span((a[1] + offset) % WORDS, n)), None);
            }
        }
    }
}

#[test]
fn reject_invalid_extents_before_arithmetic() {
    let a = span(0, 10240);
    for bad in [
        span(a[1], 9599),
        span(a[1], 11001),
        [10240, 4097, 10240],
        [u32::MAX, 0, 10240],
        [10240, u32::MAX, 10240],
        [10240, 0, u32::MAX],
    ] {
        assert_eq!(join(a, bad), None);
    }
}
