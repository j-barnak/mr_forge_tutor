//! Writing that cannot leave a half-written file, a lock so two copies of the
//! app never write the same data, and a local history of earlier saves.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Replace `path` with `bytes` in one step: the file is always either the old
/// content or the new, never a mix, even if the power goes mid-write.
pub fn write_atomic(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    let dir = path.parent().context("file has no folder")?;
    fs::create_dir_all(dir)?;
    let name = path.file_name().context("file has no name")?.to_string_lossy();
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    let result = (|| -> Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes.as_ref())?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        // The rename itself must reach the disk too.
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.with_context(|| format!("saving {}", path.display()))
}

/// Add one line to an append-only file and wait until it is on disk. If an
/// earlier crash left a torn last line, the new line starts on a fresh one.
pub fn append_line(path: &Path, line: &str) -> Result<()> {
    let torn = fs::read(path).is_ok_and(|b| !b.is_empty() && b.last() != Some(&b'\n'));
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    let mut out = String::with_capacity(line.len() + 2);
    if torn {
        out.push('\n');
    }
    out.push_str(line);
    out.push('\n');
    let before = f.metadata()?.len();
    let written = f.write_all(out.as_bytes()).and_then(|()| f.sync_data());
    if written.is_err() {
        // A line that only half fitted (full disk) is taken back out.
        let _ = f.set_len(before);
    }
    written.with_context(|| format!("writing {}", path.display()))
}

