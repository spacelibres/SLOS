#[cfg(feature = "capture-lab")]
pub(crate) mod capture;
pub(crate) mod context;
pub(crate) mod dma;
pub(crate) struct BoardClock;
impl slos_rt::hal::Clock for BoardClock {
    fn micros(&self) -> u64 {
        esp_hal::time::Instant::now()
            .duration_since_epoch()
            .as_micros()
    }
}
#[cfg(feature = "dump-lab")]
pub(crate) mod dump;
#[cfg(feature = "phy-lab")]
pub(crate) mod phy;
pub(crate) mod pms;

use crate::stop;
use esp_hal::system::Cpu;
use slos_rt::protection::{Fatal, Resource, Role};

/// CPU 0 never executes an RT job. On CPU 1 the hardware permission
/// readback identifies the active thread. The sample ISR and the fixed
/// capture service below have separate resources.
pub(crate) fn require(r: Resource) {
    let role = if Cpu::current() == Cpu::ProCpu {
        Role::Supervisor
    } else {
        pms::active()
    };
    if !role.permits(r) {
        stop(Fatal::Authority)
    }
}

pub(crate) fn require_adc() {
    if Cpu::current() != Cpu::AppCpu || !Role::Capture.permits(Resource::Adc) {
        stop(Fatal::Authority)
    }
}

#[cfg(feature = "ring-lab")]
pub(crate) enum Progress {
    Feed,
    #[cfg(feature = "delivery-lab")]
    Segment {
        seq: u32,
        total: u32,
        count: u32,
        cut: u32,
    },
    #[cfg(feature = "delivery-lab")]
    End {
        total: u32,
        elapsed: u32,
        valid: bool,
    },
}
