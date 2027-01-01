//! Paired modem projections. No analog bus transaction, event clear,
//! calibration command, or DMA access. Only call with modem clocks owned.
fn read(addr: usize) -> u32 {
    // SAFETY: only the fixed aligned C6 control/status words below.
    unsafe { core::ptr::without_provenance::<u32>(addr).read_volatile() }
}

pub(super) fn sample() -> [u32; 8] {
    let clk = read(0x600a9814) & 0x1ffff;
    if clk & 0x10600 != 0x10600 {
        return [u32::MAX; 8];
    }
    let mut result = [0; 8];
    for half in result.chunks_exact_mut(4) {
        // Frequency sequencer configuration and wait predicate. The
        // latter is not a measured LO frequency or a PLL lock indication.
        half[0] = (read(0x600a00c0) >> 16) | ((read(0x600a00cc) >> 8 & 1) << 16);
        half[1] = (read(0x600b0154) >> 28)
            | ((read(0x600a0910) >> 8 & 255) << 4)
            | ((read(0x600a046c) >> 29 & 1) << 12)
            | ((read(0x600a981c) >> 1 & 1) << 13);
        half[2] = read(0x600a0914) & 0x3ffff;
        half[3] = (read(0x600a701c) & 255)
            | ((read(0x600a0958) >> 12 & 255) << 8)
            | ((read(0x600a702c) >> 24) << 16);
    }
    if read(0x600a9814) & 0x1ffff != clk {
        return [u32::MAX; 8];
    }
    result
}
