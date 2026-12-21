//! Everything you made, in one archive: chapters (text and topics), study
//! history, cards, goals and settings. A second backup that needs no sync.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};

/// What belongs to the learner. Anything else in the folder is the app's own.
const PARTS: [&str; 6] = ["chapters", "log", "history", "CARDS.md", "GOALS.md", "config.json"];

/// Write the archive into `dir` and return where it is and how many files it holds.
pub fn export(root: &Path, dir: &Path, stamp: &str) -> Result<(PathBuf, usize)> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("mr-forge-fire-{stamp}.tar.gz"));
    let part = dir.join(format!(".mr-forge-fire-{stamp}.part"));
    let mut tar = tar::Builder::new(GzEncoder::new(File::create(&part)?, Compression::default()));
    let mut files = 0;
    for name in PARTS {
        let from = root.join(name);
        if from.is_dir() {
            for file in walk(&from)? {
                let inside = file.strip_prefix(root).unwrap_or(&file);
                // Half-written and scratch files are not part of your work.
                let n = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if n.contains(".tmp-") || n.ends_with(".swp") || n.ends_with('~') {
                    continue;
                }
                tar.append_path_with_name(&file, inside)?;
                files += 1;
            }
        } else if from.is_file() {
            tar.append_path_with_name(&from, name)?;
            files += 1;
        }
    }
    tar.into_inner()?.finish()?.sync_all()?;
    // Only a complete archive ever carries the real name.
    fs::rename(&part, &path).with_context(|| format!("writing {}", path.display()))?;
    Ok((path, files))
}

/// Read an archive back, start to end, and compare every chapter file in it
/// with the one on disk: a backup counts only once it has been read back.
/// Returns how many files it holds.
pub fn read_back(archive: &Path, root: &Path) -> Result<usize> {
    use std::io::Read;
    let mut tar = tar::Archive::new(GzDecoder::new(File::open(archive).with_context(|| format!("opening {}", archive.display()))?));
    let mut files = 0;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let inside = entry.path()?.into_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        // The log grows while the app runs; the chapters are what must match exactly.
        if inside.starts_with("chapters") && fs::read(root.join(&inside)).is_ok_and(|now| now != bytes) {
            bail!("{} in the backup is not what is on disk", inside.display());
        }
        files += 1;
    }
    if files == 0 {
        bail!("the backup is empty");
    }
    Ok(files)
}

/// Today's backup, if there is none yet: one archive a day in `dir`, read back
/// after writing, the newest `keep` kept. Returns the archive made, if one was.
pub fn daily_backup(root: &Path, dir: &Path, day: &str, keep: usize) -> Result<Option<PathBuf>> {
    let today = dir.join(format!("mr-forge-fire-{day}.tar.gz"));
    if today.exists() {
        return Ok(None);
    }
    let (path, _) = export(root, dir, day)?;
    if let Err(e) = read_back(&path, root) {
        let _ = fs::remove_file(&path);
        return Err(e.context("the backup could not be read back, so it was not kept"));
    }
    let mut all = backups(dir);
    all.reverse();
    for old in all.into_iter().skip(keep) {
        let _ = fs::remove_file(old);
    }
    Ok(Some(path))
}

/// The backups in `dir`, oldest first.
pub fn backups(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("mr-forge-fire-") && n.ends_with(".tar.gz")))
        .collect();
    all.sort();
    all
}

fn walk(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            out.extend(walk(&p)?);
        } else if p.is_file() {
            out.push(p);
        }
    }
    Ok(out)
}