/// Held for as long as this process owns the data folder.
pub struct Lock(#[allow(dead_code)] File);

/// Take the data folder for this process. `None` means another copy of the
/// app has it open.
pub fn lock(root: &Path) -> Result<Option<Lock>> {
    fs::create_dir_all(root)?;
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(root.join(".lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(Lock(f))),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

/// One earlier version of a text.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub at: DateTime<Utc>,
    /// Where it came from: `saved`, `before restore`, `other computer`.
    pub note: String,
    pub path: PathBuf,
}

/// Earlier versions of texts, kept on this computer only.
pub struct History {
    dir: PathBuf,
    keep: usize,
}

impl History {
    pub fn new(dir: PathBuf) -> History {
        History { dir, keep: 20 }
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.dir.join(name.replace(['/', '\\'], "_"))
    }

    /// Versions of `name`, newest first.
    pub fn list(&self, name: &str) -> Vec<Version> {
        let mut out: Vec<Version> = fs::read_dir(self.folder(name))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let stem = path.file_stem()?.to_string_lossy().to_string();
                let (stamp, note) = stem.split_once('_').unwrap_or((&stem, "saved"));
                let at = DateTime::parse_from_str(&format!("{stamp} +0000"), "%Y%m%dT%H%M%S%3f %z").ok()?.with_timezone(&Utc);
                Some(Version { at, note: note.replace('-', " "), path })
            })
            .collect();
        out.sort_by(|a, b| b.at.cmp(&a.at));
        out
    }

    /// Keep `text` as a version of `name`, unless it is what was kept last.
    /// Blank text is never kept: there is nothing to get back.
    pub fn keep(&self, name: &str, text: &str, note: &str, at: DateTime<Utc>) -> Result<bool> {
        if text.trim().is_empty() {
            return Ok(false);
        }
        let versions = self.list(name);
        if versions.first().is_some_and(|v| fs::read_to_string(&v.path).is_ok_and(|t| t == text)) {
            return Ok(false);
        }
        let file = self.folder(name).join(format!("{}_{}.md", at.format("%Y%m%dT%H%M%S%3f"), note.replace(' ', "-")));
        write_atomic(&file, text)?;
        for old in versions.iter().skip(self.keep.saturating_sub(1)) {
            let _ = fs::remove_file(&old.path);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs only inside tests/robust.sh, which mounts a tiny filesystem at this path.
    #[test]
    fn a_full_disk_fails_loudly_and_keeps_what_was_there() {
        let Ok(dir) = std::env::var("FORGE_FULL_DISK_DIR") else { return };
        let dir = Path::new(&dir);
        let (text, log) = (dir.join("MASTERY.md"), dir.join("dev.jsonl"));
        write_atomic(&text, "- the topics as last saved\n").unwrap();
        append_line(&log, "{\"first\":1}").unwrap();
        // Fill what is left.
        let mut filler = fs::File::create(dir.join("filler")).unwrap();
        while filler.write_all(&[0u8; 4096]).is_ok() {}
        drop(filler);

        let big = "- a longer rewrite of the topics\n".repeat(400);
        assert!(write_atomic(&text, &big).is_err(), "a save that did not fit must say so");
        assert_eq!(fs::read_to_string(&text).unwrap(), "- the topics as last saved\n");
        assert!(append_line(&log, &"x".repeat(8192)).is_err(), "a log line that did not fit must say so");
        assert!(fs::read_to_string(&log).unwrap().starts_with("{\"first\":1}\n"));
        let leftovers: Vec<_> = fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".tmp-")).collect();
        assert!(leftovers.is_empty(), "no half-written temporary file is left behind");

        // Space comes back: saving works again and the log is still readable line by line.
        fs::remove_file(dir.join("filler")).unwrap();
        write_atomic(&text, &big).unwrap();
        append_line(&log, "{\"second\":2}").unwrap();
        let lines: Vec<String> = fs::read_to_string(&log).unwrap().lines().map(str::to_string).collect();
        assert_eq!(lines.first().map(String::as_str), Some("{\"first\":1}"));
        assert_eq!(lines.last().map(String::as_str), Some("{\"second\":2}"));
    }
    use chrono::Duration;

    #[test]
    fn atomic_write_replaces_whole_file_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub/a.md");
        write_atomic(&p, "one").unwrap();
        write_atomic(&p, "two").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "two");
        assert_eq!(fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_write_keeps_the_old_content() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        write_atomic(&p, "precious").unwrap();
        // A folder where the file should go makes the final rename fail.
        let blocked = dir.path().join("b.md");
        fs::create_dir_all(blocked.join("x")).unwrap();
        assert!(write_atomic(&blocked, "new").is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), "precious");
        assert!(!fs::read_dir(dir.path()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(".tmp-")));
    }

    #[test]
    fn append_recovers_from_a_torn_last_line() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("log.jsonl");
        append_line(&p, "{\"a\":1}").unwrap();
        // A crash mid-append: half a line and no newline.
        OpenOptions::new().append(true).open(&p).unwrap().write_all(b"{\"b\":").unwrap();
        append_line(&p, "{\"c\":3}").unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert_eq!(text.lines().collect::<Vec<_>>(), vec!["{\"a\":1}", "{\"b\":", "{\"c\":3}"]);
    }

    #[test]
    fn only_one_holder_of_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let first = lock(dir.path()).unwrap();
        assert!(first.is_some());
        assert!(lock(dir.path()).unwrap().is_none());
        drop(first);
        assert!(lock(dir.path()).unwrap().is_some());
    }

    #[test]
    fn history_keeps_distinct_versions_newest_first_and_prunes() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::new(dir.path().to_path_buf());
        h.keep = 3;
        let t0 = Utc::now();
        assert!(h.keep("ch", "v1", "saved", t0).unwrap());
        assert!(!h.keep("ch", "v1", "saved", t0 + Duration::seconds(1)).unwrap(), "same text is not kept twice");
        assert!(!h.keep("ch", "  \n", "saved", t0 + Duration::seconds(2)).unwrap(), "blank is never kept");
        for i in 2..=5 {
            h.keep("ch", &format!("v{i}"), "other computer", t0 + Duration::seconds(i)).unwrap();
        }
        let list = h.list("ch");
        assert_eq!(list.len(), 3);
        assert_eq!(fs::read_to_string(&list[0].path).unwrap(), "v5");
        assert_eq!(list[0].note, "other computer");
        assert_eq!(fs::read_to_string(&list[2].path).unwrap(), "v3");
        assert!(h.list("other").is_empty());
    }
}
