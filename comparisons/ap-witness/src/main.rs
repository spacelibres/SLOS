//! Host-only cross-check for a lab AP or local target. No interface changes,
//! no persistent profiles, identifiers or frame export.
#[cfg(windows)]
mod native;
// A busy request did not start a scan. Never reissue a successful one.
#[cfg(any(windows, test))]
fn request_scan(
    mut attempt: impl FnMut() -> Result<(), u32>,
    mut pause: impl FnMut(u64),
) -> Result<(), u32> {
    for backoff_ms in [250, 500] {
        match attempt() {
            Err(170) => pause(backoff_ms),
            result => return result,
        }
    }
    attempt()
}
#[test]
fn busy_is_bounded_and_other_failures_are_final() {
    for (errors, expected, waits) in [
        (vec![0], Ok(()), vec![]),
        (vec![170, 0], Ok(()), vec![250]),
        (vec![170, 170, 0], Ok(()), vec![250, 500]),
        (vec![170, 170, 170], Err(170), vec![250, 500]),
        (vec![170, 13], Err(13), vec![250]),
        (vec![5], Err(5), vec![]),
    ] {
        let mut errors = errors.into_iter();
        let mut actual = Vec::new();
        let result = request_scan(
            || match errors.next().unwrap() {
                0 => Ok(()),
                v => Err(v),
            },
            |ms| actual.push(ms),
        );
        assert_eq!(result, expected);
        assert_eq!(actual, waits);
        assert!(errors.next().is_none());
    }
}
#[cfg(windows)]
fn main() -> Result<(), &'static str> {
    use std::io::{self, IsTerminal};
    if io::stdin().is_terminal() {
        return Err("private pipe required");
    }
    let mut s = String::new();
    io::stdin().read_line(&mut s).map_err(|_| "input")?;
    let target = s.trim_end_matches(['\r', '\n']).as_bytes();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let local = local_mode(&args, target).ok_or("invalid witness mode or target")?;
    match native::observe(target, local) {
        Ok(Some((dbm, age))) => println!("WITNESS 6 {dbm} {age}"),
        Ok(None) => println!("WITNESS MISS"),
        Err(code) => println!("WITNESS ERROR {code}"),
    }
    Ok(())
}
#[cfg(any(windows, test))]
fn local_mode(args: &[std::ffi::OsString], name: &[u8]) -> Option<bool> {
    match args {
        [] if lab_name(name) => Some(false),
        [mode]
            if mode == "--local"
                && (1..=32).contains(&name.len())
                && !name.iter().any(|b| matches!(b, 0 | b'\r' | b'\n')) =>
        {
            Some(true)
        }
        _ => None,
    }
}
#[test]
fn local_target_requires_explicit_opt_in() {
    let args = ["--local".into()];
    let mut example = [b'A'; 18];
    example[..2].copy_from_slice(b"sl");
    assert_eq!(local_mode(&[], &example), Some(false));
    assert_eq!(local_mode(&[], b"example"), None);
    assert_eq!(local_mode(&args, b"example"), Some(true));
    assert_eq!(local_mode(&["--other".into()], b"example"), None);
    for name in [b"".as_slice(), b"a\nb", b"a\0", &[1; 33]] {
        assert_eq!(local_mode(&args, name), None)
    }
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
