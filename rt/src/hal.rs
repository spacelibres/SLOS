//! Port contracts. No vendor types, interrupts, raw pointers or heap here.
use crate::pool::{Lease, Pool};

pub trait Clock {
    fn micros(&self) -> u64;
}
pub trait Adc12 {
    /// One nonblocking conversion attempt.
    fn try_read(&mut self) -> Option<u16>;
}
/// A stalled clock still requires an independent hardware watchdog.
pub fn acquire(clock: &impl Clock, adc: &mut impl Adc12, start: u64, budget: u32) -> Option<u16> {
    let limit = start.checked_add(budget.into())?;
    let mut last = start;
    loop {
        let now = clock.micros();
        if now < last || now >= limit {
            return None;
        }
        if let Some(v) = adc.try_read() {
            let end = clock.micros();
            return (v < 4096 && end >= now && end < limit).then_some(v);
        }
        last = now;
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    Exhausted,
    Range,
    Start,
    Timeout,
    Corrupt,
}

/// Only trusted ports implement this. The engine must relinquish *both*
/// buffers before returning on any path, or fail closed without returning.
pub trait Dma<const B: usize> {
    fn copy(&mut self, tx: &[u8; B], rx: &mut [u8; B]) -> Result<(), TransferError>;
}

/// Compare against the original input, independent of the DMA source.
/// Return only a completed, validated destination to the caller.
pub fn transfer<'a, const N: usize, const B: usize>(
    pool: &'a Pool<N, B>,
    engine: &mut impl Dma<B>,
    input: &[u8; B],
) -> Result<Lease<'a, B>, TransferError> {
    let mut tx = pool.acquire().ok_or(TransferError::Exhausted)?;
    let mut rx = pool.acquire().ok_or(TransferError::Exhausted)?;
    tx.bytes_mut().copy_from_slice(input);
    // Poison destination to detect even a skipped zero byte.
    for (dst, src) in rx.bytes_mut().iter_mut().zip(input) {
        *dst = !*src
    }
    engine.copy(tx.bytes(), rx.bytes_mut())?;
    if rx.bytes() != input || tx.bytes() != input {
        return Err(TransferError::Corrupt);
    }
    Ok(rx)
}

/// Half-open window for the whole transfer. Check before submitting descriptors.
pub fn contained(low: usize, high: usize, addr: usize, len: usize) -> bool {
    len > 0
        && addr >= low
        && addr.is_multiple_of(4)
        && len.is_multiple_of(4)
        && addr.checked_add(len).is_some_and(|end| end <= high)
}
