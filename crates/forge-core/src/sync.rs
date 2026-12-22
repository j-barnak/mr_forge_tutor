//! Sync through git. The data folder is a repository; progress lives in
//! per-device log files, so two machines never touch the same file and a pull
//! always merges cleanly. Only text edited on two machines can conflict, and
//! then this machine's version stays in place and the other machine's version
//! is handed back to be kept in history: nothing is overwritten or lost, and
//! no conflict markers are ever left in a file.

use std::path::Path;

use anyhow::{bail, Context, Result};
use tokio::process::Command;

/// Kept out of the repository: the scratch answer, editor leftovers, local caches.
/// What never syncs. The second half is per-machine state: on macOS the settings
/// folder and the data folder are the same one, so those files sit beside the data.
const GITIGNORE: &str = "ANSWER.md\n*.swp\n*~\n.cache/\n.lock\n.*.tmp-*\nconfig.damaged.json\nhsts-storage.sqlite*\nmediakeys/\nstorage/\nWebKitCache/\nlocalstorage/\n# Per-machine state, never synced. On macOS the config and data dirs coincide,\n# so these can land in the data folder; keep them out of the shared repo.\ndevice\nvimrc\nhistory-moved\ndrafts/\n";
/// More per-machine state, kept out by this copy alone (`.git/info/exclude`), so
/// no two versions of the app ever disagree about the shared list over it.
const EXCLUDE: &str = "device\nvimrc\nhistory-moved\ndrafts/\nchapter\nsizes\npair-told\n";

/// The shared ignore list: everything this version needs, and whatever another
/// version or the learner added. Lines are only ever added, so two versions
/// of the app do not undo each other's list at every sync.
fn ignore_list(have: Option<&str>) -> Option<String> {
    let Some(have) = have else { return Some(GITIGNORE.to_string()) };
    let has = |line: &str| have.lines().any(|l| l.trim() == line);
    if GITIGNORE.lines().filter(|l| !l.starts_with('#')).all(has) {
        return None;
    }
    let mut out = GITIGNORE.to_string();
    for line in have.lines().filter(|l| !l.trim().is_empty() && !GITIGNORE.lines().any(|g| g == l.trim())) {
        out.push_str(line);
        out.push('\n');
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SyncReport {
    pub committed: bool,
    pub pulled: bool,
    pub pushed: bool,
    /// Plain-words problem, if any step did not complete.
    pub problem: Option<String>,
    /// Texts edited on both machines: (path in the data folder, the other
    /// machine's version). This machine's version is the one left in place.
    pub kept: Vec<(String, String)>,
}

impl SyncReport {
    pub fn summary(&self) -> String {
        if let Some(p) = &self.problem {
            return format!("sync: {p}");
        }
        match (self.pulled, self.pushed) {
            (true, true) => "synced".to_string(),
            (true, false) => "pulled; nothing to push".to_string(),
            (false, true) => "pushed".to_string(),
            (false, false) if self.committed => "saved locally (no remote set)".to_string(),
            _ => "up to date".to_string(),
        }
    }
}

const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

async fn git(root: &Path, args: &[&str]) -> Result<(bool, String)> {
    // A remote that never answers must not hold the app up for ever.
    let run = Command::new("git").args(args).current_dir(root).env("GIT_TERMINAL_PROMPT", "0").kill_on_drop(true).output();
    let Ok(out) = tokio::time::timeout(TIMEOUT, run).await else {
        return Ok((false, "the other end did not answer in time".to_string()));
    };
    let out = out.context("git is not installed or not on PATH")?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), text.trim().to_string()))
}

/// Like `git`, but stdout only and byte-for-byte (for file contents).
async fn git_raw(root: &Path, args: &[&str]) -> Result<(bool, String)> {
    let out = Command::new("git").args(args).current_dir(root).env("GIT_TERMINAL_PROMPT", "0").output().await.context("git is not installed or not on PATH")?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stdout).to_string()))
}

/// Whether this folder holds any study history yet.
fn has_progress(root: &Path) -> bool {
    std::fs::read_dir(root.join("log"))
        .map(|d| d.flatten().any(|f| f.metadata().map(|m| m.len() > 0).unwrap_or(false)))
        .unwrap_or(false)
}

pub async fn is_repo(root: &Path) -> bool {
    root.join(".git").exists()
}

