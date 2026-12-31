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
use slos_rt::protection::Resource;
use slos_rt::{Event, Executive, packet::Packetizer};
use static_cell::StaticCell;

static BOOT: AtomicU32 = AtomicU32::new(0);
pub fn seal_vectors() {
    use core::sync::atomic::Ordering::{Acquire, Release};
    while BOOT.load(Acquire) != 1 {
        core::hint::spin_loop()
    }
    crate::port::pms::enable();
    BOOT.store(2, Release);
    while BOOT.load(Acquire) != 3 {
        core::hint::spin_loop()
    }
}
static LOCAL: StaticCell<Channel> = StaticCell::new();
static ISR: NonReentrantMutex<Option<Capture>> = NonReentrantMutex::new(None);
use crate::port::context;
static JOB: NonReentrantMutex<Option<Packetizer<'static>>> = NonReentrantMutex::new(None);
static AUDITS: AtomicU32 = AtomicU32::new(0);
static STARTS: AtomicU32 = AtomicU32::new(0);
static RESUMED: AtomicU32 = AtomicU32::new(0);
static NOTICES: NonReentrantMutex<slos_rt::objects::Queue<u32, 8>> =
    NonReentrantMutex::new(slos_rt::objects::Queue::new());
static POSTED: AtomicU32 = AtomicU32::new(0);
static RECEIVED: AtomicU32 = AtomicU32::new(0);
static REJECTED: AtomicU32 = AtomicU32::new(0);
pub fn queue_stats() -> [u32; 3] {
    [&POSTED, &RECEIVED, &REJECTED].map(|c| c.load(Relaxed))
}
fn inc(c: &AtomicU32) {
    c.store(c.load(Relaxed).wrapping_add(1), Relaxed)
}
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
        crate::port::require_adc();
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
        struct Input<'a>(
            &'a mut Adc<'static, ADC1<'static>, Blocking>,
            &'a mut AdcPin<GPIO1<'static>, ADC1<'static>>,
        );
        impl slos_rt::hal::Adc12 for Input<'_> {
            fn try_read(&mut self) -> Option<u16> {
                #[cfg(not(feature = "capture-lab"))]
                {
                    self.0.read_oneshot(self.1).ok()
                }
                #[cfg(feature = "capture-lab")]
                {
                    let _ = (&self.0, &self.1);
                    crate::port::capture::latest()
                }
            }
        }
        let mut input = Input(&mut task.adc, &mut task.pin);
        let event = task.exec.on_interrupt(start, || {
            #[cfg(feature = "transient-lab")]
            if tick == 256 {
                return None;
            }
            slos_rt::hal::acquire(&crate::port::BoardClock, &mut input, start, 400)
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
        crate::metrics::sampled(start, cost);
        PEAK_US.store(
            PEAK_US
                .load(Relaxed)
                .max(u32::try_from(cost).unwrap_or(u32::MAX)),
            Relaxed,
        );
    });
    context::tick(IRQ.load(Relaxed));
}

