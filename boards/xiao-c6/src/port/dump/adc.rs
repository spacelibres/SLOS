//! Read only the documented baseband ADC fields on the internal I2C bus.
//! Called before LP, ADC, interrupts and other modem clients start.
use crate::now;

/// The clock and slave mask are restored. The completed read command is
/// never replayed: that would risk reissuing an earlier write.
pub(super) fn snapshot() -> u32 {
    // SAFETY: startup owns both peripherals. No other driver runs until
    // all three read-only transactions have completed and gates are restored.
    let (lp, bus) = unsafe { (&*esp32c6::MODEM_LPCON::ptr(), &*esp32c6::I2C_ANA_MST::ptr()) };
    let clk = lp.clk_conf();
    let fo = lp.clk_conf_force_on();
    let en = clk.read().clk_i2c_mst_en().bit();
    let forced = fo.read().clk_i2c_mst_fo().bit();
    clk.modify(|_, w| w.clk_i2c_mst_en().set_bit());
    fo.modify(|_, w| w.clk_i2c_mst_fo().set_bit());
    assert!(clk.read().clk_i2c_mst_en().bit() && fo.read().clk_i2c_mst_fo().bit());
    let master = usize::from(!bus.ana_conf2().read().bbpll_mst_sel().bit());
    let ctrl = bus.i2c_ctrl(master);
    assert!(!ctrl.read().busy().bit());
    let mask = bus.ana_conf1();
    let saved = mask.read().bits();
    // SAFETY: select BBPLL alone for reads, following the C6 HAL.
    mask.write(|w| unsafe { w.bits(0x00ff_ffff).bbpll_rd().clear_bit() });
    assert!(!mask.read().bbpll_rd().bit());
    let read = |addr: u8| {
        // SAFETY: BBPLL (0x66), fixed read-only offsets, R/W cleared.
        ctrl.write(|w| unsafe {
            w.slave_addr()
                .bits(0x66)
                .slave_reg_addr()
                .bits(addr)
                .read_write()
                .clear_bit()
        });
        let t = now();
        loop {
            let value = ctrl.read();
            if !value.busy().bit() {
                assert!(!value.read_write().bit());
                assert_eq!(value.slave_addr().bits(), 0x66);
                assert_eq!(value.slave_reg_addr().bits(), addr);
                break u32::from(value.data().bits());
            }
            // An unresponsive peripheral is fatal. Do not reuse a busy bus.
            assert!(now() - t < 100);
        }
    };
    let sample = || read(4) | read(9) << 8 | read(10) << 16;
    let word = sample();
    assert_eq!(word, sample());
    let done = u32::from(bus.ana_conf0().read().cal_done().bit());
    mask.write(|w| unsafe { w.bits(saved) });
    assert_eq!(mask.read().bits(), saved);
    fo.modify(|_, w| w.clk_i2c_mst_fo().bit(forced));
    clk.modify(|_, w| w.clk_i2c_mst_en().bit(en));
    assert_eq!(fo.read().clk_i2c_mst_fo().bit(), forced);
    assert_eq!(clk.read().clk_i2c_mst_en().bit(), en);
    word | done << 24 | (master as u32) << 25
}
