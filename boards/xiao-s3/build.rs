#![forbid(unsafe_code)]
fn main() {
    println!("cargo:rerun-if-changed=board-ram.x");
}
