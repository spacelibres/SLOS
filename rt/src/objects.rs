//! Single-executor, nonblocking kernel objects. Sharing requires external
//! serialization. No object may hold a critical section across a context yield.
#[derive(Default)]
pub struct Events(u32);
impl Events {
    pub const fn new() -> Self {
        Self(0)
    }
    pub fn post(&mut self, mask: u32) {
        self.0 |= mask
    }
    pub fn take(&mut self, mask: u32) -> u32 {
        let ready = self.0 & mask;
        self.0 &= !ready;
        ready
    }
    pub fn pending(&self) -> u32 {
        self.0
    }
}

pub struct Semaphore<const LIMIT: usize>(usize);
impl<const LIMIT: usize> Semaphore<LIMIT> {
    pub const fn new(initial: usize) -> Self {
        assert!(LIMIT > 0 && initial <= LIMIT);
        Self(initial)
    }
    pub fn available(&self) -> usize {
        self.0
    }
    pub fn try_take(&mut self) -> bool {
        if self.0 == 0 {
            return false;
        }
        self.0 -= 1;
        true
    }
    pub fn try_give(&mut self) -> bool {
        if self.0 == LIMIT {
            return false;
        }
        self.0 += 1;
        true
    }
}

/// FIFO with conserved free slots and a level-triggered readable event.
/// On overflow ownership of the unsent value stays with the producer.
pub struct Queue<T, const N: usize> {
    slots: [Option<T>; N],
    free: Semaphore<N>,
    events: Events,
    head: usize,
    tail: usize,
}
impl<T, const N: usize> Default for Queue<T, N> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T, const N: usize> Queue<T, N> {
    const READABLE: u32 = 1;
    pub const fn new() -> Self {
        Self {
            slots: [const { None }; N],
            free: Semaphore::new(N),
            events: Events::new(),
            head: 0,
            tail: 0,
        }
    }
    pub fn available(&self) -> usize {
        self.free.available()
    }
    pub fn readable(&self) -> bool {
        self.events.pending() & Self::READABLE != 0
    }
    pub fn send(&mut self, value: T) -> Result<(), T> {
        if !self.free.try_take() {
            return Err(value);
        }
        self.slots[self.tail] = Some(value);
        self.tail = (self.tail + 1) % N;
        self.events.post(Self::READABLE);
        Ok(())
    }
    pub fn receive(&mut self) -> Option<T> {
        if self.events.take(Self::READABLE) == 0 {
            return None;
        }
        let v = self.slots[self.head].take().expect("readable queue");
        self.head = (self.head + 1) % N;
        assert!(self.free.try_give());
        if self.available() < N {
            self.events.post(Self::READABLE)
        }
        Some(v)
    }
}
