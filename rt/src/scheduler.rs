//! Static, single-CPU fixed priority policy. The board owns registers and stacks.
//! Tick numbers are monotonic, deadlines are implicit, releases coalesce.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub priority: u8,
    pub period: u32,
    pub restart_delay: u32,
    pub restarts: u8,
    pub critical: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Tick,
    Complete,
    Fault,
    /// Compatibility operation on lock zero.
    Lock,
    /// Release with direct handoff to the highest priority waiter.
    Unlock,
    Acquire {
        lock: usize,
        timeout: u32,
    },
    Release(usize),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Configuration,
    Clock,
    Overflow,
    Critical,
    NoTask,
    Deadline,
    LockProtocol,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    /// None is the board's idle thread.
    pub task: Option<usize>,
    /// Discard the old context before returning to this task.
    pub restart: bool,
    pub preempted: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Waiting,
    Ready,
    Quarantined,
    Disabled,
}
#[derive(Clone, Copy)]
struct Job {
    spec: Spec,
    next: u64,
    state: State,
    reset: bool,
    wait: Option<Wait>,
    result: LockResult,
}

/// Read-only task metadata. Indices name static slots for this scheduler's lifetime.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Task {
    pub base: u8,
    pub effective: u8,
    pub blocked: bool,
    pub owns_mutex: bool,
    pub result: LockResult,
}

pub const LOCKS: usize = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockResult {
    None,
    Granted(usize),
    Waiting(usize),
    TimedOut(usize),
    Deadlock(usize),
    Released(usize),
}
#[derive(Clone, Copy, Debug)]
struct Wait {
    lock: usize,
    deadline: Option<u64>,
}
pub struct Scheduler<const N: usize> {
    jobs: [Job; N],
    owners: [Option<usize>; LOCKS],
    active: Option<usize>,
    last: u64,
    failed: Option<Failure>,
}
impl<const N: usize> Scheduler<N> {
    pub fn new(spec: [Spec; N]) -> Result<Self, Failure> {
        if N == 0
            || spec.iter().enumerate().any(|(i, x)| {
                x.period == 0
                    || x.priority == 0
                    || (x.restarts != 0 && (x.restart_delay == 0 || x.critical))
                    || spec[..i].iter().any(|y| y.priority == x.priority)
            })
        {
            return Err(Failure::Configuration);
        }
        Ok(Self {
            jobs: spec.map(|s| Job {
                spec: s,
                next: 1,
                state: State::Waiting,
                reset: false,
                wait: None,
                result: LockResult::None,
            }),
            owners: [None; LOCKS],
            active: None,
            last: 0,
            failed: None,
        })
    }

    fn ranks(&self) -> [u8; N] {
        let mut ranks = core::array::from_fn(|i| self.jobs[i].spec.priority);
        for _ in 0..N {
            let mut changed = false;
            for (i, j) in self.jobs.iter().enumerate() {
                if let Some(w) = j.wait {
                    let owner = self.owners[w.lock].expect("held while waiting");
                    if ranks[owner] < ranks[i] {
                        ranks[owner] = ranks[i];
                        changed = true
                    }
                }
            }
            if !changed {
                break;
            }
        }
        ranks
    }

    pub fn task(&self, i: usize) -> Option<Task> {
        let job = self.jobs.get(i)?;
        Some(Task {
            base: job.spec.priority,
            effective: self.ranks()[i],
            blocked: job.wait.is_some(),
            owns_mutex: self.owners.contains(&Some(i)),
            result: job.result,
        })
    }
    pub fn owner(&self, lock: usize) -> Option<usize> {
        self.owners.get(lock).copied().flatten()
    }
    fn acquire(&mut self, lock: usize, deadline: Option<u64>) -> Result<(), Failure> {
        let current = self.active.ok_or(Failure::NoTask)?;
        let owner = *self.owners.get(lock).ok_or(Failure::LockProtocol)?;
        if owner == Some(current) {
            return Err(Failure::LockProtocol);
        }
        if owner.is_none() {
            self.owners[lock] = Some(current);
            self.jobs[current].result = LockResult::Granted(lock);
        } else if deadline == Some(self.last) {
            self.jobs[current].result = LockResult::TimedOut(lock)
        } else {
            let mut cursor = owner;
            for _ in 0..N {
                let Some(o) = cursor else { break };
                if o == current {
                    self.jobs[current].result = LockResult::Deadlock(lock);
                    return Ok(());
                }
                cursor = self.jobs[o].wait.and_then(|w| self.owners[w.lock]);
            }
            self.jobs[current].wait = Some(Wait { lock, deadline });
            self.jobs[current].result = LockResult::Waiting(lock)
        }
        Ok(())
    }
    fn release(&mut self, lock: usize) -> Result<(), Failure> {
        let current = self.active.ok_or(Failure::NoTask)?;
        if self.owner(lock) != Some(current) {
            return Err(Failure::LockProtocol);
        }
        let ranks = self.ranks();
        let next = (0..N)
            .filter(|&i| self.jobs[i].wait.is_some_and(|w| w.lock == lock))
            .max_by_key(|&i| ranks[i]);
        self.owners[lock] = next;
        self.jobs[current].result = LockResult::Released(lock);
        if let Some(i) = next {
            self.jobs[i].wait = None;
            self.jobs[i].result = LockResult::Granted(lock)
        }
        Ok(())
    }

