//! Paired, fixed hardware accumulator and DMA observations.
//! Clock controls only. Never invoke PHY calibration or tune an oscillator.
use super::{
    super::{CTRL as WRITER, DONE, bus::delay},
    CTRL, MODE, done, now, read, results, write,
};
pub(in crate::port::dump) struct Window {
    mode: u32,
    ctrl: u32,
    config: u32,
    old: [u32; 7],
}
impl Window {
    pub(in crate::port::dump) fn arm(id: u32, gate: u32, n: u32, r: &mut [u32; 17]) -> Self {
        // SAFETY: exclusive startup, no other modem client.
        let sys = unsafe { &*esp32c6::MODEM_SYSCON::ptr() };
        let e = sys.clk_conf1();
        let f = sys.clk_conf1_force_on();
        assert_eq!((e.read().bits(), f.read().bits()), (0xf97dff, 0xf97dff));
        e.modify(|_, w| w.clk_fe_cal_160m_en().bit(gate & 1 != 0));
        f.modify(|_, w| w.clk_fe_cal_160m_fo().bit(gate & 2 != 0));
        delay(4);
        r[0] = id;
        r[1] = gate;
        r[2] = n;
        r[3] = e.read().bits();
        r[4] = f.read().bits();
        let mode = read(MODE);
        let ctrl = read(CTRL);
        assert_eq!(ctrl & 3, 0);
        let config = (ctrl & !0x19_fffc) | 0x10_0000 | (n << 2);
        r[5] = done();
        write(MODE, (mode & !0x0c00_0000) | 0x0400_0000);
        write(CTRL, config);
        write(CTRL, config | 1);
        delay(1);
        r[5] |= done() << 1;
        Self {
            mode,
            ctrl,
            config,
            old: results(),
        }
    }
    pub(in crate::port::dump) fn poll(self, t: u64, r: &mut [u32; 17]) -> bool {
        let delay_us = 4;
        delay(delay_us);
        r[14] = delay_us as u32;
        write(CTRL, self.config | 3);
        let start = now();
        assert_eq!(read(CTRL), self.config | 3);
        r[6] = (start - t) as u32;
        r[5] |= done() << 2;
        while now() - start < 2000 {
            if r[7] == 0 && done() != 0 {
                r[7] = (now() - start) as u32;
            }
            if r[8] == 0 && read(WRITER) & DONE != 0 {
                r[8] = (now() - t) as u32;
            }
            if r[7] != 0 && r[8] != 0 {
                break;
            }
        }
        r[15] = (now() - start) as u32;
        let observed = results();
        delay(3);
        r[5] |= done() << 3;
        r[5] |= u32::from(results() == observed) << 4;
        for (i, (&x, prev)) in observed.iter().zip(self.old).enumerate() {
            r[9] |= (u32::from(x != 0) << i) | (u32::from(x != prev) << (i + 8));
        }
        if r[7] != 0 {
            r[10..13].copy_from_slice(&observed[4..7]);
        }
        write(CTRL, self.config | 1);
        delay(2);
        r[5] |= done() << 5;
        write(CTRL, self.config);
        write(CTRL, self.ctrl);
        write(MODE, self.mode);
        delay(2);
        r[5] |= done() << 6;
        assert_eq!((read(MODE), read(CTRL)), (self.mode, self.ctrl));
        // SAFETY: exclusive, restore only the two test fields.
        let sys = unsafe { &*esp32c6::MODEM_SYSCON::ptr() };
        sys.clk_conf1_force_on()
            .modify(|_, w| w.clk_fe_cal_160m_fo().clear_bit());
        sys.clk_conf1()
            .modify(|_, w| w.clk_fe_cal_160m_en().clear_bit());
        assert_eq!(
            (
                sys.clk_conf1().read().bits(),
                sys.clk_conf1_force_on().read().bits()
            ),
            (0xf97dff, 0xf97dff)
        );
        r[13] = 1;
        r[8] != 0
    }
}

pub(in crate::port::dump) fn stats(words: &[u32], trial: &[u32; 17], r: &mut [u32; 17]) {
    let regs = trial[10..13].try_into().unwrap();
    *r = slos_rt::c6_domain::compare(words, trial[2], trial[7] != 0, regs).unwrap();
}
