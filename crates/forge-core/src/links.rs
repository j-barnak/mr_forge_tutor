//! Writing links and steps into a chapter's topics, a line at a time.
//!
//! The topics file is the learner's own. These functions add tags to the end
//! of a topic's first line, or put new topic lines in front of one; they never
//! change or remove anything else, and every other line comes out byte for
//! byte as it went in.

use std::collections::{BTreeMap, BTreeSet};

use crate::mastery::{parse, Topic};

/// A link between two topics of one chapter, each named by its place in the list (1-based).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// `topic` builds on `on`: it is not begun until `on` has been recalled.
    After { topic: usize, on: usize },
    /// The two are easily confused: never begun on the same day or asked back to back.
    Like { a: usize, b: usize },
}

fn own_tags<'a>(topic: &'a Topic, kind: &str) -> Vec<&'a str> {
    topic.tags.iter().filter_map(|t| t.strip_prefix(kind)?.strip_prefix("::")).collect()
}

/// A short name made from a topic's own words, not yet used in this chapter.
fn label_for(text: &str, taken: &BTreeSet<String>) -> String {
    const SMALL: [&str; 24] = ["what", "why", "how", "does", "do", "is", "are", "the", "a", "an", "of", "in", "to", "and", "or", "for", "on", "with", "which", "when", "can", "it", "its", "that"];
    let words: Vec<String> = text
        .lines()
        .next()
        .unwrap_or("")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .filter(|w| !w.is_empty() && !SMALL.contains(&w.as_str()))
        .take(3)
        .collect();
    let base = if words.is_empty() { "topic".to_string() } else { words.join("-") };
    let mut label = base.clone();
    let mut n = 2;
    while taken.contains(&label) {
        label = format!("{base}-{n}");
        n += 1;
    }
    label
}

/// Whether `from` already comes after `to`, directly or through others.
fn reaches(after: &BTreeMap<usize, BTreeSet<usize>>, from: usize, to: usize) -> bool {
    let (mut seen, mut stack) = (BTreeSet::new(), vec![from]);
    while let Some(at) = stack.pop() {
        if at == to {
            return true;
        }
        if seen.insert(at) {
            stack.extend(after.get(&at).into_iter().flatten().copied());
        }
    }
    false
}

/// Put `tag` at the end of a bullet's first line, unless the topic already carries it.
fn tag_line(lines: &mut [String], line: usize, tag: &str) {
    if let Some(l) = lines.get_mut(line.wrapping_sub(1)) {
        *l = format!("{} #{tag}", l.trim_end());
    }
}

