use slos_rt::{
    c6_cold,
    c6_meter::{self, Audit},
};
const BASE: &str = include_str!("../../verification/v40/c6-meter6.txt");
const REPEAT: &str = include_str!("../../verification/v40/c6-repeat.txt");
const LONG: &str = include_str!("../../verification/v40/c6-span6.txt");
fn replay(mode: &str, log: &str) -> Option<Audit> {
    let mut lines = log.lines().skip(1);
    let meter = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let paths = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let obs = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let mut lines = lines.skip(6);
    let phy = core::array::from_fn(|_| lines.next().unwrap_or_default());
    let cold = c6_cold::verify(mode, paths, obs, phy)?;
    c6_meter::verify(mode, meter, &cold)
}
#[test]
fn measured() {
    let first = replay("meter6", BASE).unwrap();
    let next = replay("meter6", REPEAT).unwrap();
    let long = replay("span6", LONG).unwrap();
    assert_eq!(first.changes(&first), (0, 0));
    assert_eq!(first.changes(&long), (0, 0));
    assert_eq!(first.changes(&next), (0, 0));
    assert_eq!(first.distinct(), 74);
    assert!(first.gain.iter().all(|&x| x >> 9 == 393));
    for (trial, unit) in [(&first, 80_000), (&next, 80_000), (&long, 1_200_000)] {
        assert_eq!(trial.counts, [[[unit, 0], [unit * 4, 0], [unit, 0]]; 4]);
        for (i, row) in trial.duration_us.iter().enumerate() {
            assert_eq!(trial.policy[i], [1088; 3]);
            assert_eq!(trial.rx_info[i], [0; 4]);
            assert!(row[1] > row[0] * 3 && row[1] > row[2] * 3);
        }
    }
    assert!(replay("span6", BASE).is_none());
    assert!(replay("meter6", LONG).is_none());
}
fn change(line: usize, k: usize, value: &str) -> String {
    let mut lines: Vec<_> = BASE.lines().map(str::to_owned).collect();
    let mut fields: Vec<_> = lines[line].split_ascii_whitespace().collect();
    assert_ne!(fields[k], value);
    fields[k] = value;
    lines[line] = fields.join(" ");
    lines.join("\n")
}
#[test]
fn stale() {
    // Timing evidence must include an observed new transition.
    for (k, v) in [
        (1, "5"),
        (2, "1"),
        (3, "0"),
        (4, "20100"),
        (5, "0"),
        (6, "0"),
        (7, "0"),
        (8, "1"),
        (9, "0"),
        (10, "0"),
        (11, "0"),
        (11, "1022"),
        (12, "0"),
        (13, "80001"),
        (14, "80001"),
    ] {
        assert!(replay("meter6", &change(5, k, v)).is_none());
    }
    for t in ["981", "1021"] {
        assert!(replay("meter6", &change(5, 11, t)).is_some())
    }
}
#[test]
fn recovery() {
    for (k, v) in [
        (3, "1"),
        (4, "0"),
        (5, "65535"),
        (8, "1"),
        (12, "249"),
        (13, "157"),
        (14, "1"),
        (15, "1"),
        (16, "157"),
        (17, "0"),
        (18, "1"),
    ] {
        assert!(replay("meter6", &change(2, k, v)).is_none());
    }
    for i in 1..=26 {
        let partial = BASE.lines().take(i).collect::<Vec<_>>().join("\n");
        assert!(replay("meter6", &partial).is_none());
    }
}
#[test]
fn sweep() {
    for i in 0..79 {
        let log = change(17 + i / 16, 3 + i % 16, "0");
        assert!(replay("meter6", &log).is_none());
    }
    assert!(replay("meter6", &BASE.replace("201367", "262144")).is_none());
    assert!(replay("meter6", &BASE.replace("INDEX 23", "INDEX 22")).is_none());
    assert!(replay("meter6", &BASE.replace("201367 201309", "201367 201310")).is_none());
}

#[test]
fn end_masks() {
    use slos_rt::c6_meter::ends;
    let raw = "ENDS 0 7500 39 48 48 0 7500 40 48 48 0 7500 39 48 48 0 7500 39 48 48 0";
    assert_eq!(ends(raw).unwrap()[1], [7500, 40, 48, 48, 0]);
    for bad in [
        "7499 39 48 48 0",
        "7500 97 48 48 0",
        "7500 39 48 49 0",
        "7500 39 48 48 1",
        "7500 39 64 64 0",
    ] {
        assert_eq!(ends(&raw.replacen("7500 39 48 48 0", bad, 1)), None);
    }
    assert!(ends(&raw.replacen("48 48 0", "48 49 1", 1)).is_some());
    assert!(ends(&raw.replacen("48 48 0", "48 48 16", 1)).is_some());
    assert_eq!(ends(&format!("{raw} 0")), None);
}

