//! Keeping the app itself up to date.
//!
//! Is there a newer release, and how is this copy brought up to it. Nothing
//! about the learner is sent anywhere: the only request asks the public
//! release page which version is the latest.

use std::path::Path;

use anyhow::{bail, Context, Result};

pub const REPO: &str = "j-barnak/mr_forge_tutor";

/// The numbers of a version: `v0.1.8` and `0.1.8` are both `[0, 1, 8]`.
pub fn parse(version: &str) -> Option<Vec<u64>> {
    let v = version.trim();
    let v = v.strip_prefix('v').unwrap_or(v);
    let parts: Option<Vec<u64>> = v.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| !p.is_empty() && p.len() <= 4)
}

/// Whether `latest` is a later release than `current`. Anything that does not
/// read as a version is never "newer": a garbled answer installs nothing.
pub fn newer(current: &str, latest: &str) -> bool {
    match (parse(current), parse(latest)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            b > a
        }
        _ => false,
    }
}

/// How this copy of the app got onto the computer, which decides how it is updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// By the install script: the app in its own folder with its own editor.
    Script,
    /// By `cargo binstall` or `cargo install`.
    Cargo,
    /// The macOS app.
    MacApp,
    /// Built by hand, or put somewhere by other means.
    Other,
}

pub fn installed(exe: &Path) -> Installed {
    let path = exe.to_string_lossy().replace('\\', "/");
    if path.contains("/mr-forge-fire-app/") {
        Installed::Script
    } else if path.contains(".app/Contents/MacOS/") {
        Installed::MacApp
    } else if path.contains("/.cargo/bin/") || std::env::var("CARGO_HOME").is_ok_and(|home| !home.is_empty() && exe.starts_with(Path::new(&home).join("bin"))) {
        Installed::Cargo
    } else {
        Installed::Other
    }
}

/// The version this copy counts itself as: its own, unless a check says otherwise
/// (`FORGE_UPDATE_CURRENT`, so an update from an older version can be tried for real).
#[must_use]
pub fn current(own: &str) -> String {
    base("FORGE_UPDATE_CURRENT", own)
}

fn base(var: &str, default: &str) -> String {
    std::env::var(var).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string())
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent("mr_forge_fire").timeout(std::time::Duration::from_secs(20)).build()?)
}

/// The version of the latest release, as its tag says it (`v0.1.8`).
pub async fn latest() -> Result<String> {
    latest_from(&base("FORGE_UPDATE_API", "https://api.github.com")).await
}

async fn latest_from(api: &str) -> Result<String> {
    let url = format!("{api}/repos/{REPO}/releases/latest");
    let answer = client()?.get(&url).send().await.context("the release page could not be reached")?;
    if !answer.status().is_success() {
        bail!("the release page answered {}", answer.status());
    }
    let body: serde_json::Value = answer.json().await.context("the release page's answer could not be read")?;
    let tag = body.get("tag_name").and_then(|t| t.as_str()).unwrap_or_default();
    if parse(tag).is_none() {
        bail!("the release page named no version");
    }
    Ok(tag.to_string())
}

/// Bring this copy up to the latest release, the way it was installed. The
/// running app keeps running as it is; the new one opens next time. Study
/// data and settings are not touched by any of these.
pub async fn install(how: Installed) -> Result<()> {
    install_from(how, &base("FORGE_UPDATE_RAW", "https://raw.githubusercontent.com")).await
}

/// How the Windows installer begins: what is downloaded is run only if it is that.
const WINDOWS_INSTALLER: &str = "# Mr. Forge Fire installer for Windows";

