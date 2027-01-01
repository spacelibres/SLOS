use slos_rt::c6_synth::sdm::{Error, Port, Step, change, parse};
#[derive(Default)]
struct Device {
    bytes: [u8; 2],
    commands: Vec<(u8, u8)>,
    reads: usize,
    reject: usize,
    lost: usize,
    missing: usize,
    drift: usize,
    offline: bool,
}
impl Device {
    fn start(restore: bool) -> Self {
        Self {
            bytes: [91, if restore { 157 } else { 221 }],
            ..Self::default()
        }
    }
}
impl Port for Device {
    fn sample(&mut self) -> Option<u32> {
        self.reads += 1;
        if self.reads == self.missing || self.offline {
            return None;
        }
        if self.reads == self.drift {
            self.bytes[0] = 0x59;
        }
        Some(u32::from_be_bytes([
            self.bytes[0],
            self.bytes[1],
            3,
            self.reads as u8,
        ]))
    }
    fn issue(&mut self, step: Step) -> bool {
        let (reg, value) = step.command(self.bytes).unwrap();
        for changed in [
            [self.bytes[0] ^ 1, self.bytes[1]],
            [self.bytes[0], self.bytes[1] ^ 1],
        ] {
            assert!(step.command(changed).is_none());
        }
        self.commands.push((reg, value));
        let n = self.commands.len();
        if n == self.reject {
            return false;
        }
        let (i, mask) = match reg {
            0 => (0, 8),
            4 => (1, 64),
            _ => panic!("unexpected register"),
        };
        assert_eq!(self.bytes[i] ^ value, mask);
        self.bytes[i] = value;
        n != self.lost
    }
}
#[test]
fn only_stopped_channel6_and_reverse() {
    for switched in [false, true] {
        let mut d = Device::start(false);
        let on = change(&mut d, switched, false).unwrap();
        let off = change(&mut d, switched, true).unwrap();
        let expected = if switched {
            vec![(0, 83), (4, 157), (0, 91), (0, 83), (4, 221), (0, 91)]
        } else {
            vec![(4, 157), (4, 221)]
        };
        assert_eq!(d.commands, expected);
        assert_eq!(d.bytes, [91, 221]);
        let mut v = on.to_vec();
        v.extend(off);
        let i = if switched { 2 } else { 1 };
        let line = |v: &[u32]| {
            format!(
                "SDM {i} {}",
                v.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
            )
        };
        assert_eq!(parse(&line(&v), i).unwrap().as_slice(), v);
        for j in 0..8 {
            let mut bad = v.clone();
            bad[j] ^= 1 << 24;
            assert!(parse(&line(&bad), i).is_none());
        }
        assert!(parse(&line(&v[..7]), i).is_none());
        assert!(parse(&line(&v), 3 - i).is_none());
    }
}
#[test]
fn recover_at_every_write_boundary() {
    for switched in [false, true] {
        for restore in [false, true] {
            for n in 1..=if switched { 3 } else { 1 } {
                for lost in [false, true] {
                    let mut d = Device::start(restore);
                    if lost {
                        d.lost = n;
                    } else {
                        d.reject = n;
                    }
                    assert_eq!(change(&mut d, switched, restore), Err(Error::Recovered));
                    assert_eq!(d.bytes, [91, 221]);
                    assert!(d.commands.len() <= n + 3);
                }
            }
        }
    }
}
#[test]
fn fail_closed_on_bad_reads_or_unknown_controls() {
    for switched in [false, true] {
        for restore in [false, true] {
            for n in 1..=8 {
                let mut d = Device::start(restore);
                d.missing = n;
                assert!(change(&mut d, switched, restore).is_err());
                assert_eq!(d.bytes, [91, 221]);
                let mut d = Device::start(restore);
                d.drift = n;
                let result = change(&mut d, switched, restore);
                assert!(matches!(result, Err(Error::Refused | Error::Uncertain)));
                assert_eq!(d.bytes[0], 0x59);
            }
        }
    }
    let mut d = Device::start(true);
    d.offline = true;
    assert_eq!(change(&mut d, true, true), Err(Error::Uncertain));
    assert_eq!(d.reads, 8);
    assert!(d.commands.is_empty());
}