    pub fn select(&mut self, tick: u64, action: Action) -> Result<Selection, Failure> {
        if let Some(f) = self.failed {
            return Err(f);
        }
        self.select_wake(tick, action, None)
    }

    pub fn select_wake(
        &mut self,
        tick: u64,
        action: Action,
        wake: Option<usize>,
    ) -> Result<Selection, Failure> {
        if let Some(f) = self.failed {
            return Err(f);
        }
        let result = self.dispatch(tick, action, wake);
        if let Err(f) = result {
            self.failed = Some(f)
        }
        result
    }

    fn dispatch(
        &mut self,
        tick: u64,
        action: Action,
        wake: Option<usize>,
    ) -> Result<Selection, Failure> {
        if tick < self.last {
            return Err(Failure::Clock);
        }
        self.last = tick;
        for j in &mut self.jobs {
            if let Some(w) = j.wait
                && w.deadline.is_some_and(|until| tick >= until)
            {
                j.wait = None;
                j.result = LockResult::TimedOut(w.lock)
            }
        }
        match action {
            Action::Tick => {}
            Action::Lock => self.acquire(0, None)?,
            Action::Unlock => self.release(0)?,
            Action::Acquire { lock, timeout } => self.acquire(
                lock,
                Some(tick.checked_add(timeout.into()).ok_or(Failure::Overflow)?),
            )?,
            Action::Release(lock) => self.release(lock)?,
            Action::Fault | Action::Complete => {
                if self.active.is_some() && self.owners.contains(&self.active) {
                    return Err(Failure::LockProtocol);
                }
                let job = &mut self.jobs[self.active.ok_or(Failure::NoTask)?];
                if action == Action::Fault {
                    if job.spec.critical {
                        return Err(Failure::Critical);
                    }
                    if job.spec.restarts == 0 {
                        job.state = State::Disabled
                    } else {
                        job.spec.restarts -= 1;
                        job.state = State::Quarantined;
                        job.next = tick
                            .checked_add(job.spec.restart_delay.into())
                            .ok_or(Failure::Overflow)?;
                        job.reset = true;
                    }
                } else {
                    job.state = State::Waiting
                }
            }
        }
        if let Some(i) = wake {
            let target = self.jobs.get_mut(i).ok_or(Failure::NoTask)?;
            // Additional wakes may only release a waiting noncritical task.
            if !target.spec.critical && target.state == State::Waiting {
                target.state = State::Ready
            }
        }
        let ranks = self.ranks();
        let mut best = None;
        let mut priority = 0;
        for (i, job) in self.jobs.iter_mut().enumerate() {
            if job.state == State::Disabled {
                continue;
            }
            if tick >= job.next {
                let p = u64::from(job.spec.period);
                let late = tick - job.next;
                if job.spec.critical && (job.state == State::Ready || late >= p) {
                    return Err(Failure::Deadline);
                }
                job.next = tick.checked_add(p - late % p).ok_or(Failure::Overflow)?;
                job.state = State::Ready;
            }
            let rank = ranks[i];
            if job.state == State::Ready && job.wait.is_none() && rank > priority {
                best = Some(i);
                priority = rank;
            }
        }
        let preempted = action == Action::Tick && self.active.is_some() && self.active != best;
        self.active = best;
        let restart = best.is_some_and(|i| core::mem::take(&mut self.jobs[i].reset));
        Ok(Selection {
            task: best,
            restart,
            preempted,
        })
    }
}
