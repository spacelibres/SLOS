//! Host-only cross-check for the disposable S3 AP. No interface changes,
//! no persistent profiles, identifiers or frame export.
#[cfg(windows)]
mod native;
#[cfg(windows)]
fn main() -> Result<(), &'static str> {
    use std::io::{self, IsTerminal};
    if io::stdin().is_terminal() {
        return Err("private pipe required");
    }
    let mut s = String::new();
    io::stdin().read_line(&mut s).map_err(|_| "input")?;
    let target = s.trim_end_matches(['\r', '\n']).as_bytes();
    if !lab_name(target) {
        return Err("temporary S3 name required");
    }
    match native::observe(target) {
        Ok(Some((dbm, age))) => println!("WITNESS 6 {dbm} {age}"),
        Ok(None) => println!("WITNESS MISS"),
        Err(code) => println!("WITNESS ERROR {code}"),
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Native Wi-Fi witness requires Windows")
}
#[cfg(any(windows, test))]
fn lab_name(name: &[u8]) -> bool {
    name.len() == 18
        && name.starts_with(b"sl")
        && name[2..]
            .iter()
            .all(|v| v.is_ascii_hexdigit() && !v.is_ascii_lowercase())
}
#[cfg(any(windows, test))]
fn fresh(start: u64, ts: u64, now: u64) -> Option<u64> {
    if ts < start || ts > now || now - start > 60_000_000 {
        return None;
    }
    Some((now - ts) / 10_000)
}
#[test]
fn disallow_stale_results() {
    assert_eq!(fresh(101, 100, 120), None);
    assert_eq!(fresh(100, 121, 120), None);
    assert_eq!(fresh(100, 101, 10101), Some(1));
    assert_eq!(fresh(100, 101, 61_000_000), None);
    assert!(!lab_name(b"short"));
    assert!(!lab_name(&[b'0'; 18]));
}
