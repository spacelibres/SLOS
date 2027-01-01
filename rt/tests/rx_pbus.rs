use slos_rt::{
    c6_gain_plan::{Bank, Route},
    c6_pbus::*,
};
#[derive(Default)]
struct Mock {
    s: Selectors,
    n: usize,
    fail: usize,
    lost: bool,
}
fn idle() -> Mock {
    Mock {
        s: Selectors {
            aux: 512,
            ..Default::default()
        },
        ..Default::default()
    }
}
impl Stopped for Mock {
    fn snapshot(&mut self) -> Option<Selectors> {
        Some(self.s)
    }
    fn apply(&mut self, expected: Selectors, cmd: Command) -> bool {
        assert_eq!(self.s, expected);
        self.n += 1;
        let w = cmd.pulse(0xa5a40001).unwrap();
        for idle in [0, 2, 3] {
            assert!(cmd.pulse(idle).is_none());
        }
        assert_eq!(w & 0xfffe0003, 0xa5a40003);
        let field = match w >> 2 & 15 {
            0 => &mut self.s.rf,
            1 => &mut self.s.bb,
            _ => panic!(),
        };
        let shift = match w >> 15 & 3 {
            1 => 9,
            2 => 0,
            _ => panic!(),
        };
        let value = w >> 6 & 511;
        if self.n != self.fail || self.lost {
            *field = (*field & !(511 << shift)) | (value << shift);
        }
        self.n != self.fail
    }
}
#[test]
fn stopped_roundtrip_all_primary_codes() {
    for i in 0..80 {
        let row = Bank::Primary.entry(i).unwrap();
        for config in 0..=255 {
            let mut port = idle();
            let session = Session::start(&mut port, i, config).unwrap();
            assert_eq!(port.s, session.selected());
            assert_eq!(port.s.rf, (u32::from(row.rf()) << 9) + u32::from(config));
            assert_eq!(port.s.bb, 393 * 512 + u32::from(row.bb()));
            assert_eq!(port.s.aux, 512);
            let sample = Sample {
                before: port.s,
                after: port.s,
                ..Default::default()
            };
            assert_eq!(sample.candidate(Bank::Primary), Some(i));
            session.finish(&mut port).unwrap();
            assert_eq!(port.s, idle().s);
        }
    }
}
#[test]
fn refusal_and_lost_ack_at_every_operation() {
    for fail in 1..=8 {
        for lost in [false, true] {
            let mut port = Mock {
                fail,
                lost,
                ..idle()
            };
            let result = Session::start(&mut port, 78, 191).and_then(|s| s.finish(&mut port));
            assert_eq!(
                result,
                if fail <= 4 {
                    Err(Fault::Restored)
                } else {
                    Ok(())
                }
            );
            assert_eq!(port.s, idle().s);
            assert!(port.n <= 9);
        }
    }
}
#[test]
fn no_blind_restore() {
    for (i, rf, bb, aux) in [
        (80, 0, 0, 512),
        (50, 0, 0, 0),
        (50, 1, 0, 512),
        (50, 0, 1, 512),
    ] {
        let mut port = Mock {
            s: Selectors { rf, bb, aux },
            ..Default::default()
        };
        assert_eq!(Session::start(&mut port, i, 0).err(), Some(Fault::NotReady));
        assert_eq!(port.n, 0);
    }
    let mut port = idle();
    let s = Session::start(&mut port, 50, 191).unwrap();
    port.s.aux = 0;
    assert_eq!(s.finish(&mut port), Err(Fault::Uncertain));
    assert_eq!(port.n, 4);
}
#[test]
fn range_words_and_sandwich() {
    assert_eq!(
        ranges(),
        [
            0x0c080700, 0x1915140d, 0x1d1d1c1a, 0x2a26251e, 0x3733322b, 0x3b3b3a38
        ]
    );
    let route = Route {
        rf: [0; 2],
        bb: 201328,
    };
    let row = "PBUS 5 0 201328 0 1 201328 0 201852672 0 0 0 0 0";
    let s = Sample::passive(row, 5, route).unwrap();
    assert_eq!(s.stable(), None);
    assert_eq!(s.bound_matches(), 1);
    for invalid in [
        row.replace("5 0", "5 262144"),
        row.replace("0 1 ", "134217728 1 "),
        row.replace("201328", "0"),
        row.replace("PBUS 5", "PBUS 4"),
        format!("{row} 0"),
    ] {
        assert!(Sample::passive(&invalid, 5, route).is_none());
    }
}

