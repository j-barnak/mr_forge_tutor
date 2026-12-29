//! The learner's Vim settings, kept with the study data so they sync.
//!
//! They used to be this computer's alone (a file named `vimrc` beside the
//! settings, which every version keeps out of sync by that name). The shared
//! file has a name of its own, so older copies of the app neither see it nor
//! stand in its way.
//!
//! Rules, so nothing a learner wrote is ever dropped:
//! - This computer's earlier settings become the shared ones if none exist yet.
//! - The untouched starter text is never sent anywhere: it would only collide
//!   with real settings coming from another computer.
//! - When two computers both changed their settings, this computer's stay in
//!   use and the other's are added underneath, commented out.

use std::path::{Path, PathBuf};

use crate::safe::write_atomic;

/// The shared file, in the study folder.
pub const NAME: &str = "vimrc.vim";

const OTHER: &str = "\" ---- From another computer. Both had changed; yours above is in use. Uncomment what you want. ----";

pub fn path(root: &Path) -> PathBuf {
    root.join(NAME)
}

fn same(a: &str, b: &str) -> bool {
    a.trim() == b.trim()
}

/// Make sure the shared settings exist: this computer's earlier ones if it had
/// any of its own, else the starter. Never replaces settings that are there.
pub fn ensure(root: &Path, local: &Path, starter: &str, is_starter: impl Fn(&str) -> bool) -> PathBuf {
    let shared = path(root);
    if !shared.exists() {
        let own = std::fs::read_to_string(local).ok().filter(|t| !t.trim().is_empty() && !is_starter(t));
        let _ = write_atomic(&shared, own.as_deref().unwrap_or(starter));
    }
    shared
}

