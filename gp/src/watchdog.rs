//! Authorize one feed only after independent evidence from both RT jobs.
pub struct FeedGate {
    last: u64,
    observed: u64,
    progress: [u32; 2],
    tripped: bool,
}

impl FeedGate {
    pub fn new(now: u64) -> Self {
        Self {
            last: now,
            observed: now,
            progress: [0; 2],
            tripped: false,
        }
    }
    /// No feed on stale progress or excessively long gaps, even after a late wake.
    pub fn allow(&mut self, now: u64, live: bool, progress: [u32; 2]) -> bool {
        if !live || now < self.observed || now - self.last >= 100_000 {
            self.tripped = true;
        }
        self.observed = now;
        if self.tripped
            || now - self.last < 20_000
            || self
                .progress
                .iter()
                .zip(progress)
                .any(|(old, new)| *old == new)
        {
            return false;
        }
        self.last = now;
        self.progress = progress;
        true
    }
    pub fn tripped(&self) -> bool {
        self.tripped
    }
}
