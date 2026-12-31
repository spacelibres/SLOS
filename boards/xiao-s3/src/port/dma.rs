//! Fixed-size GP staging. No command can supply an address or a length.
use crate::now;
use esp_hal::{
    dma::Mem2Mem,
    dma_descriptors,
    peripherals::{DMA_CH0, SPI2},
};
use slos_ipc::stream::BYTES;
use slos_rt::{
    hal::{Dma, TransferError, contained, transfer},
    pool::{Lease, Pool},
    protection::Resource,
};
use static_cell::StaticCell;

static STORAGE: StaticCell<Pool<2, BYTES>> = StaticCell::new();
pub(crate) struct Stage<D> {
    engine: D,
    pool: &'static Pool<2, BYTES>,
    completed: u32,
    peak: u32,
}
struct Driver<F>(F);
impl<F: FnMut(&[u8; BYTES], &mut [u8; BYTES]) -> Result<(), TransferError>> Dma<BYTES>
    for Driver<F>
{
    fn copy(&mut self, src: &[u8; BYTES], dst: &mut [u8; BYTES]) -> Result<(), TransferError> {
        (self.0)(src, dst)
    }
}
fn checked<T>(slice: &[T]) -> bool {
    contained(
        super::pms::common(),
        super::pms::common_end(),
        slice.as_ptr().addr(),
        size_of_val(slice),
    )
}
pub(crate) fn new(channel: DMA_CH0<'static>, spi: SPI2<'static>) -> Stage<impl Dma<BYTES>> {
    super::require(Resource::Dma);
    let pool = STORAGE.init_with(Pool::new);
    let (rx, tx) = dma_descriptors!(BYTES);
    assert!(checked(rx) && checked(tx));
    let mut engine = Mem2Mem::new(channel, spi)
        .with_descriptors(rx, tx, None)
        .unwrap();
    let driver = Driver(move |src: &[u8; BYTES], dst: &mut [u8; BYTES]| {
        if !checked(src) || !checked(dst) {
            return Err(TransferError::Range);
        }
        let start = now();
        // The transfer never leaves this scope. Its Drop stops both channels
        // before either borrowed buffer is returned to the pool.
        let active = engine
            .start_transfer(dst, src)
            .map_err(|_| TransferError::Start)?;
        while !active.is_done() {
            if now().wrapping_sub(start) >= 1000 {
                return Err(TransferError::Timeout);
            }
        }
        drop(active);
        #[cfg(feature = "dma-lab")]
        {
            dst[BYTES / 2] ^= 1;
        }
        Ok(())
    });
    Stage {
        engine: driver,
        pool,
        completed: 0,
        peak: 0,
    }
}

impl<D: Dma<BYTES>> Stage<D> {
    pub(crate) fn stats(&self) -> (u32, u32) {
        (self.completed, self.peak)
    }
    pub(crate) fn prepare(
        &mut self,
        bytes: &[u8; BYTES],
    ) -> Result<Lease<'static, BYTES>, TransferError> {
        super::require(Resource::Dma);
        let start = now();
        let done = transfer(self.pool, &mut self.engine, bytes)?;
        let elapsed = now().wrapping_sub(start);
        if elapsed >= 1000 {
            return Err(TransferError::Timeout);
        }
        self.completed = self.completed.wrapping_add(1);
        self.peak = self.peak.max(elapsed as u32);
        Ok(done)
    }
}
impl<D> slos_rt::device::Driver for Stage<D> {
    fn resources(&self) -> u32 {
        0b11
    } // GDMA0 and SPI2
    fn start(&mut self) -> Result<(), slos_rt::device::Error> {
        let _tx = self.pool.acquire().ok_or(slos_rt::device::Error::Driver)?;
        let _rx = self.pool.acquire().ok_or(slos_rt::device::Error::Driver)?;
        Ok(())
    }
    fn stop(&mut self) -> Result<(), slos_rt::device::Error> {
        // Transfers are synchronous. Both leases must have returned.
        self.start()
    }
}
