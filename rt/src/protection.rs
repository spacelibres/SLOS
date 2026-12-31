//! Board-independent fixed roles. The trusted port derives the role, never the client.
use core::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Supervisor,
    Capture,
    Packet,
    Audit,
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    Console,
    PhyBootstrap,
    Dma,
    Watchdog,
    Adc,
    Stream,
    PacketBank,
    AuditBank,
    AdcDma,
}

impl Role {
    pub const fn permits(self, r: Resource) -> bool {
        use Resource::*;
        matches!(
            (self, r),
            (Self::Supervisor, Console | PhyBootstrap | Watchdog | Dma)
                | (Self::Capture, Adc | AdcDma)
                | (Self::Packet, Stream | PacketBank)
                | (Self::Audit, AuditBank)
        )
    }
}

/// Only terminal faults enter the latch. Recovered retries and explicit
/// noncritical task exits remain part of the scheduler's accounting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Fatal {
    Protection = 1,
    Stack = 2,
    Schedule = 3,
    Panic = 4,
    Authority = 5,
    Progress = 6,
    Execution = 7,
    Dma = 8,
    Integrity = 9,
}

#[derive(Default)]
pub struct FaultLatch(AtomicU32);

impl FaultLatch {
    pub const fn new() -> Self {
        Self(AtomicU32::new(0))
    }
    pub fn raise(&self, fault: Fatal) {
        let _ = self
            .0
            .compare_exchange(0, fault as u32, Ordering::AcqRel, Ordering::Acquire);
    }
    pub fn code(&self) -> u32 {
        self.0.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_owner_per_resource() {
        use Resource::*;
        use Role::*;
        let roles = [Supervisor, Capture, Packet, Audit, Idle];
        for (resource, owner) in [
            (Console, Supervisor),
            (Dma, Supervisor),
            (Watchdog, Supervisor),
            (Adc, Capture),
            (AdcDma, Capture),
            (Stream, Packet),
            (PacketBank, Packet),
            (AuditBank, Audit),
        ] {
            for r in roles {
                assert_eq!(r.permits(resource), r == owner);
            }
        }
        for r in roles {
            assert!(!(r.permits(PacketBank) && r.permits(AuditBank)))
        }
    }
    #[test]
    fn original_fault_survives_escalation() {
        use Fatal::*;
        for first in [
            Protection, Stack, Schedule, Panic, Authority, Progress, Execution, Dma, Integrity,
        ] {
            let f = FaultLatch::new();
            assert_eq!(f.code(), 0);
            f.raise(first);
            f.raise(Progress);
            f.raise(Panic);
            assert_eq!(f.code(), first as u32);
        }
    }
}
