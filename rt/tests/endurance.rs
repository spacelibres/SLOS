use slos_rt::ring::audit::{Audit, Failure, Row};

fn sample(i: u32) -> Row {
    let cut = (i + 1) * 640;
    [
        1001 + i,
        i % 2,
        i * 10240 % 16384,
        (i + 1) * 10240 % 16384,
        10240,
        3,
        cut + 5,
        430,
        cut + 440,
        cut,
        cut - 1,
    ]
}
#[test]
fn one_epoch_and_seven_qualified_checkpoints() {
    let mut audit = Audit::default();
    assert!(!audit.checkpoint());
    let mut strokes = 0;
    for i in 0..4096 {
        let row = sample(i);
        let deadline = (i != 4095).then_some(row[9] + 639);
        audit.record(row, 1001, deadline);
        assert_eq!(audit.checkpoint(), (i + 1) % 512 == 0 && i != 4095);
        strokes += u32::from(audit.checkpoint());
    }
    let s = audit.summary();
    assert_eq!(
        (s.segments, s.checks, s.total, s.wraps, s.end, strokes),
        (4096, 4095, 41943040, 2560, 0, 7)
    );
    assert_eq!((s.min_slack, s.min_at, s.peak, s.peak_at), (199, 1, 430, 1));
    assert_eq!(s.first, None);
    assert_eq!(audit.validate(&sample(4096), 1001), Err(Failure::Report));
    assert!(core::mem::size_of::<Audit>() <= 128);
}

#[test]
fn retain_first_overrun_even_if_drain_fails() {
    let mut audit = Audit::default();
    for i in 0..32 {
        let row = sample(i);
        audit.record(row, 1001, Some(row[9] + 639));
    }
    let mut row = sample(32);
    row[7] = 685;
    row[8] = row[9] + 700;
    audit.fail(Failure::Busy, 33);
    audit.record(row, 1001, Some(row[9] + 639));
    audit.fail(Failure::Cleanup, 34);
    let s = audit.summary();
    assert_eq!(s.first, Some((Failure::Busy, 33)));
    assert_eq!((s.min_slack, s.min_at, s.peak, s.peak_at), (0, 33, 685, 33));
    assert_eq!(s.witness[10], row[9] + 639);
    assert!(!audit.checkpoint());
}

#[test]
fn exact_deadline_is_late_and_one_microsecond_early_is_accepted() {
    for (remaining, expected) in [(1, None), (0, Some((Failure::Deadline, 1)))] {
        let mut audit = Audit::default();
        let mut row = sample(0);
        let deadline = row[9] + 639;
        row[8] = deadline - remaining;
        audit.record(row, 1001, Some(deadline));
        assert_eq!(audit.summary().first, expected);
        assert_eq!(audit.summary().min_slack, remaining);
    }
}
#[test]
fn bad_progress_cannot_authorize_watchdog() {
    for column in 0..11 {
        let mut audit = Audit::default();
        for i in 0..511 {
            let row = sample(i);
            audit.record(row, 1001, Some(row[9] + 639));
        }
        let mut bad = sample(511);
        bad[column] = u32::MAX;
        audit.record(bad, 1001, Some(u32::MAX));
        assert_eq!(audit.summary().segments, 511);
        assert_eq!(audit.summary().first.unwrap().1, 512);
        let row = sample(511);
        audit.record(row, 1001, Some(row[9] + 639));
        assert!(!audit.checkpoint());
        assert_eq!(audit.summary().first.unwrap().1, 512);
    }
}

#[test]
fn broken_chain_is_not_counted_and_new_epoch_is_independent() {
    let mut audit = Audit::default();
    audit.record(sample(0), 1001, Some(1279));
    let mut bad = sample(1);
    bad[2] += 1;
    bad[3] += 1;
    audit.record(bad, 1001, Some(1919));
    assert_eq!((audit.summary().segments, audit.summary().gaps), (1, 1));
    assert_eq!(audit.summary().first, Some((Failure::Boundary, 2)));
    let mut fresh = Audit::default();
    let mut first = sample(0);
    first[0] = 30001;
    fresh.record(first, 30001, None);
    assert_eq!(
        (fresh.summary().first, fresh.summary().total),
        (None, 10240)
    );
}

#[test]
fn extended_epoch_keeps_the_same_watchdog_cadence() {
    use slos_rt::ring::audit::Extended;
    let mut audit = Extended::default();
    let mut feeds = 0;
    for i in 0..Extended::LIMIT {
        let r = sample(i);
        audit.record(r, 1001, (i + 1 < Extended::LIMIT).then_some(r[9] + 639));
        feeds += u32::from(audit.checkpoint());
    }
    let s = audit.summary();
    assert_eq!(
        (s.total, s.segments, s.checks, s.first, feeds),
        (167772160, 16384, 16383, None, 31)
    );
    assert!(audit.validate(&sample(16384), 1001).is_err());
    assert_eq!(
        core::mem::size_of::<Extended>(),
        core::mem::size_of::<Audit>()
    );
}
#[test]
fn extended_progress_cannot_hide_a_fault_after_four_seconds() {
    use slos_rt::ring::audit::Extended;
    let mut audit = Extended::default();
    for i in 0..8192 {
        let mut r = sample(i);
        if i == 8000 {
            r[4] = 0;
        }
        audit.record(r, 1001, Some(r[9] + 639));
        if i >= 8000 {
            assert!(!audit.checkpoint());
        }
    }
    assert_eq!(audit.summary().first, Some((Failure::Boundary, 8001)));
}
