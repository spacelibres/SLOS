//! Fixed-capacity driver table. IDs are local to one table. Resources are
//! reserved before invoking a driver and stay quarantined on failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Full,
    Invalid,
    Busy,
    Driver,
    Exhausted,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Registered,
    Active,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id {
    index: usize,
    generation: u64,
}
pub trait Driver {
    /// Platform-defined, immutable nonzero bit set.
    fn resources(&self) -> u32;
    fn start(&mut self) -> Result<(), Error>;
    /// Must also quiesce partially started hardware.
    fn stop(&mut self) -> Result<(), Error>;
}
struct Entry<D> {
    id: Id,
    mask: u32,
    state: State,
    driver: D,
}
pub struct Registry<D, const N: usize> {
    entries: [Option<Entry<D>>; N],
    reserved: u32,
    generation: u64,
}
impl<D: Driver, const N: usize> Default for Registry<D, N> {
    fn default() -> Self {
        Self::new()
    }
}
impl<D: Driver, const N: usize> Registry<D, N> {
    pub const fn new() -> Self {
        Self {
            entries: [const { None }; N],
            reserved: 0,
            generation: 0,
        }
    }
    pub fn register(&mut self, driver: D) -> Result<Id, (Error, D)> {
        let mask = driver.resources();
        if mask == 0 {
            return Err((Error::Invalid, driver));
        }
        let Some(index) = self.entries.iter().position(Option::is_none) else {
            return Err((Error::Full, driver));
        };
        let Some(generation) = self.generation.checked_add(1) else {
            return Err((Error::Exhausted, driver));
        };
        self.generation = generation;
        let id = Id { index, generation };
        self.entries[index] = Some(Entry {
            id,
            mask,
            state: State::Registered,
            driver,
        });
        Ok(id)
    }
    pub fn state(&self, id: Id) -> Result<State, Error> {
        self.entries
            .get(id.index)
            .and_then(Option::as_ref)
            .filter(|e| e.id == id)
            .map(|e| e.state)
            .ok_or(Error::Invalid)
    }
    pub fn start(&mut self, id: Id) -> Result<(), Error> {
        if self.state(id)? != State::Registered {
            return Err(Error::Busy);
        }
        let e = self.entries[id.index].as_mut().unwrap();
        if e.mask & self.reserved != 0 {
            return Err(Error::Busy);
        }
        self.reserved |= e.mask;
        e.state = State::Failed;
        e.driver.start()?;
        e.state = State::Active;
        Ok(())
    }
    pub fn active(&mut self, id: Id) -> Result<&mut D, Error> {
        if self.state(id)? != State::Active {
            return Err(Error::Busy);
        }
        Ok(&mut self.entries[id.index].as_mut().unwrap().driver)
    }
    pub fn stop(&mut self, id: Id) -> Result<(), Error> {
        if self.state(id)? == State::Registered {
            return Err(Error::Invalid);
        }
        let e = self.entries[id.index].as_mut().unwrap();
        e.state = State::Failed;
        e.driver.stop()?;
        self.reserved &= !e.mask;
        e.state = State::Registered;
        Ok(())
    }
    pub fn remove(&mut self, id: Id) -> Result<D, Error> {
        if self.state(id)? != State::Registered {
            return Err(Error::Busy);
        }
        Ok(self.entries[id.index].take().unwrap().driver)
    }
}
