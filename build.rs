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
    let dirty = run("git", &["status", "--porcelain"]).is_some_and(|s| !s.is_empty());
    let when = run("date", &["+%m-%d %H:%M"]).unwrap_or_default();
    println!("cargo:rustc-env=FORGE_BUILD={hash}{} {when}", if dirty { "+" } else { "" });
    // On Windows the program carries its icon, its name and version as Windows shows them
    // (Explorer, the taskbar, installed apps), and its manifest.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Windows gives a program's first thread 1 MB of stack where Linux and macOS give
        // 8 MB, and the interface's futures are large: the same 8 MB here.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
        }
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo.ico");
        res.set("ProductName", "Mr. Forge Fire");
        res.set("FileDescription", "Mr. Forge Fire");
        res.set("CompanyName", "Mr. Forge Fire");
        res.set("LegalCopyright", "The Mr. Forge Fire authors");
        res.set_manifest_file("assets/windows.manifest");
        if let Err(e) = res.compile() {
            println!("cargo:warning=the Windows icon and manifest were not built in: {e}");
        }
    }
}