/// Bring an archive back into a folder that holds no work yet. Nothing that
/// exists is ever overwritten: a folder with chapters or history is refused.
pub fn restore(archive: &Path, root: &Path) -> Result<usize> {
    let has = |name: &str| fs::read_dir(root.join(name)).is_ok_and(|mut d| d.next().is_some());
    if has("chapters") || has("log") {
        bail!("this computer already has chapters or study history; an export is only brought back into an empty app");
    }
    fs::create_dir_all(root)?;
    let mut tar = tar::Archive::new(GzDecoder::new(File::open(archive).with_context(|| format!("opening {}", archive.display()))?));
    let mut files = 0;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let inside = entry.path()?.into_owned();
        let top = inside.components().next().and_then(|c| c.as_os_str().to_str().map(str::to_string)).unwrap_or_default();
        // Only the learner's own parts, and never a path that climbs out of the folder.
        if !PARTS.contains(&top.as_str()) || !entry.header().entry_type().is_file() {
            continue;
        }
        if entry.unpack_in(root)? {
            files += 1;
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Workspace;

    #[test]
    fn an_export_holds_all_your_work_and_comes_back_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::open(&dir.path().join("data")).unwrap();
        ws.create_chapter("Ch One").unwrap();
        fs::write(ws.excerpt("ch-one"), "# Ch One\n\nA bus connects devices.\n").unwrap();
        fs::write(ws.mastery("ch-one"), "## Topics\n\n- What is a bus?\n").unwrap();
        fs::create_dir_all(ws.log_dir()).unwrap();
        fs::write(ws.log_dir().join("dev.jsonl"), "{\"x\":1}\n").unwrap();
        fs::write(ws.cards(), "## Front\n\nQ\n\n## Back\n\nA\n").unwrap();
        // The app's own files and scratch are left out.
        fs::write(ws.root.join("ANSWER.md"), "scratch").unwrap();
        fs::write(ws.root.join("hsts-storage.sqlite"), "x").unwrap();
        fs::write(ws.chapter_dir("ch-one").join(".MASTERY.md.tmp-1"), "half").unwrap();

        let (path, n) = export(&ws.root, &dir.path().join("out"), "2026-01-02").unwrap();
        assert!(path.ends_with("mr-forge-fire-2026-01-02.tar.gz"));
        assert!(n >= 4, "{n}");
        assert!(!dir.path().join("out/.mr-forge-fire-2026-01-02.part").exists());

        let back = dir.path().join("back");
        restore(&path, &back).unwrap();
        for rel in ["chapters/ch-one/EXCERPT.md", "chapters/ch-one/MASTERY.md", "log/dev.jsonl", "CARDS.md"] {
            assert_eq!(fs::read(ws.root.join(rel)).unwrap(), fs::read(back.join(rel)).unwrap(), "{rel}");
        }
        assert!(!back.join("ANSWER.md").exists() && !back.join("hsts-storage.sqlite").exists());
        assert!(!back.join("chapters/ch-one/.MASTERY.md.tmp-1").exists());
        // Work that is already there is never overwritten.
        assert!(restore(&path, &back).is_err());
    }

    #[test]
    fn a_daily_backup_is_read_back_and_old_ones_thinned() {
        let (src, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::create_dir_all(src.path().join("chapters/ch")).unwrap();
        fs::create_dir_all(src.path().join("history/texts")).unwrap();
        fs::write(src.path().join("chapters/ch/MASTERY.md"), "- a?\n").unwrap();
        fs::write(src.path().join("history/texts/abc"), "- a?\n").unwrap();
        for day in ["2026-01-01", "2026-01-02", "2026-01-03"] {
            assert!(daily_backup(src.path(), out.path(), day, 2).unwrap().is_some());
        }
        assert!(daily_backup(src.path(), out.path(), "2026-01-03", 2).unwrap().is_none(), "one a day");
        let kept = backups(out.path());
        assert_eq!(kept.len(), 2);
        assert!(kept[1].ends_with("mr-forge-fire-2026-01-03.tar.gz"));
        assert_eq!(read_back(&kept[1], src.path()).unwrap(), 2, "the history of versions is in the backup too");
        // A backup that no longer matches the chapters, or is cut short, is not trusted.
        fs::write(src.path().join("chapters/ch/MASTERY.md"), "- changed?\n").unwrap();
        assert!(read_back(&kept[1], src.path()).is_err());
        let bytes = fs::read(&kept[0]).unwrap();
        fs::write(&kept[0], &bytes[..bytes.len() / 2]).unwrap();
        assert!(read_back(&kept[0], src.path()).is_err());
    }
}
