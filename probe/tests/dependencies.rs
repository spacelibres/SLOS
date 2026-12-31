//! Enforce the portable dependency graph, including optional, build and target-specific edges.
use std::process::Command;
#[test]
fn portable_dependency_boundary() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    for name in ["slos-ipc", "slos-rt", "slos-gp"] {
        let out = Command::new(env!("CARGO"))
            .current_dir(root)
            .args([
                "tree",
                "--offline",
                "--locked",
                "--all-features",
                "--target",
                "all",
                "-p",
                name,
                "--edges",
                "normal,build",
                "--prefix",
                "none",
                "--format",
                "{p}",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        let packages: Vec<_> = text
            .lines()
            .map(|s| s.split_whitespace().next().unwrap())
            .collect();
        let mut expected = vec![name];
        if name != "slos-ipc" {
            expected.push("slos-ipc")
        }
        assert_eq!(packages, expected, "{text}");
        for line in text.lines() {
            let dir = line
                .split_whitespace()
                .next()
                .unwrap()
                .strip_prefix("slos-")
                .unwrap();
            let path = root.join(dir);
            assert!(line.ends_with(&format!("({})", path.display())), "{line}");
            assert!(!path.join("build.rs").exists());
        }
    }
}