pub fn audit_stats() -> [u32; 3] {
    [
        AUDITS.load(Relaxed),
        STARTS.load(Relaxed),
        RESUMED.load(Relaxed),
    ]
}
pub fn run(
    adc: ADC1<'static>,
    pin: GPIO1<'static>,
    timg: SYSTIMER<'static>,
    tx: Publisher<'static>,
    sink: Sink<'static>,
    #[cfg(feature = "capture-lab")] dma: esp_hal::peripherals::DMA_CH1<'static>,
) -> ! {
    let cpu = Cpu::current();
    if cpu != Cpu::AppCpu {
        halt()
    }
    let (tap, rx) = LOCAL.init_with(Channel::default).split();
    JOB.with(|s| {
        *s = Some(Packetizer::new(
            rx,
            sink,
            (PERIOD.get() * 1000).try_into().unwrap(),
        ))
    });
    let mut cfg = AdcConfig::new();
    let pin = cfg.enable_pin(pin, Attenuation::_11dB);
    let adc = Adc::new(adc, cfg).unwrap();
    let sys = SystemTimer::new(timg);
    let mut timer = PeriodicTimer::new(sys.alarm0);
    #[cfg(feature = "timer-lab")]
    crate::alarms::install(esp_hal::timer::OneShotTimer::new(sys.alarm1));
    timer.set_interrupt_handler(sample);
    BOOT.store(1, core::sync::atomic::Ordering::Release);
    while BOOT.load(core::sync::atomic::Ordering::Acquire) != 2 {
        core::hint::spin_loop()
    }
    #[cfg(feature = "isolation-lab")]
    {
        crate::port::pms::test_write(true);
        crate::port::pms::probe_banks();
    }
    assert!(crate::port::pms::healthy());
    #[cfg(feature = "capture-lab")]
    let mut ring = crate::port::capture::start(dma);
    BOOT.store(3, core::sync::atomic::Ordering::Release);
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
    #[cfg(feature = "timer-lab")]
    crate::alarms::start();
    loop {
        #[cfg(feature = "capture-lab")]
        ring.poll();
        core::hint::spin_loop()
    }
}
pub(crate) extern "C" fn pack() -> ! {
    crate::port::require(Resource::Stream);
    let mut job = JOB.with(|s| s.take().unwrap());
    let mut processed = 0u32;
    loop {
        crate::metrics::dispatched();
        crate::port::require(Resource::PacketBank);
        #[cfg(feature = "sync-lab")]
        {
            context::nested();
            context::lock();
        }
        match job.step() {
            Ok(true) => {
                crate::metrics::packed(job.last_start_us().unwrap());
                processed = processed.wrapping_add(1);
                PACKETS.store(processed, Relaxed);
                if processed.is_multiple_of(8) {
                    if NOTICES.with(|q| q.send(processed)).is_ok() {
                        inc(&POSTED)
                    } else {
                        inc(&REJECTED)
                    }
                }
            }
            Ok(false) => core::hint::spin_loop(),
            Err(_) => halt(),
        }
        #[cfg(feature = "sync-lab")]
        {
            context::unlock();
            context::release_nested();
        }
        context::complete();
    }
}

// All locks and borrows must be released before a self-reported exit.
pub(crate) extern "C" fn audit() -> ! {
    #[cfg(feature = "iq-lab")]
    let mut receiver = slos_rt::iq::Receiver::new(crate::iq_lab::FORMAT);
    let generation = STARTS.load(Relaxed) + 1;
    STARTS.store(generation, Relaxed);
    let mut count = 0u32;
    loop {
        #[cfg(feature = "timer-lab")]
        crate::alarms::entered();
        crate::port::require(Resource::AuditBank);
        #[cfg(feature = "iq-lab")]
        crate::iq_lab::step(&mut receiver);
        count = count.wrapping_add(1);
        #[cfg(feature = "breach-lab")]
        if count == 626 {
            crate::port::pms::trigger()
        }
        #[cfg(feature = "panic-lab")]
        if count == 626 {
            panic!("audit exception experiment")
        }
        #[cfg(feature = "sync-lab")]
        if count == 3 {
            context::lock();
            let start = now();
            // The packet task must block and boost us before handoff.
            while context::inheritance()[0] == 0 {
                if now().wrapping_sub(start) > 1500 {
                    crate::stop(slos_rt::protection::Fatal::Schedule)
                }
                core::hint::spin_loop()
            }
            // The packetizer owns lock 1 and is waiting for our lock 0.
            context::nested();
            context::unlock();
        }
        if let Some(value) = NOTICES.with(|q| q.receive()) {
            if !value.is_multiple_of(8) {
                halt()
            }
            inc(&RECEIVED)
        }
        let pattern = core::hint::black_box([count ^ generation; 32]);
        let before = PACKETS.load(Relaxed);
        #[cfg(feature = "isolation-lab")]
        if count == 3 {
            // Deliberately span an IRQ without yielding. The priority-2
            // packetizer must run and return to this live call frame.
            let t = now();
            while now().wrapping_sub(t) < 1350 {
                core::hint::spin_loop()
            }
        }
        if core::hint::black_box(&pattern)
            .iter()
            .any(|&v| v != count ^ generation)
        {
            context::retire_audit()
        }
        if PACKETS.load(Relaxed) != before {
            RESUMED.store(RESUMED.load(Relaxed).wrapping_add(1), Relaxed);
        }
        #[cfg(feature = "isolation-lab")]
        if count == 6 && generation == 1 {
            context::retire_audit()
        }
        AUDITS.store(AUDITS.load(Relaxed).wrapping_add(1), Relaxed);
        context::complete();
    }
}