async fn install_from(how: Installed, raw: &str) -> Result<()> {
    static RUN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let script = match how {
        Installed::Script if cfg!(windows) => "install/InstallWindows.ps1",
        Installed::Script => "install/ubuntu.sh",
        Installed::MacApp => "install/InstallMacAll.sh",
        Installed::Cargo => return cargo_update("cargo").await,
        Installed::Other => bail!("this copy was not put here by the installer or by cargo"),
    };
    let url = format!("{raw}/{REPO}/main/{script}");
    let answer = client()?.get(&url).send().await.context("the installer could not be downloaded")?;
    if !answer.status().is_success() {
        bail!("the installer could not be downloaded ({})", answer.status());
    }
    let text = answer.text().await?;
    if !text.starts_with("#!") && !text.starts_with(WINDOWS_INSTALLER) {
        bail!("what was downloaded is not the installer");
    }
    let dir = std::env::temp_dir().join(format!("mr-forge-fire-update-{}-{}", std::process::id(), RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir)?;
    // Saved under its plain name: the address has a folder in it, the copy here does not.
    let file = dir.join(script.rsplit('/').next().unwrap_or(script));
    std::fs::write(&file, text)?;
    // The app is open, which the installer otherwise refuses: here that is expected.
    let mut run = if cfg!(windows) && how == Installed::Script {
        let mut run = tokio::process::Command::new("powershell");
        run.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]);
        run
    } else {
        tokio::process::Command::new("bash")
    };
    let out = run.arg(&file).env("FORGE_UPDATE_RUNNING", "1").output().await;
    let _ = std::fs::remove_dir_all(&dir);
    let out = out.context("the installer could not be started")?;
    if !out.status.success() {
        bail!("{}", last_line(&out.stderr, "the installer did not finish"));
    }
    Ok(())
}

/// A copy installed with cargo is updated by cargo, from the same releases.
async fn cargo_update(cargo: &str) -> Result<()> {
    let out = tokio::process::Command::new(cargo)
        .args(["binstall", "-y", "--force", "--git", &format!("https://github.com/{REPO}"), "mr_forge_fire"])
        .output()
        .await
        .context("cargo could not be started")?;
    if !out.status.success() {
        bail!("{}", last_line(&out.stderr, "cargo binstall did not finish"));
    }
    Ok(())
}

