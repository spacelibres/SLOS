//! Same aligned, read-only C6 digital samples on both sides of the comparison.
//! Call only from an owned modem window or a running passive controller.
const INPUTS: [usize; 9] = [
    0x600a981c, 0x600a0414, 0x600a044c, 0x600a0450, 0x600a0468, 0x600a046c, 0x600a08f8, 0x600a7400,
    0x600a7428,
];

pub(super) fn sample() -> [u32; 9] {
    // SAFETY: Only fixed C6 modem clock and digital configuration words.
    let read = |a: usize| unsafe { core::ptr::without_provenance::<u32>(a).read_volatile() };
    let clocks = || read(0x600a9814) & 0x1ffff;
    let start = clocks();
    if start & 0x10600 != 0x10600 {
        return [u32::MAX; 9];
    }
    let row = INPUTS.map(read);
    if clocks() == start {
        row
    } else {
        [u32::MAX; 9]
    }
}