/// Make the data folder a repository (first machine).
pub async fn init(root: &Path) -> Result<()> {
    if !is_repo(root).await {
        let (ok, out) = git(root, &["init", "-b", "main"]).await?;
        if !ok {
            bail!("git init failed: {out}");
        }
    }
    let ignore = root.join(".gitignore");
    if let Some(list) = ignore_list(std::fs::read_to_string(&ignore).ok().as_deref()) {
        crate::safe::write_atomic(&ignore, list)?;
    }
    let exclude = root.join(".git").join("info").join("exclude");
    if std::fs::read_to_string(&exclude).ok().as_deref() != Some(EXCLUDE) {
        let _ = std::fs::create_dir_all(root.join(".git").join("info"));
        let _ = std::fs::write(&exclude, EXCLUDE);
    }
    // Per-machine files an earlier version let in are taken out of what syncs,
    // and stay on this machine's disk.
    for name in ["device", "vimrc", "history-moved", "drafts", "chapter", "sizes", "pair-told"] {
        if root.join(name).exists() {
            let _ = git(root, &["rm", "-r", "-q", "--cached", "--ignore-unmatch", "--", name]).await;
        }
    }
    // Commits need an identity even on a machine with no global git config.
    for (key, value) in [("user.name", "Mr. Forge Fire"), ("user.email", "forge@localhost")] {
        let (has, _) = git(root, &["config", key]).await?;
        if !has {
            git(root, &["config", key, value]).await?;
        }
    }
    Ok(())
}

pub async fn remote(root: &Path) -> Option<String> {
    let (ok, out) = git(root, &["remote", "get-url", "origin"]).await.ok()?;
    (ok && !out.is_empty()).then_some(out)
}

pub async fn set_remote(root: &Path, url: &str) -> Result<()> {
    init(root).await?;
    let args: &[&str] =
        if remote(root).await.is_some() { &["remote", "set-url", "origin", url] } else { &["remote", "add", "origin", url] };
    let (ok, out) = git(root, args).await?;
    if !ok {
        bail!("could not set the remote: {out}");
    }
    Ok(())
}

