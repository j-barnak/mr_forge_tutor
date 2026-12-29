//! What confuses the learner about a chapter, written down in depth.
//!
//! One file beside the chapter's topics and text. Each confusion is a bullet at
//! the left edge, `- [ ] why does ...`, and everything under it up to the next
//! such bullet belongs to it: more lines, indented notes, code. A confusion is
//! open (`[ ]`, or a plain `- `), parked (`[~]`: set aside on purpose) or
//! resolved (`[x]`). Whatever else is in the file is left exactly as it is.

use std::collections::{BTreeMap, BTreeSet};

/// The file's name in a chapter's folder.
pub const NAME: &str = "CONFUSIONS.md";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Open,
    Parked,
    Resolved,
}

impl Status {
    const fn mark(self) -> &'static str {
        match self {
            Self::Open => " ",
            Self::Parked => "~",
            Self::Resolved => "x",
        }
    }
}

/// One confusion: its first line without the mark, the lines under it, and where it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub status: Status,
    pub head: String,
    pub body: Vec<String>,
    /// The line it starts on, counted from 0.
    pub line: usize,
}

/// A bullet at the left edge: its status and its words.
fn bullet(line: &str) -> Option<(Status, &str)> {
    let rest = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).or_else(|| (line == "-").then_some(""))?;
    let marked = |mark: &str, status| rest.strip_prefix(mark).map(|words| (status, words.trim()));
    marked("[ ]", Status::Open)
        .or_else(|| marked("[]", Status::Open))
        .or_else(|| marked("[x]", Status::Resolved))
        .or_else(|| marked("[X]", Status::Resolved))
        .or_else(|| marked("[~]", Status::Parked))
        .or_else(|| Some((Status::Open, rest.trim())))
}

/// Every confusion in the file, in order. A bullet inside a code block is code, not a confusion.
#[must_use]
pub fn parse(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut in_code = false;
    for (n, line) in text.lines().enumerate() {
        let fence = line.trim_start().starts_with("```");
        if !in_code && !fence {
            if let Some((status, head)) = bullet(line) {
                items.push(Item { status, head: head.to_string(), body: Vec::new(), line: n });
                continue;
            }
        }
        if fence {
            in_code = !in_code;
        }
        if let Some(item) = items.last_mut() {
            item.body.push(line.to_string());
        }
    }
    for item in &mut items {
        while item.body.last().is_some_and(|l| l.trim().is_empty()) {
            item.body.pop();
        }
    }
    items
}

/// How many are open, parked and resolved. A bullet with no words is not counted.
#[must_use]
pub fn counts(text: &str) -> (usize, usize, usize) {
    parse(text).iter().filter(|i| !blank(i)).fold((0, 0, 0), |(o, p, r), i| match i.status {
        Status::Open => (o + 1, p, r),
        Status::Parked => (o, p + 1, r),
        Status::Resolved => (o, p, r + 1),
    })
}

fn blank(item: &Item) -> bool {
    item.head.is_empty() && item.body.iter().all(|l| l.trim().is_empty())
}

/// The confusions still open, each as one piece of text: what the tutor is told.
#[must_use]
pub fn open(text: &str) -> Vec<String> {
    parse(text)
        .into_iter()
        .filter(|i| i.status == Status::Open && !blank(i))
        .map(|i| if i.body.is_empty() { i.head } else { format!("{}\n{}", i.head, i.body.join("\n")) })
        .collect()
}

/// The file with one more open confusion at the end. Line breaks in the words become
/// spaces; nothing already there changes.
#[must_use]
pub fn add(text: &str, words: &str) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return text.to_string();
    }
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("- [ ] ");
    out.push_str(&words);
    out.push('\n');
    out
}

/// The file with the `n`th confusion (counted from 1, blank bullets skipped) given
/// that status. Only its mark changes. `None` when there is no such confusion.
#[must_use]
pub fn set(text: &str, n: usize, status: Status) -> Option<String> {
    let item = parse(text).into_iter().filter(|i| !blank(i)).nth(n.checked_sub(1)?)?;
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let line = lines.get_mut(item.line)?;
    let lead = &line[..2.min(line.len())];
    *line = format!("{}[{}] {}", if lead.len() == 2 { lead } else { "- " }, status.mark(), item.head);
    Some(lines.join("\n"))
}

/// The file with the `n`th confusion resolved and what settled it written under it,
/// in the learner's own words. `None` when there is no such confusion or no words.
#[must_use]
pub fn resolve(text: &str, n: usize, settled: &str) -> Option<String> {
    let words = settled.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return None;
    }
    let item = parse(text).into_iter().filter(|i| !blank(i)).nth(n.checked_sub(1)?)?;
    let marked = set(text, n, Status::Resolved)?;
    let mut lines: Vec<String> = marked.split('\n').map(str::to_string).collect();
    // Under everything already written there, so the thinking stays in order.
    lines.insert(item.line + 1 + item.body.len(), format!("  Settled: {words}"));
    Some(lines.join("\n"))
}

