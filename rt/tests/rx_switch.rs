use slos_rt::{
    c6_pbus::Selectors,
    c6_rx_switch::{Error, Lease, Outcome, Port, Profile, Step},
};

#[derive(Default)]
struct Mock {
    s: Selectors,
    commands: Vec<(u32, u32, u32)>,
    attempt: usize,
    fail: usize,
    stale: bool,
    no_ack: bool,
    blocked: bool,
}
impl Port for Mock {
    fn read(&mut self) -> Option<Selectors> {
        Some(self.s)
    }
    fn pulse(&mut self, step: Step) -> Outcome {
        self.attempt += 1;
        if self.blocked || (self.attempt == self.fail && !self.no_ack) {
            return Outcome::Rejected;
        }
        let original = 0xc351_ffff & !2;
        let Some([a, b, c]) = step.images(original, self.s, self.s) else {
            return Outcome::Rejected;
        };
        assert_eq!(a, c);
        assert_eq!(a | 2, b);
        assert_eq!(a & 3, 1);
        assert_eq!(original >> 17, a >> 17);
        for gate in [0, 2, 3] {
            assert!(step.images(gate, self.s, self.s).is_none());
        }
        let mut different = self.s;
        different.aux ^= 1;
        assert!(step.images(1, self.s, different).is_none());
        let cmd = (b >> 2 & 15, b >> 15 & 3, b >> 6 & 511);
        self.commands.push(cmd);
        if self.attempt == self.fail && self.stale {
            return Outcome::Uncertain;
        }
        match cmd {
            (0, 1, v @ (0 | 64)) => self.s.rf = (self.s.rf & 511) | (v << 9),
            (0, 2, v @ (0 | 191)) => self.s.rf = (self.s.rf & !511) | v,
            (4, 2, v @ (0 | 1)) => self.s.aux = v << 9,
            _ => panic!("unexpected port or data"),
        }
        if self.attempt == self.fail {
            Outcome::Uncertain
        } else {
            Outcome::Applied
        }
    }
}

#[test]
fn only_receive_slots_and_rf_off_first() {
    for (plan, rf, aux, count) in [
        (Profile::Base, 32768, 0, 1),
        (Profile::Auxiliary, 32768, 512, 2),
        (Profile::Configured, 32959, 512, 3),
    ] {
        let mut bus = Mock::default();
        let live = Lease::enter(&mut bus, plan).unwrap();
        assert_eq!(bus.s, Selectors { rf, bb: 0, aux });
        live.release(&mut bus).unwrap();
        assert_eq!(bus.s, Selectors::default());
        assert_eq!(bus.commands.len(), count * 2);
        assert_eq!(bus.commands[count], (0, 1, 0));
        if count == 3 {
            assert_eq!(
                bus.commands,
                [
                    (4, 2, 1),
                    (0, 1, 64),
                    (0, 2, 191),
                    (0, 1, 0),
                    (0, 2, 0),
                    (4, 2, 0)
                ]
            );
        }
    }
}
#[test]
fn ack_loss_and_write_refusal() {
    for fail in 1..=6 {
        for (no_ack, stale) in [(false, false), (true, true), (true, false)] {
            let mut bus = Mock {
                fail,
                no_ack,
                stale,
                ..Default::default()
            };
            let status = Lease::enter(&mut bus, Profile::Configured)
                .and_then(|lease| lease.release(&mut bus));
            let expected = match fail {
                1 if !no_ack => Err(Error::Refused),
                1..=3 => Err(Error::Restored),
                _ => Ok(()),
            };
            assert_eq!(status, expected);
            assert_eq!(bus.s, Selectors::default());
            assert!(bus.attempt <= 7);
        }
    }
}
#[test]
fn never_claim_unknown_selections_or_loop_on_refusal() {
    for (rf, bb, aux) in [
        (0, 1, 0),
        (0, 0, 512),
        (32768, 0, 0),
        (0, 0, 1 << 18),
        (191, 0, 0),
        (128 << 9, 0, 0),
    ] {
        let mut bus = Mock {
            s: Selectors { rf, bb, aux },
            ..Default::default()
        };
        assert_eq!(
            Lease::enter(&mut bus, Profile::Configured).err(),
            Some(Error::Refused)
        );
        assert_eq!(bus.attempt, 1);
        assert!(bus.commands.is_empty());
    }
    for drift in [true, false] {
        let mut bus = Mock::default();
        let lease = Lease::enter(&mut bus, Profile::Configured).unwrap();
        if drift {
            bus.s.aux |= 1;
        } else {
            bus.blocked = true;
        }
        assert_eq!(lease.release(&mut bus), Err(Error::Uncertain));
        assert_eq!(bus.attempt, if drift { 3 } else { 5 });
        assert_eq!(bus.commands.len(), 3);
    }
}
