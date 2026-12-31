#![forbid(unsafe_code)]
fn main() {
    println!("cargo:rerun-if-changed=board-ram.x");
    println!("cargo:rerun-if-changed=dump-stack.x");
    let out = std::env::var("OUT_DIR").unwrap();
    let stack = if cfg!(feature = "dump-lab") {
        "dump-stack.x"
    } else {
        "stack.x"
    };
    std::fs::write(
        format!("{out}/slos-stack.x"),
        format!("INCLUDE \"{stack}\"\n"),
    )
    .unwrap();
    println!("cargo:rustc-link-search={out}");
}
