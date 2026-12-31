//! Fixed, startup-only RX bus comparisons. Never accept host fields.
use super::{now, read, sense, write};
// Same two matching BBPLL reads as clock-lab. This checks configuration only.
const BASEBAND: u32 = 50_566_755;
const CLOCK: usize = 0x600a_0910;
const BUS: usize = 0x600a_0904;
const AUTO: usize = 0x600a_090c;
const FE: usize = 0x600a_0914;
const TEST: u32 = 1 << 20;
pub(super) fn powered(mode: u32) -> bool {
    matches!(mode, 74..=84)
}
pub(super) fn delay(us: u64) {
    let start = now();
    while now() - start < us {
        core::hint::spin_loop()
    }
}
fn observe() -> [u32; 2] {
    [read(0x600a_0918) & 511, (read(0x600a_091c) >> 18) & 511]
}
fn idle() {
    let start = now();
    while read(CLOCK) >> 31 != 0 {
        assert!(now() - start < 50, "RX bus busy")
    }
}
// The newer C6 RAM table routes selector 1 to FE[17:9] and FE[8:0].
// Keep the older ROM mapping above as an independent negative control.
fn mapped() -> u32 {
    read(FE) & 0x3ffff
}
fn pair(values: [u32; 2]) {
    let saved = read(BUS);
    for (index, value) in values.into_iter().enumerate() {
        idle();
        let cmd = (saved & !0x1fffe) | 4 | (((index as u32) + 1) << 15) | (value << 6);
        write(BUS, cmd);
        write(BUS, cmd | 2);
        delay(2);
        write(BUS, cmd);
        delay(5);
        idle();
        assert_eq!(read(BUS), cmd);
    }
}
pub(super) struct Receiver {
    clock: u32,
    bus: u32,
    auto: u32,
    fe: u32,
    forced: bool,
    pulse: bool,
}
impl Receiver {
    pub(super) fn start(mode: u32, row: &mut [u32; 17]) -> Self {
        assert_eq!(super::adc::snapshot(), BASEBAND);
        let clock = read(CLOCK);
        let bus = read(BUS);
        let auto = read(AUTO);
        let fe = read(FE);
        let forced = matches!(mode, 75..=84);
        let pulse = matches!(mode, 76 | 77 | 79..=84);
        let state = Self {
            clock,
            bus,
            auto,
            fe,
            forced,
            pulse,
        };
        assert_eq!(clock & 0x8000_c300, 0);
        assert_eq!(bus & 3, 0);
        assert_eq!(auto >> 27 & 1, 1);
        assert_eq!(fe & TEST, 0);
        assert_eq!(mapped(), 0, "initial RX state");
        assert_eq!(observe(), [0, 0]);
        let rx = if matches!(mode, 71..=84) { 0xc000 } else { 0 };
        let adc = match mode {
            72 | 81 => 0x200,
            73 | 82 => 0x300,
            _ => 0,
        };
        let config = clock | rx | adc;
        if rx != 0 {
            write(CLOCK, config);
        }
        if matches!(mode, 78..=84) {
            write(FE, read(FE) | TEST);
        }
        if forced {
            write(AUTO, auto & !(1 << 27));
            write(BUS, bus | 1);
            assert_eq!(read(AUTO), auto & !(1 << 27));
            assert_eq!(read(BUS), bus | 1);
            if pulse {
                pair(match mode {
                    76 | 79 => [0x189, 0],
                    83 => [0, 0x100],
                    84 => [0, 0],
                    _ => [0x189, 0x100],
                });
            }
        }
        delay(50);
        idle();
        assert_eq!(super::adc::snapshot(), BASEBAND);
        row[12..].copy_from_slice(&sense::measure(mode));
        row[13] |= ((read(CLOCK) >> 14) & 3) << 5;
        row[13] |= ((read(CLOCK) >> 8) & 3) << 7;
        let [a, b] = observe();
        row[13] |= a << 9 | b << 18 | ((read(FE) & TEST) << 7) | ((read(BUS) & 1) << 28);
        // Report matches, never a dump of unrelated fields.
        for slot in 0..12 {
            let v = read(0x600a_0918 + 4 * (slot / 3)) >> (9 * (slot % 3)) & 511;
            if v == 0x189 || v == 0x100 {
                row[15] |= 1 << (slot + 16);
            }
        }
        assert_eq!(row[15], 0, "estimator or alternate slots changed");
        row[15] = mapped();
        if forced {
            let expected = match mode {
                76 | 79 => 0x189 << 9,
                77 | 80..=82 => (0x189 << 9) | 0x100,
                83 => 0x100,
                _ => 0,
            };
            assert_eq!(row[15], expected, "RX selection mismatch");
        }
        state
    }
    pub(super) fn restore(self) {
        if self.forced {
            if self.pulse {
                pair([0, 0]);
                assert_eq!(mapped(), 0, "RX fields retained");
            }
            write(BUS, self.bus);
            write(AUTO, self.auto);
            delay(5);
        }
        if read(FE) & TEST != self.fe & TEST {
            write(FE, (read(FE) & !TEST) | (self.fe & TEST));
        }
        if read(CLOCK) & 0xc300 != self.clock & 0xc300 {
            write(CLOCK, (read(CLOCK) & !0xc300) | (self.clock & 0xc300));
        }
        assert_eq!(read(BUS), self.bus);
        assert_eq!(read(AUTO), self.auto);
        assert_eq!(read(FE) & TEST, self.fe & TEST);
        assert_eq!(read(CLOCK) & 0xc300, self.clock & 0xc300);
        assert_eq!(super::adc::snapshot(), BASEBAND);
        assert_eq!(observe(), [0, 0]);
    }
}