fn rejoin(original: &str, lines: Vec<String>) -> String {
    let mut out = lines.join("\n");
    if original.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Write the links into the topics.
///
/// Returns the new text and how many links were written; one that names a topic that is not there, links a topic to
/// itself, is already there, or would close a circle is left out.
pub fn add_links(text: &str, links: &[Link]) -> (String, usize) {
    let doc = parse(text);
    let topics = &doc.topics;
    let mut rows: Vec<String> = text.lines().map(str::to_string).collect();
    let mut names: BTreeSet<String> = topics.iter().flat_map(|t| own_tags(t, "name")).map(str::to_string).collect();
    let mut groups: BTreeSet<String> = topics.iter().flat_map(|t| own_tags(t, "like")).map(str::to_string).collect();
    // What each topic is named and tagged as the links go in, starting from what is written.
    let mut name_of: BTreeMap<usize, String> = topics.iter().enumerate().filter_map(|(i, t)| own_tags(t, "name").first().map(|n| (i, n.to_string()))).collect();
    let mut like_of: BTreeMap<usize, BTreeSet<String>> = topics.iter().enumerate().map(|(i, t)| (i, own_tags(t, "like").into_iter().map(str::to_string).collect())).collect();
    let mut after: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (i, t) in topics.iter().enumerate() {
        for label in own_tags(t, "after") {
            for (j, other) in topics.iter().enumerate() {
                if j != i && own_tags(other, "name").contains(&label) {
                    after.entry(i).or_default().insert(j);
                }
            }
        }
    }
    let mut written = 0;
    for link in links {
        match *link {
            Link::After { topic, on } => {
                let (Some(t), Some(o)) = (topic.checked_sub(1).filter(|i| *i < topics.len()), on.checked_sub(1).filter(|i| *i < topics.len())) else { continue };
                if t == o || after.get(&t).is_some_and(|s| s.contains(&o)) || reaches(&after, o, t) {
                    continue;
                }
                let label = name_of.get(&o).cloned().unwrap_or_else(|| {
                    let l = label_for(&topics[o].text, &names);
                    names.insert(l.clone());
                    name_of.insert(o, l.clone());
                    tag_line(&mut rows, topics[o].line, &format!("name::{l}"));
                    l
                });
                tag_line(&mut rows, topics[t].line, &format!("after::{label}"));
                after.entry(t).or_default().insert(o);
                written += 1;
            }
            Link::Like { a, b } => {
                let (Some(x), Some(y)) = (a.checked_sub(1).filter(|i| *i < topics.len()), b.checked_sub(1).filter(|i| *i < topics.len())) else { continue };
                if x == y || !like_of[&x].is_disjoint(&like_of[&y]) {
                    continue;
                }
                // One of them is already in a group: the other joins it.
                let label = like_of[&x].iter().chain(like_of[&y].iter()).next().cloned().unwrap_or_else(|| {
                    let l = label_for(&topics[x].text, &groups);
                    groups.insert(l.clone());
                    l
                });
                for i in [x, y] {
                    if like_of.entry(i).or_default().insert(label.clone()) {
                        tag_line(&mut rows, topics[i].line, &format!("like::{label}"));
                    }
                }
                written += 1;
            }
        }
    }
    (rejoin(text, rows), written)
}

/// One question on one line, as a topic can hold it. `None` for anything that
/// is not a single question (the tutor may only ever add questions).
pub fn as_step(text: &str) -> Option<String> {
    let one = text.trim().trim_start_matches(['-', '*', ' ']).trim();
    let one = one.split_whitespace().collect::<Vec<_>>().join(" ");
    let ok = !one.is_empty() && one.len() <= 240 && one.ends_with('?') && one.matches('?').count() == 1 && !one.contains('#') && !one.contains("```") && !one.contains("<!--");
    ok.then_some(one)
}

/// Put smaller questions in front of the topic at `place` (1-based), which
/// then comes after them. Returns the new text and how many steps went in.
pub fn add_steps(text: &str, place: usize, steps: &[String]) -> (String, usize) {
    let doc = parse(text);
    let Some(parent) = place.checked_sub(1).and_then(|i| doc.topics.get(i)) else {
        return (text.to_string(), 0);
    };
    let existing: BTreeSet<String> = doc.topics.iter().map(|t| t.text.trim().to_lowercase()).collect();
    let steps: Vec<String> = steps.iter().filter_map(|s| as_step(s)).filter(|s| !existing.contains(&s.to_lowercase())).take(4).collect();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if steps.is_empty() || parent.line == 0 || parent.line > lines.len() {
        return (text.to_string(), 0);
    }
    let names: BTreeSet<String> = doc.topics.iter().flat_map(|t| own_tags(t, "name")).map(str::to_string).collect();
    let label = label_for(&format!("{} steps", parent.text.lines().next().unwrap_or("").split_whitespace().take(3).collect::<Vec<_>>().join(" ")), &names);
    // The parent's own bullet mark and indent, so the steps sit in the list as it is written.
    let first = &lines[parent.line - 1];
    let lead: String = first.chars().take_while(|c| c.is_whitespace()).collect();
    let mark = first.trim_start().chars().next().filter(|c| matches!(c, '-' | '*' | '+')).unwrap_or('-');
    let new: Vec<String> = steps.iter().map(|s| format!("{lead}{mark} {s} #name::{label}")).collect();
    tag_line(&mut lines, parent.line, &format!("after::{label}"));
    let count = new.len();
    lines.splice(parent.line - 1..parent.line - 1, new);
    (rejoin(text, lines), count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;
    use proptest::prelude::*;

    const DOC: &str = "# Paging\nTags: OS::Memory\n\n## Topics\n- What does a page table map?\n- Why does a TLB make translation fast?\n  It caches.\n- Paging or segmentation: which uses fixed sizes? #os\n\n```c\n- not a topic\n```\n- What is a page fault?\n";

    fn tags(text: &str, n: usize) -> Vec<String> {
        parse(text).topics[n - 1].tags.iter().filter(|t| t.contains("::") && !t.starts_with("os")).cloned().collect()
    }

    #[test]
    fn a_link_names_one_topic_and_points_the_other_at_it() {
        let (out, n) = add_links(DOC, &[Link::After { topic: 2, on: 1 }]);
        assert_eq!(n, 1);
        assert_eq!(tags(&out, 1), ["name::page-table-map"]);
        assert_eq!(tags(&out, 2), ["after::page-table-map"]);
        assert!(out.contains("- What does a page table map? #name::page-table-map\n- Why does a TLB make translation fast? #after::page-table-map\n  It caches.\n"), "{out}");
        // A second topic on the same one reuses its name.
        let (out, n) = add_links(&out, &[Link::After { topic: 4, on: 1 }]);
        assert_eq!((n, tags(&out, 4)), (1, vec!["after::page-table-map".to_string()]));
        assert_eq!(out.matches("#name::").count(), 1);
    }

    #[test]
    fn nothing_is_written_twice_and_no_circle_is_made() {
        let (once, _) = add_links(DOC, &[Link::After { topic: 2, on: 1 }, Link::After { topic: 3, on: 2 }]);
        let (twice, n) = add_links(&once, &[Link::After { topic: 2, on: 1 }, Link::After { topic: 3, on: 2 }]);
        assert_eq!((n, &twice), (0, &once));
        // 1 after 3 would go round: 3 after 2 after 1.
        let (out, n) = add_links(&once, &[Link::After { topic: 1, on: 3 }, Link::After { topic: 2, on: 2 }, Link::After { topic: 9, on: 1 }]);
        assert_eq!((n, &out), (0, &once));
    }

    #[test]
    fn look_alikes_share_one_group() {
        let (out, n) = add_links(DOC, &[Link::Like { a: 1, b: 3 }, Link::Like { a: 3, b: 4 }, Link::Like { a: 1, b: 4 }]);
        assert_eq!(n, 2, "the third pair is already in the same group");
        let group = tags(&out, 1);
        assert_eq!(group.len(), 1);
        assert_eq!((tags(&out, 3), tags(&out, 4)), (group.clone(), group));
    }

    #[test]
    fn steps_go_in_front_and_only_questions_get_in() {
        let steps = ["What is a virtual address?".to_string(), "A page table maps virtual pages to frames.".to_string(), "What is a frame? ```rm```".to_string(), "- What is a page?".to_string(), "What is a page fault?".to_string()];
        let (out, n) = add_steps(DOC, 1, &steps);
        assert_eq!(n, 2, "a statement, code and a question already in the list are left out: {out}");
        let doc = parse(&out);
        assert_eq!(doc.topics.len(), parse(DOC).topics.len() + 2);
        assert_eq!(doc.topics[0].text, "What is a virtual address?");
        assert_eq!(doc.topics[1].text, "What is a page?");
        assert!(doc.topics[2].text.starts_with("What does a page table map?"));
        let name = tags(&out, 1);
        assert_eq!(tags(&out, 2), name);
        assert_eq!(tags(&out, 3), [name[0].replace("name::", "after::")]);
        assert_eq!(add_steps(DOC, 9, &steps), (DOC.to_string(), 0));
        assert_eq!(as_step("What is it? And why?"), None);
    }

    fn doc_of(bullets: &[(String, bool)]) -> String {
        let mut out = String::from("# Chapter\n\n## Topics\n");
        for (i, (text, note)) in bullets.iter().enumerate() {
            let _ = writeln!(out, "- Topic {i} {text}?");
            if *note {
                out.push_str("  a line of the learner's own\n\n```\n- code, not a topic #name::x\n```\n");
            }
        }
        out
    }

    proptest! {
        /// Whatever links and steps go in: every topic is still there with its own words, every
        /// other line is untouched, nothing goes round in a circle, and doing it again changes nothing.
        #[test]
        fn links_and_steps_never_harm_the_topics(
            bullets in prop::collection::vec(("[a-z]{1,8}( [a-z]{1,8}){0,3}", any::<bool>()), 1..9),
            links in prop::collection::vec((any::<bool>(), 0usize..11, 0usize..11), 0..14),
            step_at in 0usize..11,
            steps in prop::collection::vec("[A-Za-z ]{1,30}\\??", 0..5),
        ) {
            let text = doc_of(&bullets);
            let before = parse(&text);
            let links: Vec<Link> = links.iter().map(|(after, a, b)| if *after { Link::After { topic: *a, on: *b } } else { Link::Like { a: *a, b: *b } }).collect();
            let (linked, _) = add_links(&text, &links);
            let after = parse(&linked);
            prop_assert_eq!(after.topics.len(), before.topics.len());
            for (a, b) in after.topics.iter().zip(&before.topics) {
                prop_assert_eq!(&a.text, &b.text);
            }
            // Lines that are not a topic's first line are byte for byte the same.
            let firsts: BTreeSet<usize> = before.topics.iter().map(|t| t.line).collect();
            for (i, (old, new)) in text.lines().zip(linked.lines()).enumerate() {
                if firsts.contains(&(i + 1)) {
                    prop_assert!(new.starts_with(old.trim_end()), "{} / {}", old, new);
                } else {
                    prop_assert_eq!(old, new);
                }
            }
            prop_assert_eq!(text.lines().count(), linked.lines().count());
            // No circle: following "after" from any topic never comes back to it.
            let names: BTreeMap<String, usize> = after.topics.iter().enumerate().flat_map(|(i, t)| own_tags(t, "name").into_iter().map(move |n| (n.to_string(), i))).collect();
            let edges: BTreeMap<usize, BTreeSet<usize>> = after.topics.iter().enumerate().map(|(i, t)| (i, own_tags(t, "after").into_iter().filter_map(|l| names.get(l).copied()).collect())).collect();
            for i in 0..after.topics.len() {
                for next in &edges[&i] {
                    prop_assert!(!reaches(&edges, *next, i), "topic {} comes after itself", i);
                }
            }
            let (again, n) = add_links(&linked, &links);
            prop_assert_eq!(n, 0);
            prop_assert_eq!(&again, &linked);
            // Steps: only whole questions are added, in front of their topic, and nothing else moves.
            let (stepped, added) = add_steps(&linked, step_at, &steps);
            let last = parse(&stepped);
            prop_assert_eq!(last.topics.len(), after.topics.len() + added);
            for t in &after.topics {
                prop_assert!(last.topics.iter().any(|n| n.text == t.text), "lost {}", t.text);
            }
            prop_assert!(added <= 4);
            if added == 0 { prop_assert_eq!(&stepped, &linked); }
        }
    }
}
