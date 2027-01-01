//! Only called between stopped windows, before CKGEN and after its release.
use super::{Ana, access, byte, delay, now, power};
use slos_rt::c6_synth::sdm::{BASE, Port, Step, change};

struct Stopped<'a>(&'a Ana);

fn stopped() -> bool {
    power().rf_pwc().read().bits() >> 28 == 10 && super::super::read(super::super::RX_CTL) == 0
}
impl Stopped<'_> {
    fn pair(&self) -> Option<[u8; 2]> {
        if !stopped() {
            return None;
        }
        Some([byte(self.0, 0x63, 0)?, byte(self.0, 0x63, 4)?])
    }
}
impl Port for Stopped<'_> {
    fn sample(&mut self) -> Option<u32> {
        let [gate, frac] = self.pair()?;
        let flags = byte(self.0, 0x62, 7)?;
        let status = byte(self.0, 0x62, 12)?;
        stopped().then_some(u32::from_be_bytes([gate, frac, flags, status]))
    }
    fn issue(&mut self, step: Step) -> bool {
        let Some((reg, data)) = self.pair().and_then(|v| step.command(v)) else {
            return false;
        };
        let ctrl = self.0.i2c_ctrl(1);
        if !stopped()
            || ctrl.read().busy().bit()
            || self.0.ana_conf1().read().bits() & 0x7ff != 0x7ef
        {
            return false;
        }
        // SAFETY: pair just selected block 0x63. The sealed Step authorizes
        // only .0 bit 3 or .4 bit 6, from paired, known startup values.
        ctrl.write(|w| unsafe {
            w.slave_addr()
                .bits(0x63)
                .slave_reg_addr()
                .bits(reg)
                .data()
                .bits(data)
                .read_write()
                .set_bit()
        });
        let start = now();
        while ctrl.read().busy().bit() {
            if now() - start >= 100 {
                return false;
            }
        }
        stopped()
    }
}

pub(super) fn apply(row: &mut [u32], restore: bool) -> bool {
    let switched = match row[88 - 26] {
        23 => false,
        24 => true,
        _ => return false,
    };
    let k = BASE - 26 + 4 * usize::from(restore);
    let result = access(|bus| change(&mut Stopped(bus), switched, restore));
    delay(250);
    let Ok(trace) = result else {
        return false;
    };
    row[k..k + 4].copy_from_slice(&trace);
    true
}
