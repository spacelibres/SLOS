use slos_rt::{hal::*, pool::Pool};
use std::cell::Cell;

struct SimClock(Cell<u64>);
impl Clock for SimClock {
    fn micros(&self) -> u64 {
        let t = self.0.get();
        self.0.set(t + 1);
        t
    }
}
struct Sample(Option<u16>);
impl Adc12 for Sample {
    fn try_read(&mut self) -> Option<u16> {
        self.0
    }
}
#[test]
fn adc_limits_and_clock_errors() {
    for (initial, v, want) in [
        (99, Some(20), None),
        (100, Some(4095), Some(4095)),
        (100, Some(4096), None),
        (100, None, None),
        (103, Some(0), None),
    ] {
        assert_eq!(
            acquire(&SimClock(Cell::new(initial)), &mut Sample(v), 100, 4),
            want
        )
    }
    assert_eq!(
        acquire(&SimClock(Cell::new(0)), &mut Sample(Some(0)), u64::MAX, 1),
        None
    );
}
#[test]
fn exact_window_or_reject() {
    for a in 0..100usize {
        for n in 0..80 {
            assert_eq!(
                contained(16, 64, a, n),
                a >= 16 && a + n <= 64 && n != 0 && a % 4 == 0 && n % 4 == 0
            );
        }
    }
    assert!(!contained(0, usize::MAX, usize::MAX - 3, 8));
}
#[test]
fn lease_is_exclusive_and_cleared() {
    let p = Pool::<2, 168>::new();
    let mut first = p.acquire().unwrap();
    first.bytes_mut().fill(42);
    let mut other = p.acquire().unwrap();
    assert!(p.acquire().is_none());
    assert_eq!(first.bytes().as_ptr().addr() % 16, 0);
    assert_eq!(other.bytes().as_ptr().addr() % 16, 0);
    other.bytes_mut().fill(13);
    assert_eq!(first.bytes(), &[42; 168]);
    drop(first);
    assert_eq!(p.acquire().unwrap().bytes(), &[0; 168]);
    assert_eq!(other.bytes(), &[13; 168]);
}

struct Fake(Result<usize, TransferError>);
impl Dma<168> for Fake {
    fn copy(&mut self, tx: &[u8; 168], rx: &mut [u8; 168]) -> Result<(), TransferError> {
        assert_ne!(tx.as_ptr(), rx.as_ptr());
        let n = self.0?;
        rx[..n].copy_from_slice(&tx[..n]);
        Ok(())
    }
}
#[test]
fn every_short_transfer_is_rejected_and_leases_recovered() {
    let p = Pool::<2, 168>::new();
    for n in 0..168 {
        assert!(matches!(
            transfer(&p, &mut Fake(Ok(n)), &[0; 168]),
            Err(TransferError::Corrupt)
        ));
    }
    for fault in [
        TransferError::Range,
        TransferError::Start,
        TransferError::Timeout,
    ] {
        assert!(matches!(transfer(&p,&mut Fake(Err(fault)),&[0;168]),Err(e) if e==fault));
    }
    let lease = transfer(&p, &mut Fake(Ok(168)), &[43; 168]).unwrap();
    assert_eq!(lease.bytes(), &[43; 168]);
    assert!(matches!(
        transfer(&p, &mut Fake(Ok(168)), &[44; 168]),
        Err(TransferError::Exhausted)
    ));
    drop(lease);
    assert!(transfer(&p, &mut Fake(Ok(168)), &[45; 168]).is_ok());
}
