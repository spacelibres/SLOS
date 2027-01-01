use slos_rt::c6_gain::{compare, replay, verify};

fn chunks() -> [String; 8] {
    core::array::from_fn(|k| {
        let start = k % 4 * 20;
        let mut s = format!("TABLE {} {start}", 1 + k / 4);
        for i in start..(start + 20).min(79) {
            s.push_str(&format!(" {}", 100 + i % 73));
        }
        format!("{s} rf=0")
    })
}
#[test]
fn mapping() {
    let rows = chunks();
    let lines = rows.each_ref().map(String::as_str);
    let m = compare(lines).unwrap();
    assert_eq!(m.distinct, 73);
    assert_eq!(m.first, 100);
    assert_eq!(m.last, 105);
    assert_eq!(replay(&m.to_string()), Some(m));
    for i in 0..8 {
        for j in 0..lines[i].split_whitespace().count() {
            let mut tokens: Vec<_> = lines[i].split_whitespace().collect();
            tokens[j] = "214000";
            let bad = tokens.join(" ");
            let mut trial = lines;
            trial[i] = &bad;
            assert!(compare(trial).is_none());
        }
    }
}
#[test]
fn malformed() {
    let rows = chunks();
    let line = compare(rows.each_ref().map(String::as_str))
        .unwrap()
        .to_string();
    for n in 0..line.len() {
        assert!(replay(&line[..n]).is_none());
    }
    for (a, b) in [
        ("000102", "000002"),
        ("000102", "000103"),
        ("000102", "00ffff"),
        ("000102", "00é02"),
        (" 73 ", " 72 "),
        (" 105 ", " 100 "),
        (" 105 ", " 262144 "),
        (" 100 ", " 0 "),
        ("rf=0", "1 rf=0"),
    ] {
        assert!(replay(&line.replacen(a, b, 1)).is_none());
    }
}
#[test]
fn recovery() {
    let log = include_str!("../../verification/v36/c6-gain6.txt");
    let mut lines = log.lines().skip(1);
    let rows: [&str; 4] = core::array::from_fn(|_| lines.next().unwrap());
    let m = replay(lines.next().unwrap()).unwrap();
    let mut phy = lines.filter(|l| l.starts_with("PHY "));
    let controls = core::array::from_fn(|_| phy.next().unwrap());
    let a = verify(&m, rows, controls, true).unwrap();
    assert_eq!(a.comparator, [0, 20, 0, 0]);
    assert_eq!(a.channel6, 0);
    assert!(verify(&m, rows, controls, false).is_none());
    for i in 0..4 {
        for j in 0..rows[i].split_whitespace().count() {
            let mut tokens: Vec<_> = rows[i].split_whitespace().collect();
            tokens[j] = "4294967295";
            let bad = tokens.join(" ");
            let mut trial = rows;
            trial[i] = &bad;
            assert!(verify(&m, trial, controls, true).is_none());
        }
    }
    let mut trial = rows;
    let a = rows[2].replace(" 10 ", " 0 ");
    let b = rows[3].replace(" 10 ", " 0 ");
    trial[2] = &a;
    trial[3] = &b;
    assert!(verify(&m, trial, controls, false).is_some());
    let forged = rows[2].replace(" 0 rf=0", " 1 rf=0");
    let mut trial = rows;
    trial[2] = &forged;
    assert!(verify(&m, trial, controls, true).is_none());
    let mut wrong = controls;
    wrong.swap(0, 1);
    assert!(verify(&m, rows, wrong, true).is_none());
}
