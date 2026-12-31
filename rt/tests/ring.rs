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

const MARK: u32 = 0xd96a99c3;

#[test]
fn consume_every_start_and_tail_and_restore() {
    let mut bank = vec![MARK; WORDS as usize];
    // Vary the tail independently of wrap and cover every physical start.
    for start in 0..WORDS {
        let count = 10240 + (start / 4) % 4;
        for k in 0..count {
            bank[((start + k) % WORDS) as usize] = k;
        }
        assert_eq!(
            slos_rt::ring::consume_arc(&mut bank, start, (start + count) % WORDS, MARK),
            Some(3)
        );
        assert!(bank.iter().all(|&w| w == MARK));
    }
}

#[test]
fn compare_components_across_zero_and_ignore_upper_bits() {
    for (delta, bits) in [(0, 0), (1, 1), (1024, 2), (1025, 3), (1 << 20, 0)] {
        let mut bank = vec![MARK; WORDS as usize];
        bank[10000..].fill(1);
        bank[..4000].fill(1 ^ delta);
        assert_eq!(
            slos_rt::ring::consume_arc(&mut bank, 10000, 4000, MARK),
            Some(bits)
        );
        assert!(bank.iter().all(|&w| w == MARK));
    }
}

#[test]
fn quarantine_holes_stale_writes_and_bad_lengths() {
    use slos_rt::ring::consume_arc;
    let mut bank = vec![MARK; WORDS as usize];
    for (start, end) in [
        (0, 0),
        (0, 9599),
        (0, 11001),
        (WORDS, 0),
        (u32::MAX, 10240),
        (0, u32::MAX),
    ] {
        assert_eq!(consume_arc(&mut bank, start, end, MARK), None);
    }
    assert_eq!(consume_arc(&mut bank[..128], 0, 10240, MARK), None);
    for first in [0, 1, 6144, 10240, 16383] {
        let mut clean = vec![MARK; WORDS as usize];
        for k in 0..10240 {
            clean[((first + k) % WORDS) as usize] = k;
        }
        for bad in [
            0, 1, 2, 3, 4, 99, 10236, 10237, 10238, 10239, 10240, 10241, 13000, 16383,
        ] {
            bank.copy_from_slice(&clean);
            let pos = ((first + bad) % WORDS) as usize;
            bank[pos] = if bad < 10240 { MARK } else { 7 };
            assert_eq!(
                consume_arc(&mut bank, first, (first + 10240) % WORDS, MARK),
                None
            );
        }
    }
}
