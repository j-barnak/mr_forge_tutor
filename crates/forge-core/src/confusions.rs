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
}