fn last_line(bytes: &[u8], otherwise: &str) -> String {
    String::from_utf8_lossy(bytes).lines().rev().find(|l| !l.trim().is_empty()).map_or_else(|| otherwise.to_string(), |l| l.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("0.1.7", "v0.1.8"));
        assert!(newer("0.1.9", "0.1.10"), "ten is after nine");
        assert!(newer("0.1.7", "0.2"));
        assert!(!newer("0.1.8", "v0.1.8"));
        assert!(!newer("0.1.8", "0.1.8.0"));
        assert!(!newer("0.2.0", "0.1.9"));
        for junk in ["", "latest", "v", "1..2", "0.1.x", "-1.0", "<html>", "1.2.3.4.5"] {
            assert!(!newer("0.1.7", junk), "{junk}");
            assert!(!newer(junk, "9.9.9"), "{junk}");
        }
    }

    #[test]
    fn each_way_of_installing_is_told_apart() {
        assert_eq!(installed(Path::new("/home/x/.local/share/mr-forge-fire-app/mr_forge_fire")), Installed::Script);
        assert_eq!(installed(Path::new("/home/x/.cargo/bin/mr_forge_fire")), Installed::Cargo);
        assert_eq!(installed(Path::new("/Applications/MrForgeFire.app/Contents/MacOS/mr_forge_fire")), Installed::MacApp);
        assert_eq!(installed(Path::new("/home/x/Projects/app/target/debug/mr_forge_fire")), Installed::Other);
    }

    /// A release page or script host that gives one fixed answer, and keeps what it was asked.
    fn server(status: &'static str, body: String) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                while !raw.windows(4).any(|x| x == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(n) if n > 0 => raw.extend_from_slice(&buf[..n]),
                        _ => break,
                    }
                }
                seen.lock().unwrap().push(String::from_utf8_lossy(&raw).into_owned());
                let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            }
        });
        (url, asked)
    }

    #[tokio::test]
    async fn the_latest_version_is_read_and_nothing_about_the_learner_is_sent() {
        let (url, asked) = server("200 OK", r#"{"tag_name":"v0.9.3","name":"x"}"#.to_string());
        assert_eq!(latest_from(&url).await.unwrap(), "v0.9.3");
        let asked = asked.lock().unwrap().join("");
        assert!(asked.starts_with(&format!("GET /repos/{REPO}/releases/latest HTTP/1.1\r\n")), "{asked}");
        let lower = asked.to_lowercase();
        assert!(lower.contains("user-agent: mr_forge_fire\r\n"), "{asked}");
        for private in ["cookie", "authorization", "x-api-key", "?", "home", "device"] {
            assert!(!lower.contains(private), "the request carries {private}: {asked}");
        }
    }

    #[tokio::test]
    async fn an_answer_that_names_no_version_installs_nothing() {
        for (status, body) in [("200 OK", "<html>busy</html>"), ("200 OK", r#"{"tag_name":"nightly"}"#), ("200 OK", "{}"), ("404 Not Found", r#"{"tag_name":"v9.9.9"}"#), ("500 Oops", "")] {
            let (url, _) = server(status, body.to_string());
            assert!(latest_from(&url).await.is_err(), "{status} {body}");
        }
        assert!(latest_from("http://127.0.0.1:9").await.is_err(), "nobody answering");
    }

    // Uses a shell script as a stand-in program: the systems that have one.
    #[cfg(unix)]
    #[tokio::test]
    async fn updating_runs_the_installer_for_this_kind_of_copy_and_reports_a_failure() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("ran");
        let (url, asked) = server("200 OK", format!("#!/bin/bash\necho \"open=$FORGE_UPDATE_RUNNING\" > '{}'\n", out.display()));
        install_from(Installed::Script, &url).await.unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "open=1\n", "the installer is told the app is open");
        assert!(asked.lock().unwrap()[0].starts_with(&format!("GET /{REPO}/main/install/ubuntu.sh ")));
        let (url, asked) = server("200 OK", "#!/bin/bash\nexit 0\n".to_string());
        install_from(Installed::MacApp, &url).await.unwrap();
        assert!(asked.lock().unwrap()[0].starts_with(&format!("GET /{REPO}/main/install/InstallMacAll.sh ")));
        // What is not an installer is never run; an installer that fails says why.
        let (url, _) = server("200 OK", "<html>not a script</html>".to_string());
        assert!(install_from(Installed::Script, &url).await.unwrap_err().to_string().contains("not the installer"));
        let (url, _) = server("404 Not Found", "#!/bin/bash\n".to_string());
        assert!(install_from(Installed::Script, &url).await.is_err());
        let (url, _) = server("200 OK", "#!/bin/bash\necho 'Could not install: no room' >&2\nexit 1\n".to_string());
        assert_eq!(install_from(Installed::Script, &url).await.unwrap_err().to_string(), "Could not install: no room");
        assert!(install_from(Installed::Other, &url).await.is_err());
    }

    // Uses a shell script as a stand-in program: the systems that have one.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_copy_from_cargo_is_updated_by_cargo_and_a_failure_is_reported() {
        use std::os::unix::fs::PermissionsExt;
        // A script just written can be "busy" for a moment while another test starts a program of its own: try again.
        async fn run(path: &std::path::Path) -> anyhow::Result<()> {
            for _ in 0..50 {
                match cargo_update(path.to_str().unwrap()).await {
                    Err(e) if format!("{e:#}").contains("Text file busy") => tokio::time::sleep(std::time::Duration::from_millis(20)).await,
                    other => return other,
                }
            }
            cargo_update(path.to_str().unwrap()).await
        }
        let dir = tempfile::tempdir().unwrap();
        let script = |name: &str, body: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        let asked = dir.path().join("asked");
        let good = script("cargo-good", &format!("echo \"$@\" > '{}'", asked.display()));
        run(&good).await.unwrap();
        assert_eq!(std::fs::read_to_string(&asked).unwrap().trim(), format!("binstall -y --force --git https://github.com/{REPO} mr_forge_fire"));
        // cargo without binstall, or a download that fails: said in its own words, nothing claimed.
        let bad = script("cargo-bad", "echo 'error: no such command: `binstall`' >&2; exit 101");
        assert_eq!(run(&bad).await.unwrap_err().to_string(), "error: no such command: `binstall`");
        assert!(cargo_update(dir.path().join("no-cargo-here").to_str().unwrap()).await.unwrap_err().to_string().contains("could not be started"));
    }

    proptest! {
        #[test]
        fn newer_is_a_strict_order(a in proptest::collection::vec(0u64..50, 1..4), b in proptest::collection::vec(0u64..50, 1..4), c in proptest::collection::vec(0u64..50, 1..4)) {
            let text = |v: &Vec<u64>| v.iter().map(ToString::to_string).collect::<Vec<_>>().join(".");
            let (a, b, c) = (text(&a), text(&b), format!("v{}", text(&c)));
            prop_assert!(!newer(&a, &a));
            prop_assert!(!(newer(&a, &b) && newer(&b, &a)));
            if newer(&a, &b) && newer(&b, &c) {
                prop_assert!(newer(&a, &c));
            }
        }

        #[test]
        fn nothing_unreadable_is_ever_newer(junk in "\\PC{0,12}") {
            if parse(&junk).is_none() {
                prop_assert!(!newer("0.0.1", &junk));
            }
        }
    }
}
