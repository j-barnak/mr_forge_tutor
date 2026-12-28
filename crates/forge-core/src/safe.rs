//! Writing that cannot leave a half-written file, a lock so two copies of the
//! app never write the same data, and a local history of earlier saves.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use std::fmt::Write as _;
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub at: DateTime<Utc>,
    /// Where it came from: `saved`, `before restore`, `other computer`.
    pub note: String,
    /// The kept text itself. The file is named after the checksum of what is in it.
    pub path: PathBuf,
    pub hash: String,
    /// Which computer kept it.
    pub device: String,
}

/// One line of a history list: this text was that, then.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
struct Kept {
    at: DateTime<Utc>,
    name: String,
    hash: String,
    note: String,
}

/// What a check of the history found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// Versions on record.
    pub versions: usize,
    /// Versions whose text is missing or no longer matches its checksum: (name, when).
    pub damaged: Vec<(String, DateTime<Utc>)>,
}

/// Every version of every text that was ever saved, kept for good.
///
/// It lives inside the data folder, so it travels with sync and is on every
/// computer. Two things make it hard to lose and easy to trust:
/// - a text is stored once, in a file named after its SHA-256 checksum, and is
///   never changed afterwards, so any damage shows as a name that no longer
///   matches (`check`);
/// - what was kept when is an append-only list per computer, so two computers
///   never write the same file and nothing is ever rewritten.
pub struct History {
    dir: PathBuf,
    device: String,
}

pub fn checksum(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes()).iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
}

impl History {
    pub fn new(dir: PathBuf, device: &str) -> Self {
        Self { dir, device: device.to_string() }
    }

    fn object(&self, hash: &str) -> PathBuf {
        self.dir.join("texts").join(hash)
    }

    /// Every record from every computer, oldest first.
    fn records(&self) -> Vec<(Kept, String)> {
        let mut out = Vec::new();
        let mut files: Vec<PathBuf> = fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
        files.sort();
        for file in files {
            let device = file.file_stem().map_or_default(|s| s.to_string_lossy().to_string());
            let bytes = fs::read(&file).unwrap_or_default();
            for line in String::from_utf8_lossy(&bytes).lines() {
                if let Ok(k) = serde_json::from_str::<Kept>(line) {
                    out.push((k, device.clone()));
                }
            }
        }
        out.sort_by(|a, b| (a.0.at, &a.0.hash).cmp(&(b.0.at, &b.0.hash)));
        out
    }

    /// Versions of `name`, newest first.
    pub fn list(&self, name: &str) -> Vec<Version> {
        let mut out: Vec<Version> = self
            .records()
            .into_iter()
            .filter(|(k, _)| k.name == name)
            .map(|(k, device)| Version { at: k.at, note: k.note, path: self.object(&k.hash), hash: k.hash, device })
            .collect();
        out.reverse();
        out
    }

    /// The text of a version, only if it is exactly what was kept.
    pub fn read(&self, v: &Version) -> Option<String> {
        fs::read_to_string(&v.path).ok().filter(|t| checksum(t) == v.hash)
    }

    /// The newest version of `name` that can still be read back exactly.
    pub fn latest(&self, name: &str) -> Option<(Version, String)> {
        self.list(name).into_iter().find_map(|v| self.read(&v).map(|t| (v, t)))
    }

    /// Keep `text` as a version of `name`, unless it is what was kept last.
    /// Blank text is never kept: there is nothing to get back.
    pub fn keep(&self, name: &str, text: &str, note: &str, at: DateTime<Utc>) -> Result<bool> {
        if text.trim().is_empty() {
            return Ok(false);
        }
        let hash = checksum(text);
        let last = self.list(name).into_iter().next();
        let object = self.object(&hash);
        let stored = fs::read_to_string(&object).is_ok_and(|t| t == text);
        if last.is_some_and(|v| v.hash == hash) && stored {
            return Ok(false);
        }
        // The text first, then the record of it: a crash in between leaves a text nobody points to, never a record of nothing.
        if !stored {
            write_atomic(&object, text)?;
        }
        let kept = Kept { at, name: name.to_string(), hash, note: note.to_string() };
        append_line(&self.dir.join(format!("{}.jsonl", self.device)), &serde_json::to_string(&kept)?)?;
        Ok(true)
    }

    /// Read every kept text back and compare it with its checksum.
    pub fn check(&self) -> Checked {
        let records = self.records();
        let mut seen: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::default();
        let mut out = Checked { versions: records.len(), damaged: vec![] };
        for (k, _) in records {
            let ok = *seen.entry(k.hash.clone()).or_insert_with(|| fs::read_to_string(self.object(&k.hash)).is_ok_and(|t| checksum(&t) == k.hash));
            if !ok {
                out.damaged.push((k.name, k.at));
            }
        }
        out
    }

