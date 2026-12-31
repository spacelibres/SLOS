//! Constant-space accounting for detached two-bank reports. Times are
//! microseconds since one RUN. Never concatenate separate epochs.
use super::WORDS;
pub type Row = [u32; 11];

#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Poll = 1,
    Busy = 2,
    Report = 3,
    Boundary = 4,
    Deadline = 5,
    Ownership = 6,
    Cleanup = 7,
}

#[derive(Default)]
pub struct Summary {
    pub segments: u32,
    pub total: u32,
    pub end: u32,
    pub wraps: u32,
    pub gaps: u32,
    pub checks: u32,
    pub min_slack: u32,
    pub min_at: u32,
    pub peak: u32,
    pub peak_at: u32,
    pub min_interval: u32,
    pub max_interval: u32,
    pub first: Option<(Failure, u32)>,
    pub witness: Row,
}

#[derive(Default)]
pub struct Epoch<const EXTENDED: bool> {
    result: Summary,
    cut: u32,
    last_finish: u32,
}

pub type Audit = Epoch<false>;
pub type Extended = Epoch<true>;
impl<const EXTENDED: bool> Epoch<EXTENDED> {
    pub const LIMIT: u32 = if EXTENDED {
        slos_ipc::delivery::RATE_SEGMENTS
    } else {
        4096
    };
    const MAX_US: u32 = if EXTENDED { 14_000_000 } else { 4_000_000 };
    pub fn summary(&self) -> &Summary {
        &self.result
    }

    pub fn fail(&mut self, cause: Failure, segment: u32) {
        self.result.first.get_or_insert((cause, segment));
    }

    /// Check before allowing a new reservation. A failed bank is never
    /// placed back into hardware until a full stop, drain and scrub.
    pub fn validate(&self, row: &Row, base: u32) -> Result<(), Failure> {
        let &[
            id,
            bank,
            start,
            end,
            count,
            flags,
            begin,
            work,
            free,
            cut,
            poll,
        ] = row;
        if self.result.segments >= Self::LIMIT
            || base.checked_add(self.result.segments) != Some(id)
            || bank != self.result.segments % 2
            || flags != 3
        {
            return Err(Failure::Report);
        }
        if start != self.result.end
            || end >= WORDS
            || !(9600..=11000).contains(&count)
            || (start + count) % WORDS != end
        {
            return Err(Failure::Boundary);
        }
        if !(self.cut + 580..=self.cut + 800).contains(&poll)
            || !(poll..=poll + 12).contains(&cut)
            || count.abs_diff(16 * (cut - self.cut)) > 128
            || begin < cut
            || begin < self.last_finish
            || begin > Self::MAX_US
            || !(1..=50_000).contains(&work)
            || !(begin + work..=Self::MAX_US).contains(&free)
        {
            return Err(Failure::Report);
        }
        Ok(())
    }

    /// In the witness, the threshold field is replaced by the NEXT poll,
    /// so that the host can recompute the tightest release or the overrun.
    pub fn record(&mut self, mut row: Row, base: u32, deadline: Option<u32>) {
        let seq = self.result.segments + 1;
        if let Err(reason) = self.validate(&row, base) {
            if reason == Failure::Boundary {
                self.result.gaps += 1;
            }
            self.fail(reason, seq);
            return;
        }
        self.result.segments = seq;
        self.result.total += row[4];
        self.result.wraps += u32::from(row[3] < row[2]);
        self.result.end = row[3];
        self.last_finish = row[6] + row[7];
        let interval = row[9] - self.cut;
        self.cut = row[9];
        if seq == 1 || interval < self.result.min_interval {
            self.result.min_interval = interval;
        }
        self.result.max_interval = self.result.max_interval.max(interval);
        if row[7] > self.result.peak {
            self.result.peak = row[7];
            self.result.peak_at = seq;
        }
        if let Some(poll) = deadline {
            self.result.checks += 1;
            if !(row[9] + 580..=row[9] + 800).contains(&poll) {
                self.fail(Failure::Poll, seq);
            }
            let slack = poll.saturating_sub(row[8]);
            if self.result.checks == 1 || slack < self.result.min_slack {
                self.result.min_slack = slack;
                self.result.min_at = seq;
                row[10] = poll;
                self.result.witness = row;
            }
            if slack == 0 {
                self.fail(Failure::Deadline, seq)
            }
        }
    }

    pub fn checkpoint(&self) -> bool {
        self.result.first.is_none()
            && self.result.segments > 0
            && self.result.segments < Self::LIMIT
            && self.result.segments.is_multiple_of(512)
            && self.result.checks == self.result.segments
    }
}
