use crate::{PERIOD, halt, now};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use esp_hal::{
    Blocking,
    analog::adc::{Adc, AdcConfig, AdcPin, Attenuation},
    handler,
    interrupt::Priority,
    peripherals::{ADC1, GPIO1, SYSTIMER},
    system::Cpu,
    time::Duration,
    timer::{PeriodicTimer, systimer::SystemTimer},
};
use esp_sync::NonReentrantMutex;
use slos_ipc::{Channel, Publisher, stream::Sink};
use slos_rt::{Event, Executive, packet::Packetizer};
use static_cell::StaticCell;

static LOCAL: StaticCell<Channel> = StaticCell::new();
static ISR: NonReentrantMutex<Option<Capture>> = NonReentrantMutex::new(None);
static PACKETS: AtomicU32 = AtomicU32::new(0);
static RETRIES: AtomicU32 = AtomicU32::new(0);
static IRQ: AtomicU32 = AtomicU32::new(0);
static PEAK_US: AtomicU32 = AtomicU32::new(0);

pub fn progress() -> [u32; 2] {
    [IRQ.load(Relaxed), PACKETS.load(Relaxed)]
}
static JITTER_US: AtomicU32 = AtomicU32::new(0);
pub fn stats() -> [u32; 5] {
    let [irq, packed] = progress();
    [
        irq,
        packed,
        RETRIES.load(Relaxed),
        PEAK_US.load(Relaxed),
        JITTER_US.load(Relaxed),
    ]
}

struct Capture {
    timer: PeriodicTimer<'static, Blocking>,
    adc: Adc<'static, ADC1<'static>, Blocking>,
    pin: AdcPin<GPIO1<'static>, ADC1<'static>>,
    exec: Executive<'static>,
    previous: Option<u64>,
}

#[handler(priority=Priority::Priority2)]
fn sample() {
    let start = now();
    ISR.with(|slot| {
        let Some(task) = slot.as_mut() else { halt() };
        task.timer.clear_interrupt();
        if Cpu::current() != Cpu::AppCpu {
            halt()
        }
        if let Some(last) = task.previous.replace(start) {
            let error = start.wrapping_sub(last).abs_diff(PERIOD.get().into());
            JITTER_US.store(
                JITTER_US
                    .load(Relaxed)
                    .max(u32::try_from(error).unwrap_or(u32::MAX)),
                Relaxed,
            );
        }
        let tick = IRQ.load(Relaxed).wrapping_add(1);
        IRQ.store(tick, Relaxed);
        #[cfg(feature = "stall-lab")]
        if tick == 5000 {
            task.timer.unlisten();
            return;
        }
        let event = task.exec.on_interrupt(start, || {
            #[cfg(feature = "transient-lab")]
            if tick == 256 {
                return None;
            }
            while now().wrapping_sub(start) < 400 {
                if let Ok(value) = task.adc.read_oneshot(&mut task.pin) {
                    return (value <= 4095 && now().wrapping_sub(start) < 400).then_some(value);
                }
            }
            None
        });
        match event {
            Event::Halted(_) => task.timer.unlisten(),
            Event::Retry => RETRIES.store(RETRIES.load(Relaxed).saturating_add(1), Relaxed),
            _ => {}
        }
        let cost = now().wrapping_sub(start);
        if cost >= u64::from(PERIOD.get()) {
            task.timer.unlisten();
        }
        PEAK_US.store(
            PEAK_US
                .load(Relaxed)
                .max(u32::try_from(cost).unwrap_or(u32::MAX)),
            Relaxed,
        );
    });
}

pub fn run(
    adc: ADC1<'static>,
    pin: GPIO1<'static>,
    timg: SYSTIMER<'static>,
    tx: Publisher<'static>,
    sink: Sink<'static>,
) -> ! {
    let cpu = Cpu::current();
    if cpu != Cpu::AppCpu {
        halt()
    }
    let (tap, rx) = LOCAL.init_with(Channel::default).split();
    let mut job = Packetizer::new(rx, sink, (PERIOD.get() * 1000).try_into().unwrap());
    let mut cfg = AdcConfig::new();
    let pin = cfg.enable_pin(pin, Attenuation::_11dB);
    let adc = Adc::new(adc, cfg).unwrap();
    let mut timer = PeriodicTimer::new(SystemTimer::new(timg).alarm0);
    timer.set_interrupt_handler(sample);
    let exec = Executive::new(tx, cpu as u8, now(), PERIOD).with_background(tap, 2);
    ISR.with(|slot| {
        let task = slot.insert(Capture {
            timer,
            adc,
            pin,
            exec,
            previous: None,
        });
        task.timer
            .start(Duration::from_micros(PERIOD.get().into()))
            .unwrap();
        task.timer.listen();
    });
    let mut processed = 0u32;
    loop {
        match job.step() {
            Ok(true) => {
                processed = processed.wrapping_add(1);
                PACKETS.store(processed, Relaxed);
            }
            Ok(false) => core::hint::spin_loop(),
            Err(_) => halt(),
        }
    }
}
