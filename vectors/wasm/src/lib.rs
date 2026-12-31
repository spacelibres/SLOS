//! Export only the deterministic validation transcript.
use std::fmt::Write;
use wasm_bindgen::prelude::*;
#[wasm_bindgen]
pub fn transcript() -> String {
    let mut out = String::new();
    let mut bank = vec![0; 16384];
    for tick in 1..=slos_vectors::CASES {
        write!(&mut out, "VECTOR {tick}").unwrap();
        for w in slos_vectors::run(tick, bank.as_mut_slice().try_into().unwrap()) {
            write!(&mut out, " {w:08x}").unwrap();
        }
        out.push('\n');
    }
    out
}
