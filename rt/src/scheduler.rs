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
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Configuration,
    Clock,
    Overflow,
    Critical,
    NoTask,
    Deadline,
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
}

pub struct Scheduler<const N: usize> {
    jobs: [Job; N],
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
            }),
            active: None,
            last: 0,
            failed: None,
        })
    }

    pub fn select(&mut self, tick: u64, action: Action) -> Result<Selection, Failure> {
        if let Some(f) = self.failed {
            return Err(f);
        }
        let result = self.dispatch(tick, action);
        if let Err(f) = result {
            self.failed = Some(f)
        }
        result
    }

    fn dispatch(&mut self, tick: u64, action: Action) -> Result<Selection, Failure> {
        if tick < self.last {
            return Err(Failure::Clock);
        }
        self.last = tick;
        if action != Action::Tick {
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
            if job.state == State::Ready && job.spec.priority > priority {
                best = Some(i);
                priority = job.spec.priority;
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
