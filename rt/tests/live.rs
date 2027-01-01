//! Synthetic schedules validate the verifier, never proof of RF activity.
use slos_rt::c6_live::{TICKS, Window, verify};

fn run(lines: &[String; 5], returned: bool) -> Option<Window> {
    let phy = include_str!("../../verification/v58/c6-hold6.txt")
        .lines()
        .find(|s| s.starts_with("PHY 0 "))
        .unwrap();
    let mut fields = phy.split_ascii_whitespace().collect::<Vec<_>>();
    if returned {
        fields[19] = "16384";
        fields[20] = "131360";
        fields[21] = "131328";
        fields[24] = "17";
    }
    verify(
        lines.each_ref().map(String::as_str),
        0,
        &fields.join(" "),
        None,
    )
}
fn data() -> [String; 5] {
    core::array::from_fn(|i| {
        let t = 1000 * TICKS[i] + 500;
        format!("LIVE {i} {t} {} 21 0 21 0 2 0 0 0 0 0 0 0 0 0 0", t + 8)
    })
}
#[test]
fn no_completion_forbids_live_progress() {
    let mut lines = data();
    for q in 0..=255 {
        lines[4] = format!("LIVE 4 249500 249507 21 0 {q} 0 2 0 0 0 0 0 0 0 0 0 0");
        assert_eq!(run(&lines, false).is_some(), q == 21);
    }
}
#[test]
fn distinguish_partial_progress_from_regression() {
    let mut lines = data();
    lines[3] = lines[3].replace("21 0 21 0", "21 0 37 0");
    lines[4] = lines[4].replace("21 0 21 0", "101 16384 101 16384");
    assert!(run(&lines, true).is_some());
    assert!(run(&lines, false).is_none());
    lines[4] = lines[4].replace("101 16384 101 16384", "101 16384 37 16384");
    assert!(run(&lines, true).is_none());
}
#[test]
fn changes_require_equal_reads_and_stable_controls() {
    let mut lines = data();
    lines[1] = lines[1].replace("2 0 0 0 0 0 0 0", "2 0 0 0 0 0 65537 0");
    assert_eq!(run(&lines, false).unwrap().changed, [32, 32, 0, 0]);
    lines[1] = lines[1].replace("65537", "65536");
    let w = run(&lines, false).unwrap();
    assert_eq!(w.changed, [0; 4]);
    assert_eq!(w.ambiguous, [32, 32, 0, 0]);
    lines[1] = lines[1].replace("21 0 2 ", "21 0 3 ");
    assert_eq!(run(&lines, false).unwrap().ambiguous, [1023, 1023, 0, 0]);
}
#[test]
fn enforce_row_provenance_and_deadlines() {
    for (a, b) in [
        ("LIVE 0", "LIVE 1"),
        ("500 508", "499 508"),
        ("500 508", "500 1000"),
        ("500 508", "508 500"),
        ("21 0 2 ", "21 0 16 "),
        ("21 0 2 0 ", "21 0 2 1024 "),
        ("21 0 2 0 ", "21 0 2 67108864 "),
        ("21 0 21", "21 16384 21"),
    ] {
        let mut lines = data();
        lines[0] = lines[0].replace(a, b);
        assert!(run(&lines, false).is_none(), "{a}");
    }
}
