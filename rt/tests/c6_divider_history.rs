//! Regression over the pre-sync6 corpus. No inputs from the host environment.
use slos_rt::c6_synth::verify_reference;
use std::{fs, path::Path};

#[test]
fn historical_readback() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../verification");
    let mut trials = 0;
    for version in 35..=51 {
        for entry in fs::read_dir(root.join(format!("v{version}"))).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if !name.starts_with("c6-") || !name.ends_with(".txt") {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            let mut rows = text.lines().filter(|l| l.starts_with("SYN ")).peekable();
            if rows.peek().is_none() {
                continue;
            }
            let syn = core::array::from_fn(|_| rows.next().unwrap());
            assert!(rows.next().is_none());
            let nrx = text.lines().find(|line| line.starts_with("NRX ")).unwrap();
            let audit = verify_reference(syn, nrx).unwrap_or_else(|| panic!("v{version}/{name}"));
            assert_eq!(audit.code, [[172; 4]; 2], "v{version}/{name}");
            assert_eq!(audit.restored, 2);
            trials += 1;
        }
    }
    assert_eq!(trials, 39);
}
