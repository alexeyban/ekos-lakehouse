//! EKOS RFC 0287: the versions a `VerificationRun` records — this repository's commit and the
//! EKOS revision `Cargo.lock` pins — so an evidence pack can say exactly what produced it.

use std::process::Command;

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap_or_default();
    // `[[package]] name = "ekos" version = "x" source = "git+…EKOS?branch=main#<rev>"`.
    let mut ekos_version = String::from("unknown");
    let mut ekos_rev = String::from("unknown");
    for block in lock.split("[[package]]") {
        if block.contains("\nname = \"ekos\"\n") {
            for line in block.lines() {
                if let Some(v) = line.strip_prefix("version = \"") {
                    ekos_version = v.trim_end_matches('"').to_string();
                }
                if let Some(src) = line.strip_prefix("source = \"")
                    && let Some((_, rev)) = src.trim_end_matches('"').rsplit_once('#')
                {
                    ekos_rev = rev.to_string();
                }
            }
        }
    }
    let commit = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=EKOS_LH_EKOS_VERSION={ekos_version}");
    println!("cargo:rustc-env=EKOS_LH_EKOS_REV={ekos_rev}");
    println!("cargo:rustc-env=EKOS_LH_COMMIT={commit}");
    println!("cargo:rerun-if-changed=../../Cargo.lock");
    // `.git/HEAD` names the branch and does not change when a commit moves it: the branch refs
    // (a directory, scanned for any change) and `packed-refs` do. Without them a binary built
    // after a commit kept an earlier build's commit (found recording the CCAFS demo).
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/refs/heads");
    println!("cargo:rerun-if-changed=../../.git/packed-refs");
}
