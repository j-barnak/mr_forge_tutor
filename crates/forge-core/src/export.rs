//! Everything you made, in one archive: chapters (text and topics), study
//! history, cards, goals and settings. A second backup that needs no sync.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};

/// What belongs to the learner. Anything else in the folder is the app's own.
const PARTS: [&str; 8] = ["chapters", "log", "history", "CARDS.md", "GOALS.md", "config.json", crate::vimrc::NAME, crate::todo::NAME];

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
                if n.contains(".tmp-") || n.strip_suffix(".swp").is_some() || n.ends_with('~') {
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
    // To the very end: an archive that lost even its last few bytes is not a whole one.
    std::io::copy(&mut tar.into_inner(), &mut std::io::sink()).with_context(|| format!("{} is cut short", archive.display()))?;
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

/// Whether the archive reads from its first byte to its last, checksum included.
fn whole(archive: &Path) -> Result<()> {
    let mut tar = tar::Archive::new(GzDecoder::new(File::open(archive).with_context(|| format!("opening {}", archive.display()))?));
    for entry in tar.entries()? {
        std::io::copy(&mut entry?, &mut std::io::sink())?;
    }
    std::io::copy(&mut tar.into_inner(), &mut std::io::sink()).with_context(|| format!("{} is cut short", archive.display()))?;
    Ok(())
}

/// Bring an archive back into a folder that holds no work yet. Nothing that
/// exists is ever overwritten: a folder with chapters or history is refused.
pub fn restore(archive: &Path, root: &Path) -> Result<usize> {
    let has = |name: &str| fs::read_dir(root.join(name)).is_ok_and(|mut d| d.next().is_some());
    if has("chapters") || has("log") {
        bail!("this computer already has chapters or study history; an export is only brought back into an empty app");
    }
    // Read to its end before anything is unpacked: a cut-off archive brings back nothing rather than a part.
    whole(archive)?;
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

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]
        /// Whatever the work holds (any bytes, any names, empty files, deep folders, cards with
        /// code, the Vim settings): an export brought back is the same, file for file and byte
        /// for byte, and a cut-off archive is refused rather than taken as whole.
        #[test]
        fn any_work_comes_back_from_an_export_byte_for_byte(
            files in proptest::collection::btree_map(
                ("(chapters|log|history)", proptest::collection::vec("[a-zA-Z0-9 _.é日-]{1,12}", 1..4)),
                proptest::collection::vec(proptest::prelude::any::<u8>(), 0..600),
                1..14,
            ),
            cards in "(## Front\n[ -~]{1,40}\n## Back\n```c\n[ -~\t]{0,40}\n```\n){0,3}",
            vimrc in "[ -~\n]{0,80}",
            cut in 1usize..400,
        ) {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("data");
            let mut written = std::collections::BTreeMap::new();
            for ((top, parts), bytes) in &files {
                let parts: Vec<String> = parts.iter().map(|p| p.trim().trim_matches('.').to_string()).filter(|p| !p.is_empty() && !p.ends_with('~') && p.strip_suffix(".swp").is_none() && !p.contains(".tmp-")).collect();
                if parts.is_empty() { continue; }
                let path = root.join(top).join(parts.join("/"));
                // A name already used as a folder (or the other way round) is not a file that can exist.
                if path.is_dir() || fs::create_dir_all(path.parent().unwrap()).is_err() || fs::write(&path, bytes).is_err() { continue; }
                written.insert(path.strip_prefix(&root).unwrap().to_path_buf(), bytes.clone());
            }
            for (name, text) in [("CARDS.md", &cards), (crate::vimrc::NAME, &vimrc)] {
                fs::create_dir_all(&root).unwrap();
                fs::write(root.join(name), text).unwrap();
                written.insert(PathBuf::from(name), text.clone().into_bytes());
            }
            // What is there is what counts: a system may keep a name differently from how it
            // was asked for (Windows drops a trailing space, and folds upper and lower case).
            let listing = |base: &Path| {
                let mut all = std::collections::BTreeMap::new();
                for name in PARTS {
                    let at = base.join(name);
                    if at.is_dir() {
                        for f in walk(&at).unwrap() { all.insert(f.strip_prefix(base).unwrap().to_path_buf(), fs::read(&f).unwrap()); }
                    } else if at.is_file() {
                        all.insert(PathBuf::from(name), fs::read(&at).unwrap());
                    }
                }
                all
            };
            drop(written);
            let written = listing(&root);
            // Scratch files beside the work are not part of it.
            // (In a folder no generated name can be: those have no `+`.)
            fs::create_dir_all(root.join("chapters/x+y")).unwrap();
            fs::write(root.join("chapters/x+y/.MASTERY.md.tmp-1"), "half").unwrap();
            let (archive, n) = export(&root, &dir.path().join("out"), "t").unwrap();
            proptest::prop_assert_eq!(n, written.len());
            proptest::prop_assert_eq!(read_back(&archive, &root).unwrap(), n);
            let back = dir.path().join("back");
            proptest::prop_assert_eq!(restore(&archive, &back).unwrap(), n);
            proptest::prop_assert_eq!(listing(&back), written);
            // Nothing that exists is overwritten by a second restore.
            if back.join("chapters").is_dir() || back.join("log").is_dir() {
                proptest::prop_assert!(restore(&archive, &back).is_err());
            }
            // An archive cut short is not read back as a whole one.
            let bytes = fs::read(&archive).unwrap();
            let short = dir.path().join("short.tar.gz");
            fs::write(&short, &bytes[..bytes.len().saturating_sub(cut).max(1)]).unwrap();
            proptest::prop_assert!(read_back(&short, &root).is_err());
            let nowhere = dir.path().join("nowhere");
            proptest::prop_assert!(restore(&short, &nowhere).is_err());
            proptest::prop_assert!(!nowhere.join("chapters").exists() && !nowhere.join("CARDS.md").exists(), "part of a cut-off archive was unpacked");
        }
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
