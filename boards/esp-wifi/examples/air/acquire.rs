//! HP timer runs SLOS acquisition. Radio, CRC and USB stay in GP context.
use core::num::NonZeroU32;
use esp_hal::{
    Blocking,
    analog::adc::{Adc, AdcConfig, AdcPin, Attenuation},
    handler,
    interrupt::Priority,
    peripherals::{ADC1, GPIO0, TIMG1},
    time::{Duration, Instant},
    timer::{PeriodicTimer, timg::TimerGroup},
};
use esp_sync::NonReentrantMutex;
use slos_ipc::{
    Channel,
    stream::{COUNT, Pipe, Source},
};
use slos_rt::{Event, Executive, packet::Packetizer};
use static_cell::StaticCell;
pub struct Hardware(pub ADC1<'static>, pub GPIO0<'static>, pub TIMG1<'static>);
static PIPE: StaticCell<Pipe> = StaticCell::new();
static CH: StaticCell<Channel> = StaticCell::new();
static CAPTURE: NonReentrantMutex<Option<Capture>> = NonReentrantMutex::new(None);
struct Capture {
    timer: PeriodicTimer<'static, Blocking>,
    adc: Adc<'static, ADC1<'static>, Blocking>,
    pin: AdcPin<GPIO0<'static>, ADC1<'static>>,
    packets: Packetizer<'static>,
    exec: Executive<'static>,
    n: usize,
    failed: bool,
}
fn now() -> u64 {
    Instant::now().duration_since_epoch().as_micros()
}
#[handler(priority=Priority::Priority2)]
fn tick() {
    CAPTURE.with(|slot| {
        let c = slot.as_mut().unwrap();
        c.timer.clear_interrupt();
        let t = now();
        let e = c.exec.on_interrupt(t, || {
            while now() - t < 500 {
                if let Ok(x) = c.adc.read_oneshot(&mut c.pin) {
                    return (x < 4096).then_some(x);
                }
            }
            None
        });
        if e != Event::Published || c.packets.step() != Ok(true) {
            c.failed = true;
        } else {
            c.n += 1;
        }
        if c.failed || c.n == super::BLOCKS as usize * COUNT {
            c.timer.unlisten();
        }
    });
}
pub fn start(hw: Hardware) -> Source<'static> {
    // SAFETY: exclusive ADC1 ownership before conversion and timer startup.
    let reg = unsafe { &*esp32c6::PCR::ptr() }.saradc_conf();
    reg.modify(|_, w| w.saradc_reg_rst_en().clear_bit());
    let mut cfg = AdcConfig::new();
    let pin = cfg.enable_pin(hw.1, Attenuation::_11dB);
    let adc = Adc::new(hw.0, cfg).unwrap();
    let mut timer = PeriodicTimer::new(TimerGroup::new(hw.2).timer0);
    timer.set_interrupt_handler(tick);
    let (tx, rx) = CH.init_with(Channel::default).split();
    let (sink, source) = PIPE.init_with(Pipe::default).split();
    let packets = Packetizer::new(rx, sink, NonZeroU32::new(super::PERIOD_US * 1000).unwrap());
    let exec = Executive::new(tx, 0, now(), NonZeroU32::new(super::PERIOD_US).unwrap());
    CAPTURE.with(|slot| {
        let c = slot.insert(Capture {
            timer,
            adc,
            pin,
            packets,
            exec,
            n: 0,
            failed: false,
        });
        c.timer
            .start(Duration::from_micros(super::PERIOD_US as u64))
            .unwrap();
        c.timer.listen();
    });
    source
}
pub fn stop() -> bool {
    CAPTURE.with(|slot| {
        let c = slot.as_mut().unwrap();
        c.timer.unlisten();
        !c.failed && c.n == super::BLOCKS as usize * COUNT
    })
}
