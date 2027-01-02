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
    #[cfg(not(feature = "direct"))]
    exec: Executive<'static>,
    #[cfg(feature = "direct")]
    exec: slos_rt::external_timer::ExternalTimer<'static>,
    n: usize,
    failure: u8,
    peak_us: u32,
    over_500: u32,
    #[cfg(feature = "direct")]
    edges: EdgeTiming,
}
fn now() -> u64 {
    Instant::now().duration_since_epoch().as_micros()
}
// Direct traffic shares the HP core with the radio. Measure delivery
// separately from ADC work so a delayed interrupt cannot look like a slow ADC.
#[cfg(feature = "direct")]
#[derive(Default)]
struct EdgeTiming {
    last: Option<u64>,
    min: u32,
    max: u32,
}
#[cfg(feature = "direct")]
impl EdgeTiming {
    fn observe(&mut self, t: u64) {
        if let Some(prev) = self.last.replace(t) {
            let elapsed = t.saturating_sub(prev).min(u32::MAX as u64) as u32;
            self.min = if self.min == 0 {
                elapsed
            } else {
                self.min.min(elapsed)
            };
            self.max = self.max.max(elapsed);
        }
    }
}
#[cfg_attr(feature = "direct", handler(priority=Priority::Priority3))]
#[cfg_attr(not(feature = "direct"), handler(priority=Priority::Priority2))]
fn tick() {
    CAPTURE.with(|slot| {
        let c = slot.as_mut().unwrap();
        c.timer.clear_interrupt();
        let t = now();
        #[cfg(feature = "direct")]
        c.edges.observe(t);
        // Include time preempted by higher-priority work. A direct session
        // allows at most one fifth of the 10 ms tick, never a second sample.
        let budget = if cfg!(feature = "direct") {
            super::PERIOD_US as u64 / 5
        } else {
            500
        };
        let e = c.exec.on_interrupt(t, || {
            while now() - t < budget {
                if let Ok(x) = c.adc.read_oneshot(&mut c.pin) {
                    return (x < 4096).then_some(x);
                }
            }
            None
        });
        let elapsed = (now() - t).min(u32::MAX as u64) as u32;
        c.peak_us = c.peak_us.max(elapsed);
        c.over_500 += u32::from(elapsed >= 500);
        c.failure = match e {
            Event::Published => match c.packets.step() {
                Ok(true) => {
                    c.n += 1;
                    0
                }
                Ok(false) => 87,
                Err(_) => 88,
            },
            Event::Idle => 83,
            Event::Retry => 84,
            Event::Full => 85,
            Event::Halted(slos_rt::Fault::Acquisition) => 86,
            Event::Halted(_) => 89,
        };
        if c.failure != 0 || c.n == super::BLOCKS as usize * COUNT {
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
    #[cfg(feature = "direct")]
    let exec = slos_rt::external_timer::ExternalTimer::new(exec);
    CAPTURE.with(|slot| {
        let c = slot.insert(Capture {
            timer,
            adc,
            pin,
            packets,
            exec,
            n: 0,
            failure: 0,
            peak_us: 0,
            over_500: 0,
            #[cfg(feature = "direct")]
            edges: EdgeTiming::default(),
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
        c.failure == 0 && c.n == super::BLOCKS as usize * COUNT
    })
}

#[cfg(feature = "direct")]
pub fn produced() -> Result<u32, u8> {
    CAPTURE.with(|slot| {
        let c = slot.as_ref().ok_or(76)?;
        if c.failure != 0 {
            return Err(c.failure);
        }
        Ok((c.n / COUNT) as u32)
    })
}
#[cfg(feature = "direct")]
pub fn timing() -> (usize, u32, u32, u32, u32, u64) {
    CAPTURE.with(|slot| {
        let c = slot.as_ref().unwrap();
        (
            c.n,
            c.peak_us,
            c.over_500,
            c.edges.min,
            c.edges.max,
            c.exec.span_us(),
        )
    })
}
