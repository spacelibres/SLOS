use slos_rt::c6_bbadc::*;

const BASE: Snapshot = [0x8371c063, 0x8371c163, 0x7777_ffff];
struct Sim {
    state: Snapshot,
    ack_lost: usize,
    reads: usize,
    miss: usize,
    writes: Vec<(bool, bool)>,
    stuck: bool,
}
impl Sim {
    fn new() -> Self {
        Self {
            state: BASE,
            ack_lost: 0,
            reads: 0,
            miss: 0,
            writes: Vec::new(),
            stuck: false,
        }
    }
}
impl RatePort for Sim {
    fn read(&mut self) -> Option<Snapshot> {
        self.reads += 1;
        (self.reads != self.miss).then_some(self.state)
    }
    fn digital(&mut self, alt: bool) -> bool {
        self.writes.push((false, alt));
        if self.stuck {
            return false;
        }
        self.state[2] = (self.state[2] & !SELECT) | if alt { 0 } else { SELECT };
        self.writes.len() != self.ack_lost
    }
    fn divider(&mut self, alt: bool) -> bool {
        self.writes.push((true, alt));
        if self.stuck {
            return false;
        }
        for v in &mut self.state[..2] {
            *v = (*v & !DIV) | if alt { 8 } else { 0 };
        }
        self.writes.len() != self.ack_lost
    }
}

#[test]
fn stop_on_inconsistent_or_unknown_initial_conditions() {
    for i in 0..=255u32 {
        let s = BASE.map(|v| v & !255 | i);
        assert_eq!(alternate(s).is_some(), i == 99);
    }
    for (field, mask) in [
        (0, LOCK),
        (1, LOCK),
        (0, INPUT_SHORT),
        (1, INPUT_SHORT),
        (1, 1 << 19),
        (2, SELECT),
    ] {
        let mut p = Sim::new();
        p.state[field] ^= mask;
        let saved = p.state;
        assert_eq!(apply(&mut p, saved), Err(Fault::Unrecognized));
        assert!(p.writes.is_empty());
    }
    let mut p = Sim::new();
    p.state[2] ^= 1;
    assert_eq!(apply(&mut p, BASE), Err(Fault::Unrecognized));
    assert!(p.writes.is_empty());
}

#[test]
fn restore_both_fields_in_reverse_order() {
    let mut p = Sim::new();
    let actual = apply(&mut p, BASE).unwrap();
    assert_eq!(actual, [BASE[0] ^ 8, BASE[1] ^ 8, BASE[2] ^ SELECT]);
    assert_eq!(restore(&mut p, BASE), Ok(BASE));
    assert_eq!(
        p.writes,
        [(true, true), (false, true), (false, false), (true, false)]
    );
    assert_eq!(restore(&mut p, BASE), Ok(BASE));
    assert_eq!(p.writes.len(), 4);
}

#[test]
fn timeout_can_follow_a_successful_write() {
    for (ack_lost, miss) in [(1, 0), (2, 0), (0, 2), (0, 3), (1, 2), (2, 3)] {
        let mut p = Sim::new();
        p.ack_lost = ack_lost;
        p.miss = miss;
        assert_eq!(apply(&mut p, BASE), Err(Fault::RolledBack));
        assert_eq!(p.state, BASE);
    }
    let mut p = Sim::new();
    apply(&mut p, BASE).unwrap();
    p.stuck = true;
    assert_eq!(restore(&mut p, BASE), Err(Fault::RecoveryFailed));
    assert_eq!(p.writes.len(), 6);
}

#[test]
fn paired_observations_and_live_selection_must_agree() {
    let alt = alternate(BASE).unwrap();
    let line = |s: [Snapshot; 4]| {
        format!(
            "BBADC 2 {} 250",
            s.as_flattened()
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    let rows = [BASE, alt, alt, BASE];
    let audit = verify(&line(rows), "rate6", 2).unwrap();
    assert!(verify(&line(rows), "bbadc6", 2).is_none());
    for i in 0..4 {
        for j in 0..3 {
            for bit in 0..32 {
                let mut bad = rows;
                bad[i][j] ^= 1 << bit;
                assert_eq!(
                    verify(&line(bad), "rate6", 2).is_some(),
                    j != 2 && (8..15).contains(&bit)
                );
            }
        }
    }
    let line = "ANALOG 10 16384 8206 0 3195071 16384 8206 0 3195071";
    assert!(running(line, 10, &[audit; 2]).is_some());
    assert!(running_mode(line, 10, &[audit; 2], "speed6").is_some());
    assert!(running_mode(line, 10, &[audit; 2], "pace6").is_none());
    let manual = line.replace("8206 0", "8206 201328");
    assert!(running_mode(&manual, 10, &[audit; 2], "pace6").is_some());
    assert!(running_mode(&manual.replace("8206", "12302"), 10, &[audit; 2], "pace6").is_none());
    assert!(running(&line.replace("8206", "12302"), 10, &[audit; 2]).is_none());
}