#[test]
fn sequencer_layout_is_contiguous_or_unknown() {
    assert_eq!(layout(ranges()), Some([8, 5, 8, 5, 3, 1, 8, 5, 8, 5, 3, 1]));
    for i in 0..12 {
        let mut corrupt = ranges();
        corrupt[i / 2] ^= 1 << (16 * (i % 2));
        assert_eq!(layout(corrupt), None);
    }
    let mut wrap = ranges();
    wrap[0] = 0x0c00ff00;
    assert_eq!(layout(wrap), None);
    let mut reversed = ranges();
    reversed[5] &= 0x00ffffff;
    assert_eq!(layout(reversed), None);
    for (word, port, sub, value) in [
        (0x1713ff, 1, 1, 393),
        (0x4803ff, 4, 2, 1),
        (0x487ff, 0, 1, 67),
    ] {
        assert_eq!(
            Selection::decode(word),
            Some(Selection { port, sub, value })
        );
        assert_eq!(Selection::decode(word ^ 1), None);
        assert_eq!(Selection::decode(word | 1 << 28), None);
    }
    assert_eq!(Selection::decode(0xf50000), None);
    assert_eq!(Selection::decode(0x5801ff), None);
}
#[test]
fn bounded_callbacks_use_their_own_protocol() {
    use slos_rt::c6_queue::reference69;
    // Synthetic PBUS rows inserted into an older receipt for parser testing only.
    let mut input = String::new();
    for line in include_str!("../../verification/v66/reference.txt").lines() {
        let mut fields = line.split_ascii_whitespace();
        match fields.next() {
            Some("INPUT" | "CALL") => {
                let tag = if line.starts_with("INPUT") {
                    "PBUS"
                } else {
                    "RXBUS"
                };
                let i = fields.next().unwrap();
                input.push_str(&format!("{tag} {i} 0 0 0 0 0 0 0 0 0 0 0 0\n"));
            }
            _ => {
                input.push_str(&line.replace("END REF66", "END REF69"));
                input.push('\n');
            }
        }
    }
    let (_, _, _, s) = reference69(&input).unwrap();
    assert_eq!(s.calls().len(), 15);
    for (old, new) in [
        ("PBUS 1 ", "PBUS 0 "),
        ("RXBUS 2 0", "RXBUS 2 262144"),
        ("RXBUS 14 ", "CALL 14 "),
        ("END REF69", "END REF66"),
    ] {
        assert!(reference69(&input.replace(old, new)).is_none());
    }
}

#[test]
fn rf_edge_has_one_destination_and_a_zero_restore() {
    let off = Selectors::default();
    let on = Selectors { rf: 32768, ..off };
    for (edge, start, end, word) in [
        (RfEdge::Enter, off, on, 0x9001),
        (RfEdge::Leave, on, off, 0x8001),
    ] {
        assert_eq!(edge.expected(), end);
        for upper in 0..32768 {
            let bits = upper << 17;
            let v = bits | word;
            assert_eq!(edge.images(bits | 0x1fffd, start), Some([v, v | 2, v]));
        }
        for idle in [0, 2, 3] {
            assert!(edge.images(idle, start).is_none());
        }
        for invalid in [
            end,
            Selectors {
                rf: start.rf | 1,
                ..start
            },
            Selectors { aux: 1, ..start },
            Selectors { bb: 1, ..start },
        ] {
            assert!(edge.images(1, invalid).is_none());
        }
    }
}