#[test]
fn distinguish_forcing_and_observation() {
    use slos_rt::c6_meter::{Audit, automatic46, release46};
    let mut a = Audit {
        gain: [0; 79],
        duration_us: [[0; 3]; 4],
        counts: [[[0; 2]; 3]; 4],
        policy: [[0; 3]; 4],
        rx_info: [[0; 4]; 4],
    };
    a.gain[0] = 123;
    a.gain[16] = 234;
    let r = "RELEASE 0 16 234 234 234 0 123 123 123 0 123 0 0 123 0";
    assert!(release46(r, 0, &a).is_some());
    for (p, q) in [
        ("16 ", "15 "),
        ("234", "232"),
        ("123 0 0", "123 0 1"),
        ("123 0 0", "123 7501 0"),
    ] {
        assert!(release46(&r.replace(p, q), 0, &a).is_none());
    }
    let quiet = "AUTO 0 0 201472 201472 0 0 201472 141 1 0 201472 0 0 201472 0";
    assert!(automatic46(quiet, 0).is_some());
    assert!(automatic46(&quiet.replace("141 1", "141 0"), 0).is_none());
    assert!(automatic46(r, 0).is_none());
}

#[test]
fn timestamps_and_retirement_are_distinct() {
    use slos_rt::c6_meter::trace47;
    let phy = "PHY 1 129 129 1 0 250 WIFI 0 16383999 16383999 3 1 5 8519936 131328 2147483648 131328 250000 16384 131360 131328 1082261760 1 17 1 0 1 rf=0";
    let mut path = [0; 12];
    let line = "TRACE 2 1 2 250001 34000 0";
    assert_eq!(trace47(line, 2, phy, &path), Some([1, 2, 250001, 34000, 0]));
    for (a, b) in [
        ("250001", "250002"),
        ("250001", "0"),
        ("34000", "0"),
        ("1 2 ", "0 2 "),
        ("1 2 ", "1 0 "),
        ("34000 0", "34000 262144"),
    ] {
        assert!(trace47(&line.replace(a, b), 2, phy, &path).is_none());
    }
    let idle = phy.replace("16384 131360 131328", "0 131328 0");
    let line = "TRACE 2 0 0 0 35000 201472";
    assert!(trace47(line, 2, &idle, &path).is_some());
    path[11] = 1;
    assert!(trace47(line, 2, &idle, &path).is_none());
}

#[test]
fn crossover_gates() {
    use slos_rt::c6_reference::{Sample, Trial};
    let s = Sample {
        us: 0,
        power: 0,
        clocks: 0,
        forced: 0,
        control: 0,
        limits: [0; 4],
        nrx: 0,
        queue: 0,
        selectors: 0,
        agc: 0,
    };
    let mut cold = c6_cold::Audit {
        path: [[0; 12]; 4],
        trial: Trial {
            steps: [[0; 4]; 2],
            samples: [[s; 3]; 2],
            channel6: 0,
        },
        front: Default::default(),
    };
    for start in [13, 15] {
        cold.path[1][0] = start;
        for i in 0..2 {
            let manual = (start == 15) ^ (i == 1);
            cold.trial.steps[i][0] = u32::from(manual);
            let middle = if manual { "125 189 205" } else { "13 141 141" };
            let g = format!("GATES {i} 0 1 {middle} 141 129 129 141 0 0 0 0 0");
            let gates = c6_meter::gates48(&g, i, &cold).unwrap();
            for j in 2..12 {
                let mut words = g.split_ascii_whitespace().collect::<Vec<_>>();
                words[j] = "512";
                assert!(c6_meter::gates48(&words.join(" "), i, &cold).is_none());
            }
            let r = format!("AUTO {i} 0 0 0 {} 0 0 141 1 0 0 0 0 0 0", gates[4]);
            assert!(c6_meter::transfer48(&r, i, &cold, gates).is_some());
            assert!(
                c6_meter::transfer48(&r.replace(" 0 0 141 1", " 1 0 141 1"), i, &cold, gates)
                    .is_none()
            );
            cold.trial.steps[i][0] ^= 1;
            assert!(c6_meter::gates48(&g, i, &cold).is_none());
        }
    }
}