/// Clone existing data onto a new machine. `root` must not exist or be empty.
pub async fn clone(url: &str, root: &Path) -> Result<()> {
    if root.exists() && std::fs::read_dir(root)?.next().is_some() {
        bail!("{} already has data in it; move it away first", root.display());
    }
    if let Some(parent) = root.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let target = root.to_string_lossy().to_string();
    let out = Command::new("git")
        .args(["clone", url, &target])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .await
        .context("git is not installed or not on PATH")?;
    if !out.status.success() {
        bail!("clone failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    init(root).await
}

/// Commit everything, then pull and push if a remote is set.
/// Clear what a sync that was cut short (crash, power cut) left behind.
/// The app holds the data lock, so nothing else is using the repository.
async fn recover(root: &Path) -> Result<()> {
    let dot = root.join(".git");
    for stale in ["index.lock", "HEAD.lock", "refs/heads/main.lock"] {
        let _ = std::fs::remove_file(dot.join(stale));
    }
    let merging = dot.join("MERGE_HEAD").exists();
    let aborted = !merging || git(root, &["merge", "--abort"]).await?.0;
    let (healthy, _) = git(root, &["status", "--porcelain"]).await?;
    if aborted && healthy {
        return Ok(());
    }
    // The index was cut off mid-write. Rebuild it from the last commit; the
    // files themselves are untouched, except that a half-done merge may have
    // left its conflict markers in a text, which then goes back to this
    // computer's last committed version (the other one is fetched again).
    let _ = std::fs::remove_file(dot.join("index"));
    for leftover in ["MERGE_HEAD", "MERGE_MSG", "MERGE_MODE", "AUTO_MERGE"] {
        let _ = std::fs::remove_file(dot.join(leftover));
    }
    git(root, &["reset"]).await?;
    if merging {
        let (_, changed) = git(root, &["diff", "--name-only"]).await?;
        for name in changed.lines().map(str::trim).filter(|n| !n.is_empty()) {
            let text = std::fs::read(root.join(name)).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
            let marked = text.lines().any(|l| l.starts_with("<<<<<<< ")) && text.lines().any(|l| l.starts_with(">>>>>>> "));
            if marked {
                git(root, &["checkout", "HEAD", "--", name]).await?;
            }
        }
    }
    Ok(())
}

pub async fn sync(root: &Path, device: &str) -> Result<SyncReport> {
    init(root).await?;
    recover(root).await?;
    let mut report = SyncReport::default();
    git(root, &["add", "-A"]).await?;
    let (clean, _) = git(root, &["diff", "--cached", "--quiet"]).await?;
    if !clean {
        let msg = format!("study progress from {device}");
        let (ok, out) = git(root, &["commit", "-m", &msg]).await?;
        if !ok {
            report.problem = Some(format!("could not commit: {out}"));
            return Ok(report);
        }
        report.committed = true;
    }
    if remote(root).await.is_none() {
        return Ok(report);
    }
    for attempt in 1..=3 {
        let (fetched, out) = git(root, &["fetch", "origin"]).await?;
        if !fetched {
            report.problem = Some(format!("could not reach the remote: {}", out.lines().last().unwrap_or("")));
            return Ok(report);
        }
        // A brand-new remote has no branch to merge yet.
        let (has_upstream, _) = git(root, &["rev-parse", "--verify", "origin/main"]).await?;
        if has_upstream {
            let (has_head, _) = git(root, &["rev-parse", "--verify", "HEAD"]).await?;
            let (related, _) = git(root, &["merge-base", "HEAD", "origin/main"]).await?;
            let (merged, out) = if has_head && !related && !has_progress(root) {
                // A fresh install joining progress made elsewhere: take it as it is.
                git(root, &["reset", "--hard", "origin/main"]).await?
            } else if has_head {
                git(root, &["merge", "--no-edit", "--allow-unrelated-histories", "origin/main"]).await?
            } else {
                git(root, &["reset", "--hard", "origin/main"]).await?
            };
            let mut out = out;
            if !merged {
                // Edited on both machines. Keep ours where the edits collide, and
                // hand the other version back so it can be kept in history.
                let (_, names) = git(root, &["diff", "--name-only", "--diff-filter=U"]).await?;
                git(root, &["merge", "--abort"]).await?;
                for name in names.lines().map(str::trim).filter(|n| !n.is_empty()) {
                    let (ok, theirs) = git_raw(root, &["show", &format!("origin/main:{name}")]).await?;
                    if ok {
                        report.kept.push((name.to_string(), theirs));
                    }
                }
                let (again, text) = git(root, &["merge", "--no-edit", "--allow-unrelated-histories", "-X", "ours", "origin/main"]).await?;
                if !again {
                    // What is left is a file removed on one side and edited on the
                    // other. The edited text wins: nothing written is thrown away.
                    git(root, &["add", "-A"]).await?;
                    let (settled, _) = git(root, &["commit", "--no-edit"]).await?;
                    if !settled {
                        git(root, &["merge", "--abort"]).await?;
                        report.kept.clear();
                        report.problem = Some(format!(
                            "this computer and another changed the same thing in a way that cannot be combined ({}). Nothing was changed here",
                            text.lines().find(|l| l.contains("CONFLICT")).unwrap_or("see git status")
                        ));
                        return Ok(report);
                    }
                }
                out = text;
            }
            report.pulled |= !out.contains("Already up to date");
        }
        let (ahead, _) = git(root, &["rev-parse", "--verify", "HEAD"]).await?;
        if ahead {
            let (pushed, out) = git(root, &["push", "-u", "origin", "HEAD:main"]).await?;
            if pushed {
                report.pushed = !out.contains("Everything up-to-date");
            } else if attempt < 3 && (out.contains("rejected") || out.contains("fetch first")) {
                // Another computer pushed in the meantime: take its changes and try again.
                continue;
            } else {
                report.problem = Some(format!("could not push: {}", out.lines().last().unwrap_or("")));
            }
        }
        break;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_sync_cut_short_recovers_on_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let remote = dir.path().join("remote.git");
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d).unwrap();
        }
        git(dir.path(), &["init", "--bare", "-b", "main", remote.to_str().unwrap()]).await.unwrap();
        std::fs::write(a.join("notes.md"), "one\n").unwrap();
        init(&a).await.unwrap();
        set_remote(&a, remote.to_str().unwrap()).await.unwrap();
        assert!(sync(&a, "a").await.unwrap().problem.is_none());
        init(&b).await.unwrap();
        set_remote(&b, remote.to_str().unwrap()).await.unwrap();
        assert!(sync(&b, "b").await.unwrap().problem.is_none());

        // Killed while git held its lock, with a merge half done and the index cut off.
        std::fs::write(a.join("notes.md"), "one\ntwo from a\n").unwrap();
        sync(&a, "a").await.unwrap();
        std::fs::write(b.join("notes.md"), "one\ntwo from b\n").unwrap();
        git(&b, &["add", "-A"]).await.unwrap();
        git(&b, &["commit", "-m", "b"]).await.unwrap();
        git(&b, &["fetch", "origin"]).await.unwrap();
        let (merged, _) = git(&b, &["merge", "--no-edit", "origin/main"]).await.unwrap();
        assert!(!merged && b.join(".git/MERGE_HEAD").exists());
        std::fs::write(b.join(".git/index.lock"), "").unwrap();
        let index = std::fs::read(b.join(".git/index")).unwrap();
        std::fs::write(b.join(".git/index"), &index[..index.len() / 2]).unwrap();

        let report = sync(&b, "b").await.unwrap();
        assert!(report.problem.is_none(), "{:?}", report.problem);
        // This machine's text stays; the other machine's version is handed back, not lost.
        assert_eq!(std::fs::read_to_string(b.join("notes.md")).unwrap(), "one\ntwo from b\n");
        assert_eq!(report.kept.len(), 1);
        assert!(report.kept[0].1.contains("two from a"));
        assert!(sync(&b, "b").await.unwrap().problem.is_none());
    }
    use crate::events::{Event, Log};

    async fn bare(dir: &Path) -> String {
        let remote = dir.join("remote.git");
        Command::new("git").args(["init", "--bare", "-b", "main"]).arg(&remote).output().await.unwrap();
        remote.to_string_lossy().to_string()
    }

    fn add_card(root: &Path, device: &str, key: &str) {
        let mut log = Log::open(&root.join("log"), device).unwrap();
        log.append(Event::CardAdded { key: key.into(), kind: "drill".into(), item: key.into(), tags: vec![], source: None })
            .unwrap();
    }

    #[tokio::test]
    async fn offline_keeps_working_and_catches_up_later() {
        let dir = tempfile::tempdir().unwrap();
        let url = bare(dir.path()).await;
        let a = dir.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        add_card(&a, "dev-a", "ch/D1");
        set_remote(&a, &url).await.unwrap();
        assert!(sync(&a, "dev-a").await.unwrap().pushed);

        // The remote cannot be reached: the work is saved here and the problem is named.
        set_remote(&a, dir.path().join("gone.git").to_str().unwrap()).await.unwrap();
        add_card(&a, "dev-a", "ch/D2");
        let r = sync(&a, "dev-a").await.unwrap();
        assert!(r.committed && !r.pushed, "{r:?}");
        assert!(r.problem.as_deref().is_some_and(|p| p.contains("could not reach")), "{r:?}");
        add_card(&a, "dev-a", "ch/D3");
        assert!(sync(&a, "dev-a").await.unwrap().problem.is_some());

        // Back online: everything made meanwhile arrives.
        set_remote(&a, &url).await.unwrap();
        let r = sync(&a, "dev-a").await.unwrap();
        assert!(r.problem.is_none() && r.pushed, "{r:?}");
        let b = dir.path().join("b");
        clone(&url, &b).await.unwrap();
        assert_eq!(Log::open(&b.join("log"), "dev-b").unwrap().events.len(), 3);
    }

    #[tokio::test]
    async fn another_computer_pushing_at_the_same_moment_is_absorbed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let url = bare(dir.path()).await;
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        add_card(&a, "dev-a", "ch/D1");
        set_remote(&a, &url).await.unwrap();
        sync(&a, "dev-a").await.unwrap();
        clone(&url, &b).await.unwrap();
        init(&b).await.unwrap();

        // B has a commit ready. Just as A pushes, B's push lands first (once).
        add_card(&b, "dev-b", "ch/D2");
        git(&b, &["add", "-A"]).await.unwrap();
        git(&b, &["commit", "-m", "b"]).await.unwrap();
        let hook = a.join(".git/hooks/pre-push");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, format!("#!/bin/sh\nif [ ! -e '{0}/raced' ]; then touch '{0}/raced'; unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE; git -C '{1}' push -q origin HEAD:main; fi\nexit 0\n", dir.path().display(), b.display())).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

        add_card(&a, "dev-a", "ch/D3");
        let r = sync(&a, "dev-a").await.unwrap();
        assert!(dir.path().join("raced").exists(), "the race did not happen");
        assert!(r.problem.is_none() && r.pulled && r.pushed, "{r:?}");
        assert_eq!(Log::open(&a.join("log"), "x").unwrap().events.len(), 3);
        sync(&b, "dev-b").await.unwrap();
        assert_eq!(Log::open(&b.join("log"), "x").unwrap().events.len(), 3);
    }

    #[tokio::test]
    async fn a_chapter_removed_on_one_machine_and_edited_on_another_is_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        let url = bare(dir.path()).await;
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(a.join("chapters/ch")).unwrap();
        std::fs::write(a.join("chapters/ch/MASTERY.md"), "- one\n").unwrap();
        set_remote(&a, &url).await.unwrap();
        sync(&a, "dev-a").await.unwrap();
        clone(&url, &b).await.unwrap();

        std::fs::remove_dir_all(a.join("chapters/ch")).unwrap();
        sync(&a, "dev-a").await.unwrap();
        std::fs::write(b.join("chapters/ch/MASTERY.md"), "- one\n- two, written on b\n").unwrap();
        let r = sync(&b, "dev-b").await.unwrap();
        assert!(r.problem.is_none(), "{r:?}");
        assert_eq!(std::fs::read_to_string(b.join("chapters/ch/MASTERY.md")).unwrap(), "- one\n- two, written on b\n");
    }

    #[tokio::test]
    async fn two_machines_merge_progress_without_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let url = bare(dir.path()).await;
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));

        // Machine A starts, studies, syncs.
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("ANSWER.md"), "scratch").unwrap();
        add_card(&a, "dev-a", "ch/D1");
        set_remote(&a, &url).await.unwrap();
        let r = sync(&a, "dev-a").await.unwrap();
        assert!(r.problem.is_none() && r.committed && r.pushed, "{r:?}");

        // Machine B clones and sees A's progress; the scratch answer did not travel.
        clone(&url, &b).await.unwrap();
        assert_eq!(Log::open(&b.join("log"), "dev-b").unwrap().events.len(), 1);
        assert!(!b.join("ANSWER.md").exists());

        // Both study offline, then sync in either order.
        add_card(&a, "dev-a", "ch/D2");
        add_card(&b, "dev-b", "ch/D3");
        assert!(sync(&b, "dev-b").await.unwrap().problem.is_none());
        let r = sync(&a, "dev-a").await.unwrap();
        assert!(r.problem.is_none() && r.pulled && r.pushed, "{r:?}");
        assert!(sync(&b, "dev-b").await.unwrap().problem.is_none());
        for root in [&a, &b] {
            assert_eq!(Log::open(&root.join("log"), "x").unwrap().events.len(), 3);
        }
        assert_eq!(sync(&a, "dev-a").await.unwrap().summary(), "up to date");
    }

    /// A chapter is its text and its topics: they travel as one.
    #[tokio::test]
    async fn a_chapter_travels_as_a_pair_and_its_text_unlocks_its_topics() {
        use crate::config::Workspace;
        let dir = tempfile::tempdir().unwrap();
        let url = bare(dir.path()).await;
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        let wa = Workspace::open(&a).unwrap();
        // Made on A as a pair, topics written, text not yet pasted.
        wa.create_chapter("Ch One").unwrap();
        std::fs::write(wa.mastery("ch-one"), "## Topics\n\n- What is a bus?\n").unwrap();
        set_remote(&a, &url).await.unwrap();
        sync(&a, "dev-a").await.unwrap();
        clone(&url, &b).await.unwrap();
        let wb = Workspace::open(&b).unwrap();
        // B has both halves of the chapter, and knows the text is missing: nothing to ask yet.
        assert!(wb.mastery("ch-one").exists() && wb.excerpt("ch-one").exists());
        assert_eq!(wb.without_text().into_iter().collect::<Vec<_>>(), vec!["ch-one"]);

        // The text is added on A; after a sync B can ask the chapter's topics.
        std::fs::write(wa.excerpt("ch-one"), "# Ch One\n\nA bus connects devices.\n").unwrap();
        sync(&a, "dev-a").await.unwrap();
        let r = sync(&b, "dev-b").await.unwrap();
        assert!(r.problem.is_none() && r.pulled, "{r:?}");
        assert!(wb.has_text("ch-one") && wb.without_text().is_empty());
        assert_eq!(std::fs::read(wa.excerpt("ch-one")).unwrap(), std::fs::read(wb.excerpt("ch-one")).unwrap());

        // The text edited on both: B keeps its own, A's version is handed back for history.
        std::fs::write(wa.excerpt("ch-one"), "# Ch One\n\nA bus connects devices. (a)\n").unwrap();
        std::fs::write(wb.excerpt("ch-one"), "# Ch One\n\nA bus connects devices. (b)\n").unwrap();
        sync(&a, "dev-a").await.unwrap();
        let r = sync(&b, "dev-b").await.unwrap();
        assert!(r.problem.is_none(), "{r:?}");
        assert_eq!(r.kept, vec![("chapters/ch-one/EXCERPT.md".to_string(), "# Ch One\n\nA bus connects devices. (a)\n".to_string())]);
        assert!(std::fs::read_to_string(wb.excerpt("ch-one")).unwrap().ends_with("(b)\n"));

        // Another computer sends topics whose text was emptied: they arrive, and are not askable.
        std::fs::write(wb.excerpt("ch-one"), "# Ch One\n").unwrap();
        sync(&b, "dev-b").await.unwrap();
        sync(&a, "dev-a").await.unwrap();
        assert!(wa.mastery("ch-one").exists());
        assert_eq!(wa.without_text().into_iter().collect::<Vec<_>>(), vec!["ch-one"]);
    }

    #[tokio::test]
    async fn text_edited_on_two_machines_keeps_both_versions() {
        let dir = tempfile::tempdir().unwrap();
        let url = bare(dir.path()).await;
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("GOALS.md"), "one\n").unwrap();
        std::fs::write(a.join("NOTES.md"), "shared\n").unwrap();
        set_remote(&a, &url).await.unwrap();
        sync(&a, "dev-a").await.unwrap();
        clone(&url, &b).await.unwrap();
        std::fs::write(a.join("GOALS.md"), "from a\n").unwrap();
        std::fs::write(a.join("NOTES.md"), "shared\nadded on a\n").unwrap();
        std::fs::write(b.join("GOALS.md"), "from b\n").unwrap();
        add_card(&a, "dev-a", "ch/D1");
        add_card(&b, "dev-b", "ch/D2");
        sync(&a, "dev-a").await.unwrap();
        let r = sync(&b, "dev-b").await.unwrap();
        // B's own text is untouched, A's version is handed back, and everything else merged.
        assert!(r.problem.is_none() && r.pulled && r.pushed, "{r:?}");
        assert_eq!(r.kept, vec![("GOALS.md".to_string(), "from a\n".to_string())]);
        assert_eq!(std::fs::read_to_string(b.join("GOALS.md")).unwrap(), "from b\n");
        assert_eq!(std::fs::read_to_string(b.join("NOTES.md")).unwrap(), "shared\nadded on a\n");
        assert_eq!(Log::open(&b.join("log"), "x").unwrap().events.len(), 2);
        // A then receives B's choice without a second conflict.
        let r = sync(&a, "dev-a").await.unwrap();
        assert!(r.problem.is_none() && r.kept.is_empty(), "{r:?}");
        assert_eq!(std::fs::read_to_string(a.join("GOALS.md")).unwrap(), "from b\n");
    }

    #[tokio::test]
    async fn a_fresh_install_joins_existing_progress_from_inside_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let url = bare(dir.path()).await;
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        // Machine A has history and has synced.
        crate::config::Workspace::open(&a).unwrap();
        add_card(&a, "dev-a", "ch/D1");
        std::fs::write(a.join("GOALS.md"), "# Drill goals\n\n## Goal g1 · mine\n").unwrap();
        set_remote(&a, &url).await.unwrap();
        assert!(sync(&a, "dev-a").await.unwrap().problem.is_none());
        // Machine B was opened once (skeleton files, a local-only commit), then pointed at the remote.
        crate::config::Workspace::open(&b).unwrap();
        assert!(sync(&b, "dev-b").await.unwrap().problem.is_none());
        set_remote(&b, &url).await.unwrap();
        let r = sync(&b, "dev-b").await.unwrap();
        assert!(r.problem.is_none() && r.pulled, "{r:?}");
        assert_eq!(Log::open(&b.join("log"), "dev-b").unwrap().events.len(), 1);
        assert!(std::fs::read_to_string(b.join("GOALS.md")).unwrap().contains("Goal g1"));
        // And from then on it is an ordinary two-way sync.
        add_card(&b, "dev-b", "ch/D2");
        assert!(sync(&b, "dev-b").await.unwrap().pushed);
        assert!(sync(&a, "dev-a").await.unwrap().pulled);
        assert_eq!(Log::open(&a.join("log"), "dev-a").unwrap().events.len(), 2);
    }

    #[tokio::test]
    async fn works_without_a_remote() {
        let dir = tempfile::tempdir().unwrap();
        add_card(dir.path(), "dev", "ch/D1");
        let r = sync(dir.path(), "dev").await.unwrap();
        assert_eq!(r.summary(), "saved locally (no remote set)");
    }

    #[test]
    fn the_ignore_list_only_grows() {
        // A new folder gets the whole list.
        assert_eq!(ignore_list(None).as_deref(), Some(GITIGNORE));
        // The list as this version writes it is left alone.
        assert_eq!(ignore_list(Some(GITIGNORE)), None);
        // So is one that holds more: another version's lines, or the learner's own.
        let more = format!("{GITIGNORE}notes-of-mine/\nfuture-cache/\n");
        assert_eq!(ignore_list(Some(&more)), None);
        // The list of 0.1.5 and earlier lacks the per-machine files: they are added, nothing is dropped.
        let old = "ANSWER.md\n*.swp\n*~\n.cache/\n.lock\n.*.tmp-*\nconfig.damaged.json\nhsts-storage.sqlite*\nmediakeys/\nstorage/\nWebKitCache/\nlocalstorage/\nnotes-of-mine/\n";
        let grown = ignore_list(Some(old)).unwrap();
        assert!(grown.starts_with(GITIGNORE) && grown.ends_with("notes-of-mine/\n"));
        for line in ["device", "vimrc", "history-moved", "drafts/"] {
            assert!(grown.lines().any(|l| l == line), "{line}");
        }
        assert_eq!(ignore_list(Some(&grown)), None);
    }

    /// macOS keeps settings and data in one folder: the per-machine files there
    /// must never reach another computer, where they would give two machines
    /// one name and one open chapter.
    #[tokio::test]
    async fn per_machine_files_beside_the_data_never_sync() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, bare) = (dir.path().join("a"), dir.path().join("b"), dir.path().join("remote.git"));
        git(dir.path(), &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]).await.unwrap();
        std::fs::create_dir_all(a.join("drafts")).unwrap();
        for (name, text) in [("device", "mac-1"), ("vimrc", "set nu"), ("history-moved", "1"), ("chapter", "io"), ("sizes", "{}"), ("pair-told", "1"), ("drafts/x", "unsaved"), ("GOALS.md", "goals")] {
            std::fs::write(a.join(name), text).unwrap();
        }
        // An earlier version had already let one of them in.
        init(&a).await.unwrap();
        git(&a, &["add", "-f", "vimrc"]).await.unwrap();
        git(&a, &["commit", "-q", "-m", "before"]).await.unwrap();
        set_remote(&a, bare.to_str().unwrap()).await.unwrap();
        sync(&a, "mac-1").await.unwrap();
        let (_, tracked) = git(&a, &["ls-files"]).await.unwrap();
        assert_eq!(tracked.lines().collect::<Vec<_>>(), [".gitignore", "GOALS.md"]);
        // Still on this machine's disk.
        assert_eq!(std::fs::read_to_string(a.join("vimrc")).unwrap(), "set nu");
        // Another computer, with its own per-machine files, joins and loses none of them.
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("device"), "linux-1").unwrap();
        std::fs::write(b.join("vimrc"), "set rnu").unwrap();
        set_remote(&b, bare.to_str().unwrap()).await.unwrap();
        sync(&b, "linux-1").await.unwrap();
        assert_eq!(std::fs::read_to_string(b.join("device")).unwrap(), "linux-1");
        assert_eq!(std::fs::read_to_string(b.join("vimrc")).unwrap(), "set rnu");
        assert_eq!(std::fs::read_to_string(b.join("GOALS.md")).unwrap(), "goals");
    }
}
