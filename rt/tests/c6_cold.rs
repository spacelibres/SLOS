use slos_rt::c6_cold::{Audit, verify};
const BASE: &str = include_str!("../../verification/v39/c6-cold6.txt");
const CLOCK: &str = include_str!("../../verification/v39/c6-clock6.txt");
const AGC: &str = include_str!("../../verification/v39/c6-agc6.txt");

fn replay(mode: &str, log: &str) -> Option<Audit> {
    let rows = |key: &'static str| log.lines().filter(move |r| r.starts_with(key));
    let mut p = rows("PATH ");
    let mut o = log
        .lines()
        .filter(|r| r.starts_with("OBS ") || r.starts_with("STEP "));
    let mut h = rows("PHY ");
    verify(
        mode,
        core::array::from_fn(|_| p.next().unwrap_or_default()),
        core::array::from_fn(|_| o.next().unwrap_or_default()),
        core::array::from_fn(|_| h.next().unwrap_or_default()),
    )
}

#[test]
fn profiles() {
    for (mode, log) in [("cold6", BASE), ("clock6", CLOCK), ("agc6", AGC)] {
        let audit = replay(mode, log).unwrap();
        assert_eq!(audit.front.returned, [0, 0]);
        assert_eq!(audit.trial.channel6, 0);
        assert_eq!(audit.trial.steps, [[201367, 201309, 201542, 201367]; 2]);
        for wrong in ["ref6", "cold6", "clock6", "agc6"] {
            if mode != wrong {
                assert!(replay(wrong, log).is_none())
            }
        }
    }
}
#[test]
fn controls() {
    for (from, to) in [
        ("PATH 1 4", "PATH 1 5"),
        ("PATH 0 255 0", "PATH 0 255 1"),
        (" 1 250 63", " 0 250 63"),
        (" 1 250 63", " 1 249 63"),
        (" 63 63 ", " 64 63 "),
        (" 63 63 ", " 63 256 "),
        (" 63 63 0 0 0 0 0", " 63 63 0 0 0 1 0"),
        (" 63 63 0 0 0 0 0", " 63 63 0 0 0 0 1"),
        (" 97791 ", " 131071 "),
        (" 72 ", " 75 "),
        (" 1028 ", " 0 "),
        (" 1330531919 ", " 1614955089 "),
        (" 201542 ", " 201558 "),
        (" 13 ", " 29 "),
        ("STEP 1", "STEP 2"),
        ("201367 0\nOBS", "201367 1\nOBS"),
    ] {
        assert!(AGC.contains(from));
        assert!(replay("agc6", &AGC.replacen(from, to, 1)).is_none())
    }
}
#[test]
fn completion() {
    // Synthetic retirement after the last poll. No change to hardware transcripts.
    let mut lines: Vec<_> = AGC.lines().collect();
    let index = lines
        .iter()
        .position(|r| r.starts_with("PHY 1 129 129 1 0 250 WIFI 0"))
        .unwrap();
    lines[index] = "PHY 1 129 129 1 1 250 WIFI 0 16383999 16383999 3 1 5 8519936 131328 2147483648 131328 250000 16384 131360 131328 1082261760 1 17 0 0 1 rf=0";
    let step = lines.iter().position(|r| r.starts_with("STEP 2")).unwrap();
    lines[step] = "STEP 2 201367 201309 201542 201367 1";
    let valid = lines.join("\n");
    let a = replay("agc6", &valid).unwrap();
    let project = |record: &str, states: [u32; 3]| {
        let mut states = states.into_iter();
        record
            .lines()
            .map(|line| {
                if line.starts_with("OBS 2 ") {
                    line.replace(" 13 ", &format!(" {} ", states.next().unwrap()))
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(replay("agc6", &project(&valid, [13, 29, 29])).is_some());
    assert!(replay("agc6", &project(&valid, [13, 29, 21])).is_none());
    let double = valid.replace("131360 131328 1082261760 1 17", "0 131360 1082130432 1 51");
    for states in [[13, 29, 21], [13, 21, 21], [13, 13, 13]] {
        assert!(replay("agc6", &project(&double, states)).is_some());
    }
    for states in [[13, 21, 29], [29, 13, 21], [13, 5, 21]] {
        assert!(replay("agc6", &project(&double, states)).is_none());
    }
    assert_eq!(
        replay("agc6", &valid.replace(" 1082261760 ", " 1082130432 ")).unwrap(),
        a
    );
    assert_eq!(
        (a.front.returned, a.front.beacons, a.trial.channel6),
        ([0, 1], [0, 1], 1)
    );
    for (from, to) in [
        (" 17 0 0 ", " 17 1 0 "),
        (" 16384 ", " 0 "),
        (" 131360 ", " 131328 "),
        (" 1082261760 ", " 1083179008 "),
        (" 17 0 0 ", " 1 0 0 "),
    ] {
        assert!(replay("agc6", &valid.replace(from, to)).is_none())
    }
}

#[test]
fn separate_power_cycles() {
    let direct = include_str!("../../verification/v39/c6-direct.txt");
    let a = replay("agc6", AGC).unwrap();
    let b = replay("agc6", direct).unwrap();
    assert_eq!(b.trial.steps, [[201367, 201293, 201559, 201367]; 2]);
    assert_ne!(a.trial.steps, b.trial.steps);
    let mixed = direct.replacen("201293 201559", "201309 201542", 1);
    assert!(replay("agc6", &mixed).is_none());
}
