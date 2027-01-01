use slos_rt::{
    c6_reference::{rust, vendor},
    c6_synth, c6_wifi,
};
const REF: &str = include_str!("../../verification/v38/vendor.txt");
const BEFORE: &str = include_str!("../../verification/v38/c6-before.txt");
const AFTER: &str = include_str!("../../verification/v38/c6-ref6.txt");
#[test]
fn capture() {
    let scans = vendor(REF).unwrap();
    assert_eq!(scans.each_ref().map(|s| s.aps), [2, 2]);
    for (x, y) in [
        ("passive", "active"),
        (" 250 ", " 249 "),
        ("SCAN 1", "SCAN 2"),
        ("OBS 1 1", "OBS 1 0"),
        ("131071", "131072"),
        (" 29 ", " 32 "),
        ("END REF", "ERR init"),
        (" 2\nEND", " 65536\nEND"),
    ] {
        assert!(vendor(&REF.replacen(x, y, 1)).is_none());
    }
    assert_eq!(
        vendor(&REF.replace(" 2\nEND", " 0\nEND")).unwrap()[1].aps,
        0
    );
    for n in 0..REF.trim_end().len() {
        assert!(vendor(&REF[..n]).is_none());
    }
    assert!(vendor(&format!("{REF}extra")).is_none());
    assert!(vendor(BEFORE).is_none());
}
#[test]
fn timing() {
    for line in REF.lines().filter(|s| s.starts_with("OBS ")) {
        let mut tokens: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
        let j = tokens[2].parse::<usize>().unwrap();
        let t = 50000 + 75000 * j;
        for value in [t - 1, t, t + 14999, t + 15000] {
            let raw = value.to_string();
            tokens[3] = raw;
            assert_eq!(
                vendor(&REF.replace(line, &tokens.join(" "))).is_some(),
                (t..t + 15000).contains(&value)
            );
        }
    }
}
#[test]
fn profiles() {
    for (log, warm) in [(BEFORE, false), (AFTER, true)] {
        let mut lines = log.lines().skip(1);
        let obs = core::array::from_fn(|_| lines.next().unwrap());
        let syn = core::array::from_fn(|_| lines.next().unwrap());
        let nrx = lines.next().unwrap();
        let _ = lines.next();
        let phy = core::array::from_fn(|_| lines.next().unwrap());
        assert_eq!(c6_wifi::verify_auto(phy).is_some(), !warm);
        assert_eq!(c6_wifi::verify_retained(phy).is_some(), warm);
        assert_eq!(c6_synth::verify(syn, nrx).is_some(), !warm);
        assert_eq!(c6_synth::verify_reference(syn, nrx).unwrap().restored, 2);
        let mut mixed = syn;
        mixed[3] = if warm { BEFORE } else { AFTER }
            .lines()
            .find(|l| l.starts_with("SYN 3 "))
            .unwrap();
        assert!(c6_synth::verify_reference(mixed, nrx).is_none());
        assert!(rust(obs, phy, !warm).is_none());
        assert_eq!(rust(obs, phy, warm).unwrap().channel6, 0);
        let mut forged = obs;
        let bad = obs[3].strip_suffix(" 0").unwrap().to_owned() + " 1";
        forged[3] = &bad;
        assert!(rust(forged, phy, warm).is_none());
    }
}
