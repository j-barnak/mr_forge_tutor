// Captures a short build identity (git hash, dirty flag, build time) so the
// running app can show which binary it is. With no rerun-if-changed lines,
// Cargo re-runs this whenever a package file changes — i.e. on every rebuild
// that produces a new binary — so the stamp stays in step with the binary.
use std::process::Command;

fn main() {
    let run = |cmd: &str, args: &[&str]| {
        Command::new(cmd)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let hash = run("git", &["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "nogit".into());
    let dirty = run("git", &["status", "--porcelain"]).map(|s| !s.is_empty()).unwrap_or(false);
    let when = run("date", &["+%m-%d %H:%M"]).unwrap_or_default();
    println!("cargo:rustc-env=FORGE_BUILD={hash}{} {when}", if dirty { "+" } else { "" });
}
