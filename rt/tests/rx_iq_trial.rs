use slos_rt::c6_iq_trial::{CONTROL, Fault, STEP, Session, Snapshot, Stopped, Trial, verify};
#[derive(Default)]
struct Port {
    data: Snapshot,
    writes: Vec<u32>,
    refuse: usize,
    lost: usize,
    attempts: usize,
    disabled: bool,
}
impl Port {
    fn new() -> Self {
        Self {
            data: [2, 0, 0x2624_0c02],
            ..Default::default()
        }
    }
}
impl Stopped for Port {
    fn snapshot(&self) -> Option<Snapshot> {
        (!self.disabled).then_some(self.data)
    }
    fn replace(&mut self, expected: Snapshot, next: Snapshot) -> bool {
        assert_eq!(self.snapshot(), Some(expected));
        assert_eq!(expected[0], next[0]);
        assert_eq!(expected[2], next[2]);
        assert!(matches!(expected[1] ^ next[1], CONTROL | STEP));
        assert_eq!(next[1] & 0x8000_ffff, 0);
        self.attempts += 1;
        if self.attempts == self.refuse {
            return false;
        }
        self.data = next;
        self.writes.push(next[1]);
        self.attempts != self.lost
    }
}
#[test]
fn independent_modes_and_reverse_restore() {
    let mut port = Port::new();
    for (mode, i, trial, expected) in [
        ("iqctrl6", 1, Trial::Baseline, vec![]),
        ("iqctrl6", 2, Trial::Controls, vec![0x60000000, 0]),
        ("iqstep6", 1, Trial::Controls, vec![0x60000000, 0]),
        (
            "iqstep6",
            2,
            Trial::Unit,
            vec![0x60000000, 0x60010000, 0x60000000, 0],
        ),
    ] {
        assert_eq!(Trial::select(mode == "iqstep6", 22 + i), Some(trial));
        let s = Session::start(&mut port, trial).unwrap();
        let [a, b, c] = trial.stages();
        assert_eq!(port.data, c);
        assert_eq!(s.finish(&mut port), Ok([c, b, a]));
        assert_eq!(port.data, a);
        assert_eq!(port.writes, expected);
        port.writes.clear();
    }
    for profile in [0, 22, 25, 255] {
        assert!(Trial::select(true, profile).is_none());
    }
}

#[test]
fn stale_boot_power_loss_or_unrelated_change_stops_writes() {
    for field in 0..3 {
        for bit in 0..32 {
            let mut p = Port::new();
            p.data[field] ^= 1 << bit;
            assert_eq!(
                Session::start(&mut p, Trial::Unit).unwrap_err(),
                Fault::NotReady
            );
            assert_eq!(p.attempts, 0);
        }
    }
    let mut p = Port::new();
    let s = Session::start(&mut p, Trial::Unit).unwrap();
    p.disabled = true;
    assert_eq!(s.finish(&mut p), Err(Fault::RestoreFailed));
    assert_eq!(p.attempts, 2);
    p = Port::new();
    let s = Session::start(&mut p, Trial::Unit).unwrap();
    p.data[1] |= 1;
    assert_eq!(s.finish(&mut p), Err(Fault::RestoreFailed));
    assert_eq!(p.attempts, 2);
}
#[test]
fn refusal_and_lost_acknowledgement_at_every_transition() {
    for step in 1..=4 {
        for lost in [true, false] {
            let mut p = Port::new();
            if lost {
                p.lost = step;
            } else {
                p.refuse = step;
            }
            let result = Session::start(&mut p, Trial::Unit).and_then(|s| s.finish(&mut p));
            if step < 4 {
                assert_eq!(result, Err(Fault::Restored));
            }
            assert_eq!(p.data, [2, 0, 0x2624_0c02]);
            assert!(p.attempts <= 5);
        }
    }
}
#[test]
fn every_receipt_bit_and_all_live_projections_are_checked() {
    for (mode, i, mid, armed) in [
        ("iqctrl6", 1, 0, 0),
        ("iqctrl6", 2, CONTROL, CONTROL),
        ("iqstep6", 1, CONTROL, CONTROL),
        ("iqstep6", 2, CONTROL, CONTROL + STEP),
    ] {
        let mut data: Vec<u32> = [0, mid, armed, armed, mid, 0]
            .into_iter()
            .flat_map(|v| [2, v, 0x2624_0c02])
            .collect();
        data.push(250);
        let encode = |d: &[u32]| {
            format!(
                "RXIQ {i} {}",
                d.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
            )
        };
        let good = verify(&encode(&data), mode, i).unwrap();
        let mut row = [2, 0, 0, armed, 0, 0, 0x2624_0c02, 0, 0];
        assert!(good.live(row));
        for col in [0, 3, 6] {
            row[col] ^= 1;
            assert!(!good.live(row));
            row[col] ^= 1;
        }
        for pos in 0..data.len() {
            for bit in 0..32 {
                data[pos] ^= 1 << bit;
                assert!(verify(&encode(&data), mode, i).is_none());
                data[pos] ^= 1 << bit;
            }
        }
        assert!(verify(&encode(&data), "bbread6", i).is_none());
    }
}