    /// Take in versions from the older history that lived on this computer only
    /// (`<folder per text>/<stamp>_<note>.md`). Returns how many were new.
    pub fn adopt(&self, old: &Path) -> usize {
        let mut n = 0;
        for folder in fs::read_dir(old).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
            // The folder is the text's name with its slashes flattened: chapters_<slug>_<FILE>.md.
            let flat = folder.file_name().to_string_lossy().to_string();
            let Some(name) = flat.strip_prefix("chapters_").and_then(|r| r.rsplit_once('_')).map(|(slug, file)| format!("chapters/{slug}/{file}")) else { continue };
            let mut files: Vec<PathBuf> = fs::read_dir(folder.path()).into_iter().flatten().flatten().map(|e| e.path()).collect();
            files.sort();
            for path in files {
                let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
                let (stamp, note) = stem.split_once('_').unwrap_or((&stem, "saved"));
                let Ok(at) = DateTime::parse_from_str(&format!("{stamp} +0000"), "%Y%m%dT%H%M%S%3f %z") else { continue };
                let Ok(text) = fs::read_to_string(&path) else { continue };
                let hash = checksum(&text);
                if self.list(&name).iter().any(|v| v.hash == hash) {
                    continue;
                }
                n += usize::from(self.keep(&name, &text, &note.replace('-', " "), at.with_timezone(&Utc)).is_ok_and(|kept| kept));
            }
        }
        n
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
    fn history_keeps_every_distinct_version_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let h = History::new(dir.path().to_path_buf(), "this");
        let t0 = Utc::now();
        assert!(h.keep("ch", "v1", "saved", t0).unwrap());
        assert!(!h.keep("ch", "v1", "saved", t0 + Duration::seconds(1)).unwrap(), "same text is not kept twice");
        assert!(!h.keep("ch", "  \n", "saved", t0 + Duration::seconds(2)).unwrap(), "blank is never kept");
        for i in 2..=40 {
            h.keep("ch", &format!("v{i}"), "other computer", t0 + Duration::seconds(i)).unwrap();
        }
        // Going back to an earlier text is a version of its own; the text is stored once.
        assert!(h.keep("ch", "v1", "before restore", t0 + Duration::seconds(50)).unwrap());
        let list = h.list("ch");
        assert_eq!(list.len(), 41, "nothing is ever pruned");
        assert_eq!(h.read(&list[0]).unwrap(), "v1");
        assert_eq!(h.read(&list[1]).unwrap(), "v40");
        assert_eq!(list[1].note, "other computer");
        assert_eq!(h.read(&list[40]).unwrap(), "v1");
        assert_eq!(fs::read_dir(dir.path().join("texts")).unwrap().count(), 40);
        assert_eq!(h.list("other").len(), 0);
        assert_eq!(h.check(), Checked { versions: 41, damaged: vec![] });
    }

    #[test]
    fn damage_to_a_kept_version_is_found_and_never_handed_back() {
        let dir = tempfile::tempdir().unwrap();
        let h = History::new(dir.path().to_path_buf(), "this");
        let t0 = Utc::now();
        h.keep("ch", "the good older text", "saved", t0).unwrap();
        h.keep("ch", "the newest text", "saved", t0 + Duration::seconds(1)).unwrap();
        let newest = h.list("ch")[0].clone();
        // A bit flips on disk, or the file is cut short.
        fs::write(&newest.path, "the newest tex").unwrap();
        assert_eq!(h.read(&newest), None);
        assert_eq!(h.check().damaged, vec![("ch".to_string(), newest.at)]);
        assert_eq!(h.latest("ch").unwrap().1, "the good older text", "the newest version that is whole");
        // Saving that text again repairs the store.
        assert!(h.keep("ch", "the newest text", "saved", t0 + Duration::seconds(2)).unwrap());
        assert_eq!(h.check().damaged.len(), 0);
    }

    #[test]
    fn two_computers_keep_history_side_by_side() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (History::new(dir.path().to_path_buf(), "a"), History::new(dir.path().to_path_buf(), "b"));
        let t0 = Utc::now();
        a.keep("ch", "from a", "saved", t0).unwrap();
        b.keep("ch", "from b", "saved", t0 + Duration::seconds(1)).unwrap();
        let list = a.list("ch");
        assert_eq!(list.iter().map(|v| v.device.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert!(dir.path().join("a.jsonl").exists() && dir.path().join("b.jsonl").exists(), "each computer appends to its own list");
        // A list cut off mid-line by a crash loses only that line.
        let mut f = OpenOptions::new().append(true).open(dir.path().join("a.jsonl")).unwrap();
        f.write_all(b"{\"at\":\"2026-").unwrap();
        drop(f);
        a.keep("ch", "after the crash", "saved", t0 + Duration::seconds(2)).unwrap();
        assert_eq!(a.list("ch").len(), 3);
    }

    #[test]
    fn the_older_history_of_one_computer_is_taken_in_once() {
        let (old, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let folder = old.path().join("chapters_my-chapter_MASTERY.md");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("20260101T120000000_saved.md"), "- first?\n").unwrap();
        fs::write(folder.join("20260102T120000000_before-restore.md"), "- second?\n").unwrap();
        let h = History::new(dir.path().to_path_buf(), "this");
        assert_eq!(h.adopt(old.path()), 2);
        assert_eq!(h.adopt(old.path()), 0);
        let list = h.list("chapters/my-chapter/MASTERY.md");
        assert_eq!((list.len(), list[0].note.as_str(), list[0].at.format("%Y-%m-%d").to_string()), (2, "before restore", "2026-01-02".to_string()));
    }
}
