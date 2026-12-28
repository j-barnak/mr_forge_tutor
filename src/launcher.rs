//! The app's place in the desktop: an entry launchers (rofi, GNOME, wofi, ...)
//! list, and its icon. Written on first start, so installing the bare binary
//! is enough.

use std::path::PathBuf;

#[cfg(not(target_os = "macos"))]
use forge_core::safe::write_atomic;

pub const LOGO_SVG: &str = include_str!("../assets/logo.svg");
/// The logo as 64x64 RGBA, for the window itself.
pub const LOGO_RGBA: &[u8] = include_bytes!("../assets/logo-64.rgba");
/// Also the window's app id, so the desktop matches the window to the entry.
const ID: &str = "mr_forge_fire";

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// Make sure the launcher entry and icon exist and point at this copy of the
/// app. Returns the entry's path if anything was written.
///
/// On macOS the app ships as a `.app` bundle, which Finder and Spotlight find
/// on their own, so there is nothing to write.
#[cfg(target_os = "macos")]
pub fn ensure() -> anyhow::Result<Option<PathBuf>> {
    let _ = (data_home, LOGO_SVG, ID);
    Ok(None)
}

/// Make sure the launcher entry and icon exist and point at this copy of the
/// app. Returns the entry's path if anything was written.
#[cfg(not(target_os = "macos"))]
pub fn ensure() -> anyhow::Result<Option<PathBuf>> {
    let home = data_home().ok_or_else(|| anyhow::anyhow!("no home folder"))?;
    let exe = std::env::current_exe()?;
    let entry = home.join("applications").join(format!("{ID}.desktop"));
    let icon = home.join("icons/hicolor/scalable/apps").join(format!("{ID}.svg"));
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Mr. Forge Fire\nGenericName=Study by recall\nComment=Study by recall, with Vim\nExec=\"{}\"\nIcon={ID}\nTerminal=false\nCategories=Education;\nKeywords=study;flashcards;anki;vim;recall;\nStartupWMClass={ID}\nStartupNotify=true\n",
        exe.display()
    );
    let mut wrote = false;
    for (path, want) in [(&entry, text.as_str()), (&icon, LOGO_SVG)] {
        if std::fs::read_to_string(path).ok().as_deref() != Some(want) {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            write_atomic(path, want)?;
            wrote = true;
        }
    }
    if wrote {
        // Let launchers that cache the list notice; neither tool is required.
        let _ = std::process::Command::new("update-desktop-database").arg(home.join("applications")).output();
        let _ = std::process::Command::new("gtk-update-icon-cache").args(["-q", "-t", "-f"]).arg(home.join("icons/hicolor")).output();
    }
    Ok(wrote.then_some(entry))
}

/// Take the app out of the launcher: its entry and its icon, nothing else.
/// Returns what was removed. Study data and settings are never touched.
#[cfg(target_os = "macos")]
pub fn remove() -> anyhow::Result<Vec<PathBuf>> {
    Ok(Vec::new())
}

/// Take the app out of the launcher: its entry and its icon, nothing else.
/// Returns what was removed. Study data and settings are never touched.
#[cfg(not(target_os = "macos"))]
pub fn remove() -> anyhow::Result<Vec<PathBuf>> {
    let home = data_home().ok_or_else(|| anyhow::anyhow!("no home folder"))?;
    let mut gone = Vec::new();
    for path in [home.join("applications").join(format!("{ID}.desktop")), home.join("icons/hicolor/scalable/apps").join(format!("{ID}.svg"))] {
        match std::fs::remove_file(&path) {
            Ok(()) => gone.push(path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(anyhow::anyhow!("could not remove {}: {e}", path.display())),
        }
    }
    if !gone.is_empty() {
        let _ = std::process::Command::new("update-desktop-database").arg(home.join("applications")).output();
        let _ = std::process::Command::new("gtk-update-icon-cache").args(["-q", "-t", "-f"]).arg(home.join("icons/hicolor")).output();
    }
    Ok(gone)
}
