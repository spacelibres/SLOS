//! Adjacent, read-only PBUS projections. Never issue a command or read a FIFO.
//! Shared by the Rust-only image and the standalone reference.
fn read(offset: usize) -> u32 {
    // SAFETY: fixed aligned offsets only, guarded by the modem clock state.
    unsafe { core::ptr::without_provenance::<u32>(0x600a0000 + offset).read_volatile() }
}
pub(super) fn selectors() -> [u32; 3] {
    let a = read(0x920);
    let b = read(0x914);
    let c = read(0x924);
    let aux = (a & 511) | (((c >> 18) & 511) << 9) | (((c >> 9) & 511) << 18);
    [(a >> 9) & 0x3ffff, b & 0x3ffff, aux]
}
pub(super) fn sample() -> [u32; 12] {
    let start = read(0x9814) & 0x1ffff;
    if start & 0x10600 != 0x10600 {
        return [u32::MAX; 12];
    }
    let mut row = [0; 12];
    row[..3].copy_from_slice(&selectors());
    for (i, word) in row[6..].iter_mut().enumerate() {
        *word = read(0x8e0 + i * 4);
    }
    row[3..6].copy_from_slice(&selectors());
    if read(0x9814) & 0x1ffff == start {
        row
    } else {
        [u32::MAX; 12]
    }
}
