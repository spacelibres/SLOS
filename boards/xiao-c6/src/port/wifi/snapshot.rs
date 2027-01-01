//! Shared passive diagnostics, not a radio driver. XIAO C6 only.
//! No writes, no FIFO or event acknowledgments, no pointer or packet export.
fn read(addr: usize) -> u32 {
    // SAFETY: fixed aligned read-only accesses. Called while the Wi-Fi
    // driver owns a powered C6 modem. Check digital gates before FE/MAC.
    unsafe { core::ptr::without_provenance::<u32>(addr).read_volatile() }
}
pub const WIDTH: usize = 11;
pub fn sample(us: u32) -> [u32; WIDTH] {
    let clk = read(0x600a9814) & 0x1ffff;
    let mut row = [0; WIDTH];
    row[0] = us;
    row[1] = read(0x600b0154) >> 28;
    row[2] = clk;
    row[3] = read(0x600a9818) & 0x1ffff;
    if clk & 0x10600 != 0x10600 {
        return row;
    }
    row[4] = (read(0x600a0910) >> 14 & 3)
        | ((read(0x600a0904) & 1) << 2)
        | ((read(0x600a090c) >> 27 & 1) << 3)
        | ((read(0x600a702c) >> 23 & 1) << 4)
        | ((read(0x600a7030) >> 29 & 1) << 5)
        | ((read(0x600a981c) >> 1 & 1) << 6);
    row[5] = (read(0x600a702c) >> 8 & 127)
        | ((read(0x600a713c) >> 18 & 127) << 8)
        | ((read(0x600a7094) >> 2 & 127) << 16)
        | ((read(0x600a0958) >> 4 & 255) << 24);
    row[6] = read(0x600a7848) & 0x1fff_ffff;
    row[7] = (read(0x600a4ddc) & 3)
        | ((read(0x600a4080) >> 31) << 2)
        | (u32::from(read(0x600a4088) != 0) << 3)
        | (u32::from(read(0x600a408c) & 0xfffff != 0) << 4);
    row[8] = read(0x600a0914) & 0x3ffff;
    row[9] = read(0x600a7068) & 0xffff;
    row[10] = u32::from(read(0x600a9814) & 0x1ffff == clk);
    row
}
