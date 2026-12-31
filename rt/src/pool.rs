//! Fixed storage, no heap. Each allocation scans at most N slots.
//! Interior borrowing is local to one executor. A lost lease costs capacity,
//! never a duplicate mutable reference.
use core::cell::{RefCell, RefMut};

#[repr(align(16))]
struct Aligned<const B: usize>([u8; B]);

pub struct Pool<const N: usize, const B: usize>([RefCell<Aligned<B>>; N]);

/// Exclusive, move-only block. Drop clears data before returning the slot.
/// ```compile_fail
/// use slos_rt::pool::Pool;
/// let pool=Pool::<2,16>::new();
/// let block=pool.acquire().unwrap();
/// let moved=block;
/// let _=block.bytes();
/// ```
pub struct Lease<'a, const B: usize>(RefMut<'a, Aligned<B>>);
impl<const N: usize, const B: usize> Default for Pool<N, B> {
    fn default() -> Self {
        Self::new()
    }
}
impl<const N: usize, const B: usize> Pool<N, B> {
    pub const fn new() -> Self {
        assert!(N > 0 && B > 0);
        Self([const { RefCell::new(Aligned([0; B])) }; N])
    }
    pub fn acquire(&self) -> Option<Lease<'_, B>> {
        self.0
            .iter()
            .find_map(|slot| slot.try_borrow_mut().ok().map(Lease))
    }
}
impl<const B: usize> Lease<'_, B> {
    pub fn bytes(&self) -> &[u8; B] {
        &self.0.0
    }
    pub fn bytes_mut(&mut self) -> &mut [u8; B] {
        &mut self.0.0
    }
}
impl<const B: usize> Drop for Lease<'_, B> {
    fn drop(&mut self) {
        self.0.0.fill(0)
    }
}
