//! Fixed C6 ADC observations. Only rate6 and its capture variants may change the divider in
//! the second active window. No analog transaction while MAC RX runs.
use super::super::{RX_CTL, Row, read as mac};
use super::{access, byte, power, read};
#[cfg(any(feature = "rate6-lab", feature = "pace6-lab"))]
use super::{delay, now};
use slos_rt::c6_bbadc::{self as model, Snapshot};

const DIGITAL: usize = 0x600a046c;
use super::super::ADC_BASE as BASE;
#[cfg(not(any(feature = "edge6-lab", feature = "speed6-lab", feature = "pace6-lab")))]
const _: () = assert!(BASE == 383);
const _: () = assert!(BASE + model::WORDS == super::super::DETAIL);

fn stopped() -> bool {
    mac(RX_CTL) == 0 && power().rf_pwc().read().bits() >> 28 == 14
}

fn sample() -> Option<Snapshot> {
    if !stopped() {
        return None;
    }
    let d = read(DIGITAL);
    let pair = access(|bus| {
        let one = || {
            Some(u32::from_le_bytes([
                byte(bus, 0x66, 4)?,
                byte(bus, 0x66, 8)?,
                byte(bus, 0x66, 9)?,
                byte(bus, 0x66, 10)?,
            ]))
        };
        Some([one()?, one()?, d])
    })?;
    (stopped() && read(DIGITAL) == d && model::valid(pair)).then_some(pair)
}

#[cfg(any(feature = "rate6-lab", feature = "pace6-lab"))]
struct Port(u32);
#[cfg(any(feature = "rate6-lab", feature = "pace6-lab"))]
impl model::RatePort for Port {
    fn read(&mut self) -> Option<Snapshot> {
        sample()
    }
    fn digital(&mut self, alt: bool) -> bool {
        let d = read(DIGITAL);
        if !stopped() || (d ^ self.0) & !model::SELECT != 0 {
            return false;
        }
        let target = if alt { self.0 & !model::SELECT } else { self.0 };
        // SAFETY: exclusive FE control. Only bit 29 differs from the
        // saved value. Never modify DAC selection or any other field.
        unsafe {
            core::ptr::without_provenance_mut::<u32>(DIGITAL).write_volatile(target);
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        delay(20);
        read(DIGITAL) == target
    }
    fn divider(&mut self, alt: bool) -> bool {
        if !stopped() {
            return false;
        }
        let (source, target) = if alt { (0x63, 0x6b) } else { (0x6b, 0x63) };
        let ok = access(|bus| {
            // Two immediate comparisons ensure all non-ADC fields are
            // still as captured. byte() leaves the BBPLL bank selected.
            if byte(bus, 0x66, 4) != Some(source) || byte(bus, 0x66, 4) != Some(source) {
                return false;
            }
            let ctrl = bus.i2c_ctrl(usize::from(!bus.ana_conf2().read().bbpll_mst_sel().bit()));
            if ctrl.read().busy().bit() || bus.ana_conf1().read().bbpll_rd().bit() {
                return false;
            }
            // SAFETY: fixed slave and register, two known bytes differing
            // only in DIV_ADC. No reset, oscillator, CPU, USB or DAC change.
            ctrl.write(|w| unsafe {
                w.slave_addr()
                    .bits(0x66)
                    .slave_reg_addr()
                    .bits(4)
                    .data()
                    .bits(target)
                    .read_write()
                    .set_bit()
            });
            let start = now();
            while ctrl.read().busy().bit() {
                if now() - start >= 100 {
                    return false;
                }
            }
            byte(bus, 0x66, 4) == Some(target)
        });
        delay(20);
        ok
    }
}

pub(in crate::port::wifi) struct Adc {
    before: Snapshot,
    armed: Snapshot,
}
impl Adc {
    pub(in crate::port::wifi) fn enter(r: &mut Row) -> Option<Self> {
        if r[20] == 0 {
            return None;
        }
        let before = sample().expect("ADC entry");
        #[cfg(any(feature = "rate6-lab", feature = "pace6-lab"))]
        let armed = if r[88] == 24 {
            model::apply(&mut Port(before[2]), before).expect("ADC rate")
        } else {
            sample().expect("ADC baseline")
        };
        #[cfg(not(any(feature = "rate6-lab", feature = "pace6-lab")))]
        let armed = sample().expect("ADC control");
        r[BASE..BASE + 3].copy_from_slice(&before);
        r[BASE + 3..BASE + 6].copy_from_slice(&armed);
        Some(Self { before, armed })
    }
    pub(in crate::port::wifi) fn poll(&self, r: &mut Row) -> bool {
        let ok = read(DIGITAL) == self.armed[2];
        r[BASE + 12] += u32::from(ok);
        ok
    }
    pub(in crate::port::wifi) fn finish(self, r: &mut Row) {
        let tail = sample();
        // Attempt rollback before examining or rejecting the tail.
        #[cfg(any(feature = "rate6-lab", feature = "pace6-lab"))]
        let after = if r[88] == 24 {
            model::restore(&mut Port(self.before[2]), self.before).ok()
        } else {
            sample()
        };
        #[cfg(not(any(feature = "rate6-lab", feature = "pace6-lab")))]
        let after = sample();
        let after = after.expect("ADC restore");
        let tail = tail.expect("ADC tail");
        assert!(model::same(after, self.before) && model::same(tail, self.armed));
        r[BASE + 6..BASE + 9].copy_from_slice(&tail);
        r[BASE + 9..BASE + 12].copy_from_slice(&after);
    }
}