/// What identifies a confusion across two computers: its first line, however it is spaced or cased.
fn key(head: &str) -> String {
    head.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn render(status: Status, head: &str, body: &[String], out: &mut Vec<String>) {
    out.push(format!("- [{}] {head}", status.mark()).trim_end().to_string());
    out.extend(body.iter().cloned());
}

/// Two files changed on two computers, as one.
///
/// Every confusion of this one in its
/// order, then the other's that are not here. Resolved on either is resolved; parked
/// on either, and resolved on neither, is parked. Where both wrote under the same
/// confusion, the other's lines that are not here are added under ours. No line of
/// either is dropped.
#[must_use]
pub fn merge(ours: &str, theirs: &str) -> String {
    let (mine, other) = (parse(ours), parse(theirs));
    // The furthest any copy of a confusion has come, on either computer, and all that was written under it.
    let mut status: BTreeMap<String, Status> = BTreeMap::new();
    let mut under: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for item in mine.iter().chain(&other) {
        let k = key(&item.head);
        let s = status.entry(k.clone()).or_insert(item.status);
        *s = (*s).max(item.status);
        let lines = under.entry(k).or_default();
        // A body is taken whole if none of it is here yet, so code keeps its fences;
        // otherwise only its lines that are missing are added.
        let new: Vec<String> = item.body.iter().filter(|l| l.trim().is_empty() || !lines.iter().any(|h| h.trim() == l.trim())).cloned().collect();
        if new.iter().any(|l| !l.trim().is_empty()) {
            if new.len() == item.body.len() || lines.is_empty() {
                lines.extend(item.body.iter().cloned());
            } else {
                lines.extend(new.into_iter().filter(|l| !l.trim().is_empty()));
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    // What stands above the first confusion: ours, then the other's lines that are not here.
    let top = |text: &str, items: &[Item]| -> Vec<String> {
        let end = items.first().map_or_else(|| text.lines().count(), |i| i.line);
        text.lines().take(end).map(str::to_string).collect()
    };
    let head = top(ours, &mine);
    out.extend(head.iter().cloned());
    for line in top(theirs, &other) {
        if !line.trim().is_empty() && !head.iter().any(|h| h.trim() == line.trim()) {
            out.push(line);
        }
    }
    let mut done: BTreeSet<String> = BTreeSet::new();
    for item in mine.iter().chain(&other) {
        let k = key(&item.head);
        if done.insert(k.clone()) {
            render(status[&k], &item.head, &under[&k], &mut out);
        }
    }
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// A resolved confusion as a topic to be asked again later, so that what was worked
/// out is not lost: it names what was confusing and asks for what settles it.
#[must_use]
pub fn as_topic(head: &str) -> String {
    // One line, and nothing in it that the topics would read as a tag or as code.
    let words = head.replace(['#', '`'], "").split_whitespace().collect::<Vec<_>>().join(" ");
    let words = words.trim_end_matches(['?', '.', '!', ' ']);
    format!("- This once confused me: “{words}”. What settles it, and why was it confusing?")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_confusion_is_a_bullet_and_all_that_is_written_under_it() {
        let text = "# What I do not get\n\n- [ ] Why is the page table walked twice?\n  I expected one walk.\n\n  ```c\n  - not a confusion\n  walk(pt);\n  ```\n- plain bullets are open too\n- [~] parked: needs chapter 9\n- [x] What a TLB miss costs\n  Settled by section 3.\n- \n";
        let items = parse(text);
        assert_eq!(items.iter().map(|i| (i.status, i.head.as_str())).collect::<Vec<_>>(), [
            (Status::Open, "Why is the page table walked twice?"),
            (Status::Open, "plain bullets are open too"),
            (Status::Parked, "parked: needs chapter 9"),
            (Status::Resolved, "What a TLB miss costs"),
            (Status::Open, ""),
        ]);
        assert_eq!(items[0].body, ["  I expected one walk.", "", "  ```c", "  - not a confusion", "  walk(pt);", "  ```"]);
        assert_eq!(counts(text), (2, 1, 1), "the empty bullet is not a confusion");
        assert_eq!(open(text).len(), 2);
        assert!(open(text)[0].contains("walk(pt);"), "the tutor is told all of it");
        assert_eq!(counts(""), (0, 0, 0));
        assert_eq!(counts("Only some notes.\n"), (0, 0, 0));
    }

    #[test]
    fn adding_and_settling_change_one_line_only() {
        let text = "Notes first.\n- [ ] one\n  under one\n- two\n";
        let more = add(text, "  three\nwith a break ");
        assert_eq!(more, format!("{text}- [ ] three with a break\n"));
        assert_eq!(add(text, "  "), text);
        assert_eq!(add("no newline", "x"), "no newline\n- [ ] x\n");
        assert_eq!(set(text, 2, Status::Resolved).unwrap(), "Notes first.\n- [ ] one\n  under one\n- [x] two\n");
        assert_eq!(set(text, 1, Status::Parked).unwrap(), "Notes first.\n- [~] one\n  under one\n- two\n");
        assert_eq!(set(&set(text, 1, Status::Resolved).unwrap(), 1, Status::Open).unwrap(), text);
        assert_eq!(set(text, 0, Status::Resolved), None);
        assert_eq!(set(text, 3, Status::Resolved), None);
    }

    #[test]
    fn resolving_writes_what_settled_it_under_the_confusion() {
        let text = "- [ ] one\n  a guess\n\n- [ ] two\n";
        assert_eq!(resolve(text, 1, " it is  the second walk ").unwrap(), "- [x] one\n  a guess\n  Settled: it is the second walk\n\n- [ ] two\n");
        assert_eq!(resolve(text, 2, "because").unwrap(), "- [ ] one\n  a guess\n\n- [x] two\n  Settled: because\n");
        assert_eq!(resolve(text, 2, "  "), None, "not without the learner's own words");
        assert_eq!(resolve(text, 3, "x"), None);
    }

    #[test]
    fn two_computers_end_with_every_confusion_and_the_furthest_status() {
        let a = "Top note.\n- [ ] why A\n  my guess\n- [x] why B\n";
        let b = "- [~] Why  a\n  their guess\n- [ ] why B\n- [ ] why C\n  ```\n  - code\n  ```\n";
        let m = merge(a, b);
        assert_eq!(m, "Top note.\n- [~] why A\n  my guess\n  their guess\n- [x] why B\n- [ ] why C\n  ```\n  - code\n  ```\n");
        assert_eq!(merge(&m, b), m);
        assert_eq!(merge(&m, a), m);
        assert_eq!(merge(a, a), a);
        assert_eq!(merge("", b), merge(b, ""));
    }

    #[test]
    fn a_settled_confusion_becomes_exactly_one_topic() {
        let topic = as_topic("Why is `x` #shadowed  here?");
        assert_eq!(topic, "- This once confused me: “Why is x shadowed here”. What settles it, and why was it confusing?");
        let doc = crate::mastery::parse(&format!("- First?\n{topic}\n"));
        assert_eq!(doc.topics.len(), 2);
        assert_eq!(doc.topics[1].tags.len(), 0);
    }

    fn line() -> impl Strategy<Value = String> {
        prop_oneof![
            "[a-z]{1,6}( [a-z]{1,6}){0,3}".prop_map(|w| format!("- [ ] {w}")),
            "[a-z]{1,6}( [a-z]{1,6}){0,2}".prop_map(|w| format!("- {w}")),
            "[a-z]{1,6}".prop_map(|w| format!("- [x] {w}")),
            "[a-z]{1,6}".prop_map(|w| format!("- [~] {w}")),
            "[a-z]{1,6}".prop_map(|w| format!("* {w}")),
            "[a-z ]{1,12}".prop_map(|w| format!("  {w}")),
            "[a-z]{1,8}".prop_map(|w| format!("  - {w}")),
            Just("  ```\n  - in code\n- also in code\n  ```".to_string()),
            Just(String::new()),
            Just("-".to_string()),
            "[A-Za-z ]{1,12}".prop_map(|w| format!("# {w}")),
            "[a-z]{1,8}".prop_map(|w| format!("loose {w}")),
        ]
    }
    fn file() -> impl Strategy<Value = String> {
        proptest::collection::vec(line(), 0..14).prop_map(|l| if l.is_empty() { String::new() } else { l.join("\n") + "\n" })
    }
    /// Every line that carries words, without the mark a status puts on it.
    fn words(text: &str) -> BTreeSet<String> {
        let mut in_code = false;
        text.lines()
            .filter_map(|l| {
                let fence = l.trim_start().starts_with("```");
                let out = if in_code || fence { l.trim().to_string() } else { bullet(l).map_or_else(|| l.trim().to_string(), |(_, w)| format!("\u{1}{}", key(w))) };
                if fence {
                    in_code = !in_code;
                }
                (!out.is_empty() && out != "\u{1}").then_some(out)
            })
            .collect()
    }
    fn statuses(text: &str) -> BTreeMap<String, Status> {
        let mut out = BTreeMap::new();
        for i in parse(text).into_iter().filter(|i| !blank(i)) {
            let s = out.entry(key(&i.head)).or_insert(i.status);
            *s = (*s).max(i.status);
        }
        out
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 1500, ..ProptestConfig::default() })]
        // Reading the file accounts for every line once: nothing is counted twice and nothing is skipped.
        #[test]
        fn every_line_belongs_to_the_top_or_to_one_confusion(text in file()) {
            let items = parse(&text);
            let total = text.lines().count();
            for (i, item) in items.iter().enumerate() {
                let end = items.get(i + 1).map_or(total, |n| n.line);
                prop_assert!(item.line < end);
                prop_assert!(item.body.len() < end - item.line);
                let lines: Vec<&str> = text.lines().collect();
                for (k, b) in item.body.iter().enumerate() {
                    prop_assert_eq!(b.as_str(), lines[item.line + 1 + k]);
                }
            }
            let (o, p, r) = counts(&text);
            prop_assert_eq!(o + p + r, items.iter().filter(|i| !blank(i)).count());
            prop_assert_eq!(open(&text).len(), o);
        }

        // Adding one confusion adds one open confusion and leaves every earlier byte alone.
        #[test]
        fn adding_never_disturbs_what_is_there(text in file(), new in "[a-z]{1,8}( [a-z]{1,8}){0,3}") {
            let more = add(&text, &new);
            prop_assert!(more.starts_with(text.trim_end_matches('\n')));
            let (before, after) = (counts(&text), counts(&more));
            prop_assert_eq!((before.0 + 1, before.1, before.2), after);
            prop_assert_eq!(parse(&more).last().map(|i| i.head.clone()), Some(new));
        }

        // Settling, parking or reopening one confusion changes that one mark and nothing else.
        #[test]
        fn a_status_change_touches_one_confusion(text in file(), n in 1usize..8, to in 0usize..3) {
            let to = [Status::Open, Status::Parked, Status::Resolved][to];
            let real: Vec<Item> = parse(&text).into_iter().filter(|i| !blank(i)).collect();
            match set(&text, n, to) {
                None => prop_assert!(n > real.len()),
                Some(new) => {
                    let after: Vec<Item> = parse(&new).into_iter().filter(|i| !blank(i)).collect();
                    prop_assert_eq!(after.len(), real.len());
                    for (k, (a, b)) in real.iter().zip(&after).enumerate() {
                        prop_assert_eq!(&a.head, &b.head);
                        prop_assert_eq!(&a.body, &b.body);
                        prop_assert_eq!(b.status, if k + 1 == n { to } else { a.status });
                    }
                    prop_assert_eq!(new.lines().count(), text.lines().count());
                    prop_assert_eq!(text.lines().zip(new.lines()).filter(|(a, b)| a != b).count() <= 1, true);
                    prop_assert_eq!(set(&new, n, to), Some(new), "doing it twice is doing it once");
                }
            }
        }

        // Resolving one confusion marks that one, adds one line under it, and moves nothing else.
        #[test]
        fn resolving_adds_one_line_and_changes_one_mark(text in file(), n in 1usize..8, why in "[a-z]{1,8}( [a-z]{1,8}){0,4}") {
            let real: Vec<Item> = parse(&text).into_iter().filter(|i| !blank(i)).collect();
            match resolve(&text, n, &why) {
                None => prop_assert!(n > real.len()),
                Some(new) => {
                    let after: Vec<Item> = parse(&new).into_iter().filter(|i| !blank(i)).collect();
                    prop_assert_eq!(after.len(), real.len());
                    for (k, (a, b)) in real.iter().zip(&after).enumerate() {
                        prop_assert_eq!(&a.head, &b.head);
                        if k + 1 == n {
                            prop_assert_eq!(b.status, Status::Resolved);
                            let mut want = a.body.clone();
                            want.push(format!("  Settled: {why}"));
                            prop_assert_eq!(&b.body, &want);
                        } else {
                            prop_assert_eq!(b.status, a.status);
                            prop_assert_eq!(&a.body, &b.body);
                        }
                    }
                    prop_assert_eq!(new.lines().count(), text.lines().count() + 1);
                }
            }
        }

        // Two computers, any two files: nothing either wrote is gone, no confusion goes
        // backwards, both orders agree on what is settled, and merging again changes nothing.
        #[test]
        fn merging_loses_nothing_and_settles(a in file(), b in file()) {
            let ab = merge(&a, &b);
            let ba = merge(&b, &a);
            let (wa, wb, wab) = (words(&a), words(&b), words(&ab));
            for w in wa.iter().chain(&wb) {
                prop_assert!(wab.contains(w), "lost {:?} from\n{}\n---\n{}\n=>\n{}", w, a, b, ab);
            }
            let (sa, sb, sab) = (statuses(&a), statuses(&b), statuses(&ab));
            for (k, s) in sa.iter().chain(&sb) {
                prop_assert!(sab[k] >= *s, "{k} went backwards");
            }
            for (k, s) in &sab {
                prop_assert_eq!(Some(*s), sa.get(k).copied().max(sb.get(k).copied()), "a status came from nowhere");
            }
            prop_assert_eq!(&sab, &statuses(&ba), "the two computers disagree");
            prop_assert_eq!(words(&ba), wab);
            prop_assert_eq!(&merge(&ab, &b), &ab, "merging again changed something");
            prop_assert_eq!(&merge(&ab, &a), &ab);
            prop_assert_eq!(&merge(&ab, &ab), &ab);
            // Each confusion is there once.
            let heads: Vec<String> = parse(&ab).iter().filter(|i| !blank(i)).map(|i| key(&i.head)).collect();
            prop_assert_eq!(heads.iter().collect::<BTreeSet<_>>().len(), heads.len());
        }

        // Three computers, merged in any order, agree on every confusion and its status.
        #[test]
        fn three_computers_agree_whatever_the_order(a in file(), b in file(), c in file()) {
            let x = merge(&merge(&a, &b), &c);
            let y = merge(&a, &merge(&b, &c));
            let z = merge(&merge(&c, &a), &b);
            prop_assert_eq!(statuses(&x), statuses(&y));
            prop_assert_eq!(statuses(&x), statuses(&z));
            prop_assert_eq!(words(&x), words(&y));
            prop_assert_eq!(words(&x), words(&z));
        }

        // Whatever the confusion says, it becomes one topic, with no tag and no code read into it.
        #[test]
        fn any_confusion_becomes_one_topic(head in "\\PC{0,40}") {
            let doc = crate::mastery::parse(&format!("- Before?\n{}\n- After?\n", as_topic(&head)));
            prop_assert_eq!(doc.topics.len(), 3);
            prop_assert_eq!(doc.topics[1].tags.len(), 0);
            prop_assert_eq!(doc.topics[2].text.as_str(), "After?");
        }
    }

    /// What one of two computers does next.
    #[derive(Debug, Clone)]
    enum Step {
        Write(usize, String),
        Under(usize, usize, String),
        Mark(usize, usize, usize),
        Sync(usize),
    }

    fn step() -> impl Strategy<Value = Step> {
        prop_oneof![
            3 => (0usize..2, "[a-z]{2,6}").prop_map(|(w, t)| Step::Write(w, t)),
            2 => (0usize..2, 0usize..4, "[a-z]{2,6}").prop_map(|(w, n, t)| Step::Under(w, n, t)),
            2 => (0usize..2, 0usize..4, 0usize..3).prop_map(|(w, n, s)| Step::Mark(w, n, s)),
            3 => (0usize..2).prop_map(Step::Sync),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 30, ..ProptestConfig::default() })]
        // Two computers write confusions for the same chapter, go deeper under them, settle,
        // park and reopen them, and sync whenever they like, through real git. When both have
        // synced they hold the same file, every line either wrote is in it, and it is in git.
        #[test]
        fn confusions_written_on_two_computers_end_as_one_list_with_nothing_lost(steps in proptest::collection::vec(step(), 1..16)) {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async {
                let dir = tempfile::tempdir().unwrap();
                let remote = dir.path().join("remote.git");
                crate::sync::git(dir.path(), &["init", "-q", "--bare", "-b", "main", remote.to_str().unwrap()]).await.unwrap();
                let roots = [dir.path().join("a"), dir.path().join("b")];
                let file = |w: usize| roots[w].join("chapters").join("one").join(NAME);
                for (w, root) in roots.iter().enumerate() {
                    std::fs::create_dir_all(file(w).parent().unwrap()).unwrap();
                    std::fs::write(root.join("chapters").join("one").join("MASTERY.md"), "- A topic?\n").unwrap();
                    crate::sync::set_remote(root, remote.to_str().unwrap()).await.unwrap();
                }
                let read = |w: usize| std::fs::read_to_string(file(w)).unwrap_or_default();
                let sync = |w: usize| {
                    let (root, path) = (roots[w].clone(), file(w));
                    async move {
                        let report = crate::sync::sync_with(&root, ["a", "b"][w], |t| t.trim().is_empty()).await.unwrap();
                        assert_eq!(report.problem, None);
                        // What the app does with the other side of a collision.
                        for (name, theirs) in &report.kept {
                            if name.ends_with(&format!("/{NAME}")) {
                                let ours = std::fs::read_to_string(&path).unwrap_or_default();
                                std::fs::write(&path, merge(&ours, theirs)).unwrap();
                            }
                        }
                    }
                };
                let mut written: Vec<String> = Vec::new();
                for (k, s) in steps.iter().enumerate() {
                    match s {
                        Step::Write(w, t) => {
                            let words = format!("{t} {k}");
                            std::fs::write(file(*w), add(&read(*w), &words)).unwrap();
                            written.push(words);
                        }
                        Step::Under(w, n, t) => {
                            let now = read(*w);
                            if let Some(item) = parse(&now).get(*n) {
                                let line = format!("  {t} under {k}");
                                let mut lines: Vec<String> = now.lines().map(str::to_string).collect();
                                lines.insert(item.line + 1, line.clone());
                                std::fs::write(file(*w), lines.join("\n") + "\n").unwrap();
                                written.push(line.trim().to_string());
                            }
                        }
                        Step::Mark(w, n, to) => {
                            if let Some(new) = set(&read(*w), n + 1, [Status::Open, Status::Parked, Status::Resolved][*to]) {
                                std::fs::write(file(*w), new).unwrap();
                            }
                        }
                        Step::Sync(w) => sync(*w).await,
                    }
                }
                // What a collision merged is sent by the sync after it: a few rounds settle it
                // (more when each had the other's change to take in turn), and then nothing moves.
                for round in 0..8 {
                    sync(0).await;
                    sync(1).await;
                    if round >= 2 && read(0) == read(1) {
                        break;
                    }
                }
                let settled = (read(0), read(1));
                sync(0).await;
                sync(1).await;
                assert_eq!((read(0), read(1)), settled, "the list kept changing after both computers agreed");
                let (a, b) = (read(0), read(1));
                assert_eq!(a, b, "the two computers hold different confusions");
                for line in &written {
                    assert!(a.contains(line.as_str()), "lost {line:?} from\n{a}");
                }
                let heads: Vec<String> = parse(&a).iter().map(|i| key(&i.head)).collect();
                assert_eq!(heads.iter().collect::<BTreeSet<_>>().len(), heads.len(), "a confusion is there twice:\n{a}");
                if !a.is_empty() {
                    let (_, saved) = crate::sync::git(&roots[0], &["show", &format!("origin/main:chapters/one/{NAME}")]).await.unwrap();
                    assert_eq!(saved.trim_end(), a.trim_end(), "what git holds is not what is on disk");
                }
                let before = a;
                sync(0).await;
                sync(1).await;
                assert_eq!(read(0), before, "it had not settled");
                assert_eq!(read(1), before);
            });
        }
    }

    /// The plainest possible account of a chapter's confusions, to check the real one against.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Model(Vec<(String, Status, Vec<String>)>);

    impl Model {
        fn of(text: &str) -> Self {
            Self(parse(text).into_iter().filter(|i| !blank(i)).map(|i| (i.head, i.status, i.body)).collect())
        }
    }

    /// Everything a learner can do to the list, from the prompt or in the pane.
    #[derive(Debug, Clone)]
    enum Op {
        Write(String),
        Deepen(usize, String),
        Code(usize),
        Set(usize, usize),
        Enter(usize),
        Resolve(usize, String),
        Blank,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            4 => "[a-z]{2,7}( [a-z]{2,7}){0,2}".prop_map(Op::Write),
            3 => (0usize..6, "[a-z]{2,7}( [a-z]{2,7}){0,2}").prop_map(|(n, t)| Op::Deepen(n, t)),
            1 => (0usize..6).prop_map(Op::Code),
            3 => (0usize..6, 0usize..3).prop_map(|(n, s)| Op::Set(n, s)),
            3 => (0usize..6).prop_map(Op::Enter),
            2 => (0usize..6, "[a-z]{2,7}( [a-z]{2,7}){0,2}").prop_map(|(n, t)| Op::Resolve(n, t)),
            1 => Just(Op::Blank),
        ]
    }

    const ALL: [Status; 3] = [Status::Open, Status::Parked, Status::Resolved];

    /// Apply one operation to the text as the app does, and to the model as plainly as can be.
    fn apply(text: &str, model: &mut Model, op: &Op, k: usize) -> String {
        // Lines typed in the pane under the `n`th confusion, at the end of what is there.
        let under = |text: &str, n: usize, lines: &[String]| -> Option<String> {
            let item = parse(text).into_iter().filter(|i| !blank(i)).nth(n)?;
            let mut all: Vec<String> = text.split('\n').map(str::to_string).collect();
            let at = item.line + 1 + item.body.len();
            for (j, l) in lines.iter().enumerate() {
                all.insert(at + j, l.clone());
            }
            Some(all.join("\n"))
        };
        match op {
            Op::Write(words) => {
                let words = format!("{words} {k}");
                model.0.push((words.clone(), Status::Open, Vec::new()));
                add(text, &words)
            }
            Op::Deepen(n, words) => {
                let line = format!("  {words}");
                under(text, *n, std::slice::from_ref(&line)).map_or_else(|| text.to_string(), |new| {
                    model.0[*n].2.push(line);
                    new
                })
            }
            Op::Code(n) => {
                // Code under a confusion, holding lines that look like bullets and headings.
                let lines = ["  ```".to_string(), "- [ ] not one".to_string(), "# nor this".to_string(), "  ```".to_string()];
                under(text, *n, &lines).map_or_else(|| text.to_string(), |new| {
                    model.0[*n].2.extend(lines);
                    new
                })
            }
            Op::Set(n, to) => set(text, n + 1, ALL[*to]).map_or_else(|| text.to_string(), |new| {
                model.0[*n].1 = ALL[*to];
                new
            }),
            Op::Enter(n) => {
                // What Enter does in the pane: one step on.
                let Some(now) = model.0.get(*n).map(|m| m.1) else { return text.to_string() };
                let next = match now {
                    Status::Open => Status::Resolved,
                    Status::Resolved => Status::Parked,
                    Status::Parked => Status::Open,
                };
                model.0[*n].1 = next;
                set(text, n + 1, next).unwrap()
            }
            Op::Resolve(n, why) => resolve(text, n + 1, why).map_or_else(|| text.to_string(), |new| {
                model.0[*n].1 = Status::Resolved;
                model.0[*n].2.push(format!("  Settled: {why}"));
                new
            }),
            // An empty bullet left behind while writing: not a confusion, and in nobody's way.
            Op::Blank => format!("{text}- \n"),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]
        // Any sequence of everything a learner can do, checked against the plain model after
        // every single step: what is listed, in what order, how far along, and every line under it.
        #[test]
        fn any_sequence_of_operations_matches_the_plain_model(ops in proptest::collection::vec(op(), 1..40)) {
            let (mut text, mut model) = (String::new(), Model(Vec::new()));
            for (k, op) in ops.iter().enumerate() {
                text = apply(&text, &mut model, op, k);
                prop_assert_eq!(&Model::of(&text), &model, "after step {} ({:?}):\n{}", k, op, text);
                let (o, p, r) = counts(&text);
                prop_assert_eq!(o, model.0.iter().filter(|m| m.1 == Status::Open).count());
                prop_assert_eq!(p, model.0.iter().filter(|m| m.1 == Status::Parked).count());
                prop_assert_eq!(r, model.0.iter().filter(|m| m.1 == Status::Resolved).count());
                // What the tutor is told is exactly the open ones, each with all that is under it.
                let told = open(&text);
                let want: Vec<&(String, Status, Vec<String>)> = model.0.iter().filter(|m| m.1 == Status::Open).collect();
                prop_assert_eq!(told.len(), want.len());
                for (t, m) in told.iter().zip(want) {
                    prop_assert!(t.starts_with(m.0.as_str()));
                    for line in &m.2 {
                        prop_assert!(t.contains(line.as_str()), "the tutor is not told {:?}", line);
                    }
                }
            }
        }

        // The same history lived on two computers that fall out of step: each does part of
        // it, in its own order, and they merge. Whatever the split and the order, nothing
        // written on either is gone and nothing is further back than either had it.
        #[test]
        fn any_split_of_the_work_across_two_computers_merges_whole(shared in proptest::collection::vec(op(), 0..10), mine in proptest::collection::vec(op(), 0..12), theirs in proptest::collection::vec(op(), 0..12)) {
            let (mut base, mut model) = (String::new(), Model(Vec::new()));
            for (k, op) in shared.iter().enumerate() {
                base = apply(&base, &mut model, op, k);
            }
            let (mut a, mut ma) = (base.clone(), model.clone());
            for (k, op) in mine.iter().enumerate() {
                a = apply(&a, &mut ma, op, 100 + k);
            }
            let (mut b, mut mb) = (base, model);
            for (k, op) in theirs.iter().enumerate() {
                b = apply(&b, &mut mb, op, 200 + k);
            }
            let (ab, ba) = (merge(&a, &b), merge(&b, &a));
            let (got, other) = (Model::of(&ab), Model::of(&ba));
            for side in [&ma, &mb] {
                for (head, status, body) in &side.0 {
                    let found = got.0.iter().find(|m| key(&m.0) == key(head));
                    prop_assert!(found.is_some(), "{:?} is gone", head);
                    let found = found.unwrap();
                    prop_assert!(found.1 >= *status, "{:?} went back from {:?} to {:?}", head, status, found.1);
                    for line in body.iter().filter(|l| !l.trim().is_empty()) {
                        prop_assert!(found.2.iter().any(|l| l.trim() == line.trim()), "{:?} lost the line {:?}:\n{}", head, line, ab);
                    }
                }
            }
            // Nothing that neither wrote, and the same on both computers.
            let heads = |m: &Model| m.0.iter().map(|x| (key(&x.0), x.1)).collect::<BTreeMap<_, _>>();
            prop_assert_eq!(heads(&got), heads(&other));
            let known: BTreeSet<String> = ma.0.iter().chain(&mb.0).map(|m| key(&m.0)).collect();
            prop_assert_eq!(got.0.iter().map(|m| key(&m.0)).collect::<BTreeSet<_>>(), known);
            prop_assert_eq!(&merge(&ab, &a), &ab);
            prop_assert_eq!(&merge(&ab, &b), &ab);
        }
    }

    /// Every ordering of `items`.
    fn orders<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
        if items.len() <= 1 {
            return vec![items.to_vec()];
        }
        let mut out = Vec::new();
        for i in 0..items.len() {
            let mut rest = items.to_vec();
            let first = rest.remove(i);
            for mut tail in orders(&rest) {
                tail.insert(0, first.clone());
                out.push(tail);
            }
        }
        out
    }

    #[test]
    fn every_status_change_from_every_status_at_every_place() {
        // Three confusions in every combination of statuses (27), each moved to every status (3) at each place (3).
        let mark = |s: Status| format!("- [{}] ", s.mark());
        let mut tried = 0;
        for a in ALL {
            for b in ALL {
                for c in ALL {
                    let text = format!("Top.\n{}one\n  under one\n{}two\n{}three\n  ```\n- [ ] code\n  ```\n", mark(a), mark(b), mark(c));
                    for n in 1..=3 {
                        for to in ALL {
                            let new = set(&text, n, to).unwrap();
                            let after = Model::of(&new);
                            let mut want = Model::of(&text);
                            want.0[n - 1].1 = to;
                            assert_eq!(after, want, "{a:?} {b:?} {c:?}: {n} to {to:?}");
                            assert_eq!(new.lines().count(), text.lines().count());
                            assert!(new.starts_with("Top.\n"));
                            tried += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(tried, 243);
    }

    #[test]
    fn every_order_of_the_same_changes_ends_the_same() {
        // Five changes that touch different things, in all 120 orders: one end state.
        type Change = Box<dyn Fn(&str) -> String>;
        let base = "- [ ] one\n- [ ] two\n- [ ] three\n";
        let changes: Vec<Change> = vec![
            Box::new(|t| set(t, 1, Status::Resolved).unwrap()),
            Box::new(|t| set(t, 2, Status::Parked).unwrap()),
            Box::new(|t| resolve(t, 3, "because").unwrap()),
            Box::new(|t| add(t, "four")),
            Box::new(|t| add(t, "five")),
        ];
        let mut ends = BTreeSet::new();
        let all = orders(&[0usize, 1, 2, 3, 4]);
        assert_eq!(all.len(), 120);
        for order in all {
            let mut text = base.to_string();
            for i in order {
                text = changes[i](&text);
            }
            let m = Model::of(&text);
            let mut shape: Vec<(String, Status, Vec<String>)> = m.0;
            shape.sort_by(|x, y| x.0.cmp(&y.0));
            ends.insert(format!("{shape:?}"));
        }
        assert_eq!(ends.len(), 1, "the order of unrelated changes mattered: {ends:#?}");
    }

    #[test]
    fn every_order_of_merging_four_computers_agrees() {
        // Four computers that each did something different to the same start, merged in all 24 orders.
        let base = "- [ ] one\n  first thought\n- [ ] two\n";
        let copies = [
            resolve(base, 1, "it was the cache").unwrap(),
            add(&set(base, 2, Status::Parked).unwrap(), "three"),
            base.replace("  first thought\n", "  first thought\n  second thought\n"),
            add(base, "Three"),
        ];
        let mut ends = BTreeSet::new();
        for order in orders(&[0usize, 1, 2, 3]) {
            let mut text = copies[order[0]].clone();
            for i in &order[1..] {
                text = merge(&text, &copies[*i]);
            }
            let m = Model::of(&text);
            assert_eq!(m.0.len(), 3, "{text}");
            let one = m.0.iter().find(|x| x.0 == "one").unwrap();
            assert_eq!(one.1, Status::Resolved);
            for line in ["  first thought", "  second thought", "  Settled: it was the cache"] {
                assert_eq!(one.2.iter().filter(|l| *l == line).count(), 1, "{line:?} in\n{text}");
            }
            assert_eq!(m.0.iter().find(|x| x.0 == "two").unwrap().1, Status::Parked);
            let mut shape: Vec<(String, Status, BTreeSet<String>)> = m.0.into_iter().map(|x| (key(&x.0), x.1, x.2.into_iter().collect())).collect();
            shape.sort();
            ends.insert(format!("{shape:?}"));
        }
        assert_eq!(ends.len(), 1, "the order of merging mattered: {ends:#?}");
    }
}