/// Both computers had changed their settings: this one's stay as they are and
/// the other's go underneath, commented out. Returns whether anything was added.
pub fn keep_other(root: &Path, theirs: &str, is_starter: impl Fn(&str) -> bool) -> bool {
    let shared = path(root);
    let ours = std::fs::read_to_string(&shared).unwrap_or_default();
    if theirs.trim().is_empty() || is_starter(theirs) || same(&ours, theirs) {
        return false;
    }
    // The other computer's file may itself carry an earlier block like this one: only its own part counts.
    let own_part = theirs.split(OTHER).next().unwrap_or(theirs).trim_end();
    if own_part.trim().is_empty() || same(ours.split(OTHER).next().unwrap_or(&ours), own_part) {
        return false;
    }
    // Line by line, and only what is not here already (in use, or set underneath
    // before): however often two computers collide there is one block, not a pile.
    // What the other computer had set underneath comes along too, so a line that
    // by now lives only there is not dropped.
    let have: std::collections::HashSet<&str> = ours.lines().map(str::trim).collect();
    let mut block = String::new();
    let mut theirs_block = false;
    for line in theirs.lines().map(str::trim_end) {
        if line.trim() == OTHER {
            theirs_block = true;
            continue;
        }
        let plain = if theirs_block { line.trim().strip_prefix('"').map_or(line, str::trim) } else { line.trim() };
        if plain.is_empty() {
            continue;
        }
        let quoted = format!("\" {plain}");
        if !have.contains(plain) && !have.contains(quoted.as_str()) && !block.lines().any(|l| l == quoted) {
            block.push_str(&quoted);
            block.push('\n');
        }
    }
    if block.is_empty() {
        return false;
    }
    let head = if ours.contains(OTHER) { String::new() } else { format!("\n{OTHER}\n") };
    write_atomic(&shared, format!("{}\n{head}{block}", ours.trim_end())).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::{set_remote, sync_with};

    const STARTER: &str = "\" starter\n\" set number\n";
    fn starter(t: &str) -> bool {
        same(t, STARTER)
    }

    struct Computer {
        root: PathBuf,
        local: PathBuf,
    }

    impl Computer {
        fn settings(&self) -> String {
            std::fs::read_to_string(path(&self.root)).unwrap_or_default()
        }
        /// What the app does around a sync.
        async fn sync(&self, name: &str) -> usize {
            let report = sync_with(&self.root, name, starter).await.unwrap();
            assert_eq!(report.problem, None);
            let mut added = report.joined.len();
            for (file, theirs) in &report.kept {
                if file == NAME {
                    added += usize::from(keep_other(&self.root, theirs, starter));
                }
            }
            ensure(&self.root, &self.local, STARTER, starter);
            added
        }
    }

    async fn two() -> (tempfile::TempDir, Computer, Computer) {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("remote.git");
        crate::sync::git(dir.path(), &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]).await.unwrap();
        let make = |n: &str| Computer { root: dir.path().join(n), local: dir.path().join(format!("{n}-local")).join("vimrc") };
        let (a, b) = (make("a"), make("b"));
        for c in [&a, &b] {
            std::fs::create_dir_all(&c.root).unwrap();
            std::fs::create_dir_all(c.local.parent().unwrap()).unwrap();
            std::fs::write(c.root.join("GOALS.md"), "goals").unwrap();
            set_remote(&c.root, bare.to_str().unwrap()).await.unwrap();
        }
        (dir, a, b)
    }

    #[tokio::test]
    async fn settings_written_on_one_computer_arrive_on_the_other() {
        let (_d, a, b) = two().await;
        // A had settings of its own from before they synced; B never touched its.
        std::fs::write(&a.local, "set number\ninoremap jk <Esc>\n").unwrap();
        ensure(&a.root, &a.local, STARTER, starter);
        ensure(&b.root, &b.local, STARTER, starter);
        assert_eq!(a.settings(), "set number\ninoremap jk <Esc>\n", "this computer's earlier settings became the shared ones");
        assert_eq!(b.settings(), STARTER);
        a.sync("a").await;
        assert_eq!(b.sync("b").await, 0);
        assert_eq!(b.settings(), "set number\ninoremap jk <Esc>\n", "they arrived, in place of the untouched starter");
        // The earlier per-computer file is still where it was.
        assert_eq!(std::fs::read_to_string(&a.local).unwrap(), "set number\ninoremap jk <Esc>\n");
        // A change on B goes back to A.
        std::fs::write(path(&b.root), "set number\ninoremap jk <Esc>\nset relativenumber\n").unwrap();
        b.sync("b").await;
        a.sync("a").await;
        assert!(a.settings().ends_with("set relativenumber\n"));
    }

    #[tokio::test]
    async fn an_untouched_starter_is_never_sent() {
        let (_d, a, b) = two().await;
        ensure(&a.root, &a.local, STARTER, starter);
        a.sync("a").await;
        let (_, tracked) = crate::sync::git(&a.root, &["ls-files"]).await.unwrap();
        assert!(!tracked.lines().any(|l| l == NAME), "{tracked}");
        assert_eq!(a.settings(), STARTER, "and it never left this computer's disk");
        b.sync("b").await;
        assert_eq!(b.settings(), STARTER);
    }

    #[tokio::test]
    async fn settings_changed_on_both_computers_lose_nothing() {
        let (_d, a, b) = two().await;
        std::fs::write(&a.local, "set number\n").unwrap();
        std::fs::write(&b.local, "set relativenumber\n\nnnoremap Q <Nop>\n").unwrap();
        ensure(&a.root, &a.local, STARTER, starter);
        ensure(&b.root, &b.local, STARTER, starter);
        a.sync("a").await;
        assert_eq!(b.sync("b").await, 1);
        let on_b = b.settings();
        assert!(on_b.starts_with("set relativenumber\n\nnnoremap Q <Nop>\n"), "B's own settings are still the ones in use: {on_b}");
        assert!(on_b.contains("\" set number\n") && on_b.contains("From another computer"), "A's are underneath, commented out: {on_b}");
        // Every line that takes effect is B's own.
        let active: Vec<&str> = on_b.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('"')).collect();
        assert_eq!(active, ["set relativenumber", "nnoremap Q <Nop>"]);
        // B's next sync sends the combined file; A receives it as it is, with no second collision and no growing pile.
        assert_eq!(b.sync("b").await, 0);
        assert_eq!(a.sync("a").await, 0);
        assert_eq!(a.settings(), on_b);
        assert_eq!(b.sync("b").await, 0);
        assert_eq!(b.settings(), on_b);
        assert_eq!(on_b.matches("From another computer").count(), 1);
    }

    #[tokio::test]
    async fn settings_changed_on_both_lose_nothing_when_both_have_study_history() {
        let (_d, a, b) = two().await;
        for (c, n) in [(&a, "a"), (&b, "b")] {
            std::fs::create_dir_all(c.root.join("log")).unwrap();
            std::fs::write(c.root.join("log").join(format!("{n}.jsonl")), "{}\n").unwrap();
        }
        std::fs::write(path(&a.root), "set number\n").unwrap();
        std::fs::write(path(&b.root), "set relativenumber\n").unwrap();
        a.sync("a").await;
        assert_eq!(b.sync("b").await, 1);
        assert!(b.settings().starts_with("set relativenumber\n") && b.settings().contains("\" set number\n"), "{}", b.settings());
        // Later, both change again, in different places of what is now one file: still
        // never spliced together. One stays in use, the other's line goes underneath.
        b.sync("b").await;
        a.sync("a").await;
        let shared = a.settings();
        std::fs::write(path(&a.root), format!("set scrolloff=3\n{shared}")).unwrap();
        std::fs::write(path(&b.root), format!("{shared}set ignorecase\n")).unwrap();
        for _ in 0..2 {
            a.sync("a").await;
            b.sync("b").await;
        }
        a.sync("a").await;
        assert_eq!(a.settings(), b.settings());
        assert!(a.settings().contains("\" set scrolloff=3") && a.settings().contains("set ignorecase"), "{}", a.settings());
    }

    #[tokio::test]
    async fn the_old_per_computer_file_still_never_syncs() {
        let (_d, a, b) = two().await;
        std::fs::write(a.root.join("vimrc"), "set nu").unwrap();
        ensure(&a.root, &a.local, STARTER, starter);
        std::fs::write(path(&a.root), "set number\n").unwrap();
        a.sync("a").await;
        b.sync("b").await;
        assert!(!b.root.join("vimrc").exists(), "an older version's file of that name stays on its own computer");
        assert_eq!(b.settings(), "set number\n");
    }

    #[tokio::test]
    async fn going_back_to_the_starter_does_not_take_settings_away_elsewhere() {
        let (_d, a, b) = two().await;
        std::fs::write(&a.local, "set number\n").unwrap();
        ensure(&a.root, &a.local, STARTER, starter);
        a.sync("a").await;
        b.sync("b").await;
        std::fs::write(path(&a.root), STARTER).unwrap();
        a.sync("a").await;
        b.sync("b").await;
        assert!(path(&a.root).exists() && path(&b.root).exists());
        assert_eq!(b.settings(), STARTER);
    }

    #[test]
    fn keeping_the_other_is_careful() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(path(dir.path()), "set number\n").unwrap();
        assert!(!keep_other(dir.path(), "set number\n", starter), "the same settings add nothing");
        assert!(!keep_other(dir.path(), STARTER, starter), "nor does a starter");
        assert!(!keep_other(dir.path(), "  \n", starter));
        assert!(keep_other(dir.path(), "set rnu\n", starter));
        assert!(!keep_other(dir.path(), "set rnu\n", starter), "the same other settings are not added twice");
        let text = std::fs::read_to_string(path(dir.path())).unwrap();
        assert!(text.starts_with("set number\n") && text.ends_with("\" set rnu\n"), "{text}");
    }

    /// What one computer does next, in a random history of two computers.
    #[derive(Debug, Clone, Copy)]
    enum Step {
        Settings(usize),
        Topics(usize),
        Text(usize),
        Sync(usize),
    }

    fn append(file: &Path, line: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut text = std::fs::read_to_string(file).unwrap_or_default();
        text.push_str(line);
        text.push('\n');
        std::fs::write(file, text).unwrap();
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig { cases: 24, ..proptest::prelude::ProptestConfig::default() })]
        // Whatever two computers write and whenever each syncs: once both have synced,
        // they hold the same Vim settings, topics and text, git tracks all three, and
        // every line either of them ever wrote is still there to be read.
        #[test]
        fn settings_and_chapters_written_anywhere_end_the_same_everywhere_with_nothing_lost(
            steps in proptest::collection::vec((0usize..4, 0usize..2), 1..14)
        ) {
            let steps: Vec<Step> = steps.into_iter().map(|(kind, who)| match kind {
                0 => Step::Settings(who),
                1 => Step::Topics(who),
                2 => Step::Text(who),
                _ => Step::Sync(who),
            }).collect();
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async {
                let (_d, a, b) = two().await;
                let (computers, names) = ([&a, &b], ["a", "b"]);
                let chapter = |c: &Computer, f: &str| c.root.join("chapters").join("one").join(f);
                for c in computers {
                    ensure(&c.root, &c.local, STARTER, starter);
                }
                // What a collision handed back, which the app files in the chapter's history.
                let mut history = String::new();
                let mut written: Vec<(String, &str)> = Vec::new();
                let sync = |c: &Computer, name: &'static str| {
                    let (root, local) = (c.root.clone(), c.local.clone());
                    async move {
                        let report = sync_with(&root, name, starter).await.unwrap();
                        assert_eq!(report.problem, None);
                        let mut kept = String::new();
                        for (file, theirs) in &report.kept {
                            if file == NAME { keep_other(&root, theirs, starter); } else { kept.push_str(theirs); }
                        }
                        ensure(&root, &local, STARTER, starter);
                        kept
                    }
                };
                for (n, step) in steps.iter().enumerate() {
                    match *step {
                        Step::Settings(w) => { let line = format!("set tabstop={n}{w}"); append(&path(&computers[w].root), &line); written.push((line, NAME)); }
                        Step::Topics(w) => { let line = format!("- topic {n} from {w}?"); append(&chapter(computers[w], "MASTERY.md"), &line); written.push((line, "MASTERY.md")); }
                        Step::Text(w) => { let line = format!("text {n} from {w}."); append(&chapter(computers[w], "EXCERPT.md"), &line); written.push((line, "EXCERPT.md")); }
                        Step::Sync(w) => history.push_str(&sync(computers[w], names[w]).await),
                    }
                }
                // What a collision set underneath is sent by the sync after it, so settling takes a few rounds.
                for w in [0, 1, 0, 1, 0, 1] {
                    history.push_str(&sync(computers[w], names[w]).await);
                }
                assert_eq!(a.settings(), b.settings(), "the Vim settings differ");
                for f in ["MASTERY.md", "EXCERPT.md"] {
                    assert_eq!(std::fs::read_to_string(chapter(&a, f)).ok(), std::fs::read_to_string(chapter(&b, f)).ok(), "{f} differs");
                }
                let (_, tracked) = crate::sync::git(&a.root, &["ls-files"]).await.unwrap();
                let (_, status) = crate::sync::git(&a.root, &["status", "--porcelain"]).await.unwrap();
                // An untouched starter is the one thing that stays out, by design.
                let unsaved = status.lines().filter(|l| !(starter(&a.settings()) && l.ends_with(NAME))).count();
                assert_eq!(unsaved, 0, "something is not saved in git: {status}");
                let all = format!("{}{}{}{history}", a.settings(), std::fs::read_to_string(chapter(&a, "MASTERY.md")).unwrap_or_default(), std::fs::read_to_string(chapter(&a, "EXCERPT.md")).unwrap_or_default());
                for (line, file) in &written {
                    assert!(all.contains(line.as_str()), "lost: {line}\n{all}");
                    let name = if *file == NAME { NAME.to_string() } else { format!("chapters/one/{file}") };
                    assert!(tracked.lines().any(|l| l == name), "{name} is not in git: {tracked}");
                    let (_, saved) = crate::sync::git(&a.root, &["show", &format!("origin/main:{name}")]).await.unwrap();
                    assert_eq!(saved.trim_end(), std::fs::read_to_string(a.root.join(&name)).unwrap().trim_end(), "what git holds of {name} is not what is on disk");
                }
                // One more round changes nothing: it has settled.
                let before = (a.settings(), b.settings());
                history.push_str(&sync(&a, "a").await);
                history.push_str(&sync(&b, "b").await);
                assert_eq!(before, (a.settings(), b.settings()));
            });
        }
    }
}
