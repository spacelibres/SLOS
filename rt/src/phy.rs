//! Receive preflight only. No radio-ready state, gain, tuning or TX controls.
//! The port owns all hardware, validates the initial state and bounds each wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Failure {
    Busy = 1,
    Power,
    Clock,
    Reset,
    Isolation,
    Counter,
    Range,
    Spread,
    Restore,
}

pub trait Bootstrap {
    /// Read-only precondition. Refuse shared or ambiguous ownership.
    fn idle(&self) -> bool;
    fn power(&mut self) -> bool;
    fn clock(&mut self) -> bool;
    fn reset(&mut self) -> bool;
    fn de_isolate(&mut self) -> bool;
    /// Count reference edges over 1024 slow cycles.
    fn count(&mut self) -> Option<u32>;
    /// Restore and compare all owned controls, including after partial setup.
    fn restore(&mut self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub edges: [u32; 3],
    pub slow_hz: u32,
}

/// Screening window for an internal RC oscillator, relative to a nominal
/// reference. These bounds are lab policy, not a crystal accuracy guarantee.
pub fn screen(mut edges: [u32; 3], reference_hz: u32) -> Result<Reading, Failure> {
    edges.sort_unstable();
    let [low, mid, high] = edges;
    let ticks = u64::from(reference_hz) * 1024;
    if low == 0 || ticks < 80_000 * u64::from(high) || ticks > 240_000 * u64::from(low) {
        return Err(Failure::Range);
    }
    if 100 * u64::from(high - low) > u64::from(mid) {
        return Err(Failure::Spread);
    }
    let slow_hz = ((ticks + u64::from(mid) / 2) / u64::from(mid)) as u32;
    Ok(Reading { edges, slow_hz })
}

pub fn trial(port: &mut impl Bootstrap, reference_hz: u32) -> Result<Reading, Failure> {
    trial_with(port, reference_hz, || ()).map(|(reading, ())| reading)
}

/// Run one bounded, trusted port observation after screening. Neither reading
/// nor observation escapes if restoring the wrapper fails.
pub fn trial_with<T>(
    port: &mut impl Bootstrap,
    reference_hz: u32,
    observe: impl FnOnce() -> T,
) -> Result<(Reading, T), Failure> {
    if !port.idle() {
        return Err(Failure::Busy);
    }
    let result = (|| {
        if !port.power() {
            return Err(Failure::Power);
        }
        if !port.clock() {
            return Err(Failure::Clock);
        }
        if !port.reset() {
            return Err(Failure::Reset);
        }
        if !port.de_isolate() {
            return Err(Failure::Isolation);
        }
        let mut edges = [0; 3];
        for n in &mut edges {
            *n = port.count().ok_or(Failure::Counter)?;
        }
        screen(edges, reference_hz).map(|reading| (reading, observe()))
    })();
    if !port.restore() {
        return Err(Failure::Restore);
    }
    result
}
