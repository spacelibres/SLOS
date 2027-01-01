// Fixed selections from the C6 RX statistics getters. The low half
// of 0x30c is the MPDU projection. Its high half is not a packet count.
const OFFSETS: [usize; 10] = [
    0x310, 0x314, 0x318, 0x31c, 0x324, 0x30c, 0x380, 0x358, 0x360, 0x35c,
];
pub(super) fn project(read: impl Fn(usize) -> u32) -> (u32, [u32; 10]) {
    let mut values = [0; 10];
    let mut control = (read(0x308) & 3) | ((read(0xc00) >> 16 & 1) << 2);
    for (j, offset) in OFFSETS.into_iter().enumerate() {
        let a = read(offset);
        let b = read(offset);
        if j == 2 {
            control |= ((a >> 16) & 1) << 3;
        }
        let mask = if j < 5 { 0x3ff } else { 0xffff };
        values[j] = (a & mask) | ((b & mask) << 16);
    }
    (control, values)
}
