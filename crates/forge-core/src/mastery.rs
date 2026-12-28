//! MASTERY.md: the learner's own goals and topic questions for a chapter.
//!
//! The file is learner-owned and never rewritten by the app. Topics become
//! drill cards; goals become outcome cards that are demonstrated, not asked.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::events::Event;
use crate::state::{norm_tag, State};

static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
static TAG_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)#([A-Za-z0-9_][A-Za-z0-9_:\-]*)").unwrap());
/// Bullets that describe building something are exercises, not recall questions.
static BUILD_TOPIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\bimplement\b|\bbe able to\b|\bdo (the|partial|a )|\bwrite .*(code|interpreter|attack|disassembler|emulator|proof)|provide.*write|\bfrom scratch\b|\bbuild (a|the|your)\b",
    )
    .unwrap()
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    pub text: String,
    pub tags: Vec<String>,
    /// 1-based line of the bullet in the file.
    pub line: usize,
    /// Describes something to build; shown under goals, never drilled.
    pub build: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MasteryDoc {
    /// Chapter-level tags from the `Tags:` line, as written.
    pub tags: Vec<String>,
    /// More tags for every topic of the chapter, from the `Labels:` line. Unlike
    /// `Tags:` they say nothing about where the chapter is filed.
    pub labels: Vec<String>,
    /// The optional `Status: WIP — ...` line.
    pub status: Option<String>,
    pub goals: Vec<Topic>,
    pub topics: Vec<Topic>,
}

/// Whether a bullet asks the learner to build something rather than recall it.
pub fn is_build(text: &str) -> bool {
    BUILD_TOPIC.is_match(text)
}

pub fn parse(text: &str) -> MasteryDoc {
    // Blank out comments but keep line numbers.
    let clean = COMMENT.replace_all(text, |c: &regex::Captures| {
        c[0].chars().map(|ch| if ch == '\n' { '\n' } else { ' ' }).collect::<String>()
    });
    let mut doc = MasteryDoc::default();
    // Many real files have no `## Topics` heading: then every bullet outside
    // `## Goals` is a topic.
    let has_topics = clean.lines().any(|l| l.trim_end().eq_ignore_ascii_case("## topics"));
    let default_section = if has_topics { "" } else { "topics" };
    let mut section = default_section;
    let mut in_fence = false;
    let mut current: Option<(Topic, &str)> = None;
    let flush = |cur: &mut Option<(Topic, &str)>, doc: &mut MasteryDoc| {
        if let Some((mut topic, sec)) = cur.take() {
            let (text, own) = split_tags(&topic.text);
            topic.text = text;
            let mut tags: BTreeSet<String> = own.into_iter().collect();
            tags.extend(doc.tags.iter().chain(&doc.labels).map(|t| norm_tag(t)));
            topic.tags = tags.into_iter().collect();
            if topic.text.is_empty() || topic.text == "I can ..." {
                return;
            }
            if sec == "goals" {
                doc.goals.push(topic);
            } else {
                topic.build = BUILD_TOPIC.is_match(&topic.text);
                doc.topics.push(topic);
            }
        }
    };
    for (i, line) in clean.lines().enumerate() {
        // Code belongs to the bullet above it, verbatim: a `-` or `#` inside a
        // fence is code, not structure.
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            if let Some((topic, _)) = current.as_mut() {
                topic.text.push('\n');
                topic.text.push_str(line.trim_end());
            }
            continue;
        }
        if in_fence {
            if let Some((topic, _)) = current.as_mut() {
                topic.text.push('\n');
                topic.text.push_str(line.trim_end());
            }
            continue;
        }
        if let Some(h) = line.strip_prefix("## ") {
            flush(&mut current, &mut doc);
            section = match h.trim().to_lowercase().as_str() {
                "goals" => "goals",
                "topics" => "topics",
                _ => default_section,
            };
            continue;
        }
        if line.starts_with('#') {
            flush(&mut current, &mut doc);
            if section == "goals" && !has_topics {
                section = default_section;
            }
            continue;
        }
        if current.is_none() {
            if let Some(rest) = line.strip_prefix("Tags:") {
                doc.tags = rest.split(',').map(|t| t.trim().to_string()).filter(|t| !norm_tag(t).is_empty()).collect();
                continue;
            } else if let Some(rest) = line.strip_prefix("Labels:") {
                doc.labels = rest.split(',').map(|t| t.trim().to_string()).filter(|t| !norm_tag(t).is_empty()).collect();
                continue;
            } else if let Some(rest) = line.strip_prefix("Status:") {
                let rest = rest.trim();
                doc.status = (!rest.is_empty()).then(|| rest.to_string());
                continue;
            }
        }
        if section.is_empty() {
            continue;
        }
        if matches!(line.trim(), "-" | "*") {
            flush(&mut current, &mut doc); // an empty bullet waiting to be written
            continue;
        }
        let top = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
        let trimmed = line.trim_start();
        let sub = (trimmed.len() < line.len())
            .then(|| trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")))
            .flatten();
        if let Some(text) = top {
            flush(&mut current, &mut doc);
            current = Some((Topic { text: text.trim().to_string(), tags: vec![], line: i + 1, build: false }, section));
        } else if let (Some(text), Some((topic, _))) = (sub, current.as_mut()) {
            // A sub-bullet is part of its parent: one topic is one retrieval.
            // After code it starts a line of its own, so the code block stays closed.
            topic.text.push_str(if after_code(&topic.text) { "\n— " } else { " — " });
            topic.text.push_str(text.trim());
        } else if let (false, Some((topic, _))) = (trimmed.is_empty(), current.as_mut()) {
            topic.text.push(if after_code(&topic.text) { '\n' } else { ' ' });
            topic.text.push_str(trimmed);
        }
    }
    flush(&mut current, &mut doc);
    doc
}

/// Whether the topic's text so far ends with the closing line of a code block.
fn after_code(text: &str) -> bool {
    text.lines().last().is_some_and(|l| l.trim_start().starts_with("```"))
}

/// Strip `#Tag::Sub` tokens from a bullet; returns the text and the normalised tags.
fn split_tags(text: &str) -> (String, Vec<String>) {
    // Tags are only recognised in the prose before any code.
    let (head, code) = text.split_once('\n').map_or((text, ""), |(h, c)| (h, c));
    let tags = TAG_TOKEN.captures_iter(head).map(|c| norm_tag(&c[1])).collect();
    let clean = TAG_TOKEN.replace_all(head, "");
    let mut out = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if !code.is_empty() {
        out.push('\n');
        out.push_str(code);
    }
    (out, tags)
}

fn norm_text(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Share of words two bullets have in common (0 to 1).
fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (norm_text(a), norm_text(b));
    let wa: BTreeSet<&str> = a.split(' ').collect();
    let wb: BTreeSet<&str> = b.split(' ').collect();
    let both = wa.intersection(&wb).count() as f32;
    let either = wa.union(&wb).count() as f32;
    if either == 0.0 { 0.0 } else { both / either }
}

/// Where a chapter sits among the others: its most specific tag, split into
/// levels (`OS::OSTEP::IO` is OS, then OSTEP, then IO). Empty when untagged.
pub fn chapter_path(doc: &MasteryDoc) -> Vec<String> {
    doc.tags
        .iter()
        .map(|t| t.split("::").map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect::<Vec<_>>())
        .max_by_key(std::vec::Vec::len)
        .unwrap_or_default()
}

/// The topics text with its `Tags:` line set to `tags` (added at the top if there was none).
pub fn with_tags(text: &str, tags: &str) -> String {
    let line = format!("Tags: {}", tags.trim());
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut in_fence = false;
    for l in &mut lines {
        if l.trim_start().starts_with("```") {
            in_fence = !in_fence;
        }
        if !in_fence && l.starts_with("Tags:") {
            *l = line;
            return lines.join("\n") + "\n";
        }
    }
    format!("{line}\n\n{}\n", text.trim_start().trim_end())
}

/// The topics text with its `Labels:` line set to `labels`: under the `Tags:`
/// line if there is one, else at the top; no line at all when there are none.
fn with_labels(text: &str, labels: &[String]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let (mut in_fence, mut seen_bullet, mut at) = (false, false, None);
    for l in text.lines() {
        if l.trim_start().starts_with("```") {
            in_fence = !in_fence;
        }
        let head = !in_fence && !seen_bullet;
        seen_bullet |= !in_fence && (l.starts_with("- ") || l.starts_with("* "));
        if head && l.starts_with("Labels:") {
            // The first one is where the line stays; a second is folded into it.
            at.get_or_insert(lines.len());
            continue;
        }
        if head && l.starts_with("Tags:") && at.is_none() {
            lines.push(l.to_string());
            at = Some(lines.len());
            continue;
        }
        lines.push(l.to_string());
    }
    if !labels.is_empty() {
        let line = format!("Labels: {}", labels.join(", "));
        if let Some(i) = at {
            lines.insert(i.min(lines.len()), line);
        } else {
            lines.insert(0, line);
            if lines.get(1).is_some_and(|l| !l.trim().is_empty()) {
                lines.insert(1, String::new());
            }
        }
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// One tag as it is written down: levels trimmed, no `#`, no commas, the case as typed.
fn written(tag: &str) -> String {
    tag.trim().trim_matches('#').split("::").map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("::")
}

/// Add labels to a chapter. Returns the new text and the ones that were not
/// there yet; a label the chapter already has, as a tag or a label, adds nothing.
pub fn add_labels(text: &str, add: &[String]) -> (String, Vec<String>) {
    let doc = parse(text);
    let mut labels = doc.labels.clone();
    let mut added = Vec::new();
    for tag in add.iter().map(|t| written(t)).filter(|t| !t.is_empty() && !t.contains(',')) {
        let n = norm_tag(&tag);
        if doc.tags.iter().chain(&labels).all(|have| norm_tag(have) != n) {
            labels.push(tag.clone());
            added.push(tag);
        }
    }
    if added.is_empty() {
        return (text.to_string(), added);
    }
    (with_labels(text, &labels), added)
}

/// Take labels off a chapter. Returns the new text and the ones taken off.
/// The tag a chapter is filed under is not a label and stays.
pub fn remove_labels(text: &str, remove: &[String]) -> (String, Vec<String>) {
    let doc = parse(text);
    let gone: Vec<String> = remove.iter().map(|t| norm_tag(t)).filter(|t| !t.is_empty()).collect();
    let (out, keep): (Vec<String>, Vec<String>) = doc.labels.iter().cloned().partition(|l| gone.contains(&norm_tag(l)));
    if out.is_empty() {
        return (text.to_string(), out);
    }
    (with_labels(text, &keep), out)
}

/// The topics with one more topic, written as the bullet `bullet` (`- words`).
///
/// It goes at the end when that makes it a topic; when the file ends in the
/// goals, it goes in front of them. Every topic and goal already there is left
/// as it was. `None` when the bullet would not be one topic, or no place works.
#[must_use]
pub fn add_topic(text: &str, bullet: &str) -> Option<String> {
    let bullet = bullet.trim_end();
    if !bullet.starts_with("- ") || bullet.contains('\n') {
        return None;
    }
    let before = parse(text);
    let works = |new: &str| {
        let after = parse(new);
        let same = |a: &[Topic], b: &[Topic]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.text == y.text && x.tags == y.tags);
        same(&after.goals, &before.goals)
            && after.tags == before.tags
            && after.labels == before.labels
            && after.status == before.status
            && after.topics.len() == before.topics.len() + 1
            && before.topics.iter().all(|t| after.topics.iter().any(|a| a.text == t.text && a.tags == t.tags))
    };
    let mut at_end = text.trim_end_matches('\n').to_string();
    if !at_end.is_empty() {
        at_end.push('\n');
    }
    at_end.push_str(bullet);
    at_end.push('\n');
    if works(&at_end) {
        return Some(at_end);
    }
    // In front of a heading, last heading first: the nearest place above the goals that is among the topics.
    let lines: Vec<&str> = text.lines().collect();
    for i in (0..lines.len()).rev().filter(|i| lines[*i].starts_with('#')) {
        let mut new: Vec<&str> = lines[..i].to_vec();
        while new.last().is_some_and(|l| l.trim().is_empty()) {
            new.pop();
        }
        new.push(bullet);
        new.push("");
        new.extend(&lines[i..]);
        let candidate = new.join("\n") + "\n";
        if works(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// The topics text filed under `path`: its most specific tag is replaced, the
/// others stay. An empty path leaves the chapter untagged.
pub fn with_place(text: &str, path: &str) -> String {
    let mut tags = parse(text).tags;
    if path.trim().is_empty() {
        return with_tags(text, "");
    }
    // The same pick as `chapter_path`: the last of the deepest.
    let deepest = tags.iter().enumerate().max_by_key(|(_, t)| t.split("::").filter(|p| !p.trim().is_empty()).count()).map(|(i, _)| i);
    match deepest {
        Some(i) => tags[i] = path.trim().to_string(),
        None => tags.push(path.trim().to_string()),
    }
    // Filing under a book makes a bare tag for that same book redundant.
    let mut seen = std::collections::BTreeSet::new();
    tags.retain(|t| seen.insert(norm_tag(t)));
    with_tags(text, &tags.join(", "))
}

/// Events that bring a chapter's cards in line with its MASTERY.md.
///
/// A reworded bullet keeps its card and history; a deleted bullet retires its
/// card (history stays in the log); a new bullet gets the next free id.
pub fn sync_events(state: &State, chapter: &str, doc: &MasteryDoc) -> Vec<Event> {
    let mut out = Vec::new();
    let drillable: Vec<&Topic> = doc.topics.iter().filter(|t| !t.build).collect();
    let outcomes: Vec<&Topic> = doc.goals.iter().chain(doc.topics.iter().filter(|t| t.build)).collect();
    sync_kind(state, chapter, "drill", "D", &drillable, &mut out);
    sync_kind(state, chapter, "outcome", "O", &outcomes, &mut out);
    out
}

fn sync_kind(state: &State, chapter: &str, kind: &str, prefix: &str, topics: &[&Topic], out: &mut Vec<Event>) {
    // Cards born from MASTERY.md only; cards from other sources are left alone.
    let existing: Vec<_> = state
        .cards
        .values()
        .filter(|c| c.chapter == chapter && c.kind == kind && c.source.is_none())
        .collect();
    let mut used: BTreeSet<&str> = BTreeSet::new();
    let mut pending: Vec<&Topic> = Vec::new();
    // Pass 1: same wording.
    for topic in topics {
        let hit = existing
            .iter()
            .find(|c| !used.contains(c.key.as_str()) && norm_text(&c.item) == norm_text(&topic.text));
        match hit {
            Some(card) => {
                used.insert(&card.key);
                if card.retired || card.tags != topic.tags || card.item != topic.text {
                    out.push(Event::CardEdited { key: card.key.clone(), item: topic.text.clone(), tags: topic.tags.clone() });
                }
            }
            None => pending.push(topic),
        }
    }
    // Pass 2: a bullet that was reworded keeps its card.
    let mut next = state
        .cards
        .values()
        .filter(|c| c.chapter == chapter)
        .filter_map(|c| c.id.strip_prefix(prefix)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    for topic in pending {
        let best = existing
            .iter()
            .filter(|c| !used.contains(c.key.as_str()))
            .map(|c| (similarity(&c.item, &topic.text), c))
            .filter(|(s, _)| *s > 0.5)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, card)) = best {
            used.insert(&card.key);
            out.push(Event::CardEdited { key: card.key.clone(), item: topic.text.clone(), tags: topic.tags.clone() });
        } else {
            next += 1;
            out.push(Event::CardAdded {
                key: format!("{chapter}/{prefix}{next}"),
                kind: kind.to_string(),
                item: topic.text.clone(),
                tags: topic.tags.clone(),
                source: None,
            });
        }
    }
    for card in existing {
        if !used.contains(card.key.as_str()) && !card.retired {
            out.push(Event::CardRetired { key: card.key.clone() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::events::Log;
    use crate::state::Scheduler;

    const DOC: &str = "# Mastery\n\n<!-- Tags: Ignored\n- not a topic\n-->\nTags: OS::IO, Hardware\nStatus: WIP — at §36.4\n\n## Goals\n\n- I can write a polling driver from memory\n\n## Topics\n\n- What is a memory bus?\n- Why does polling waste CPU? #OS::Interrupts\n  - and when is it still the right choice\n- Implement a PIO driver\n-\n";

    #[test]
    fn parses_sections_tags_and_sub_bullets() {
        let doc = parse(DOC);
        assert_eq!(doc.tags, vec!["OS::IO", "Hardware"]);
        assert_eq!(doc.status.as_deref(), Some("WIP — at §36.4"));
        assert_eq!(doc.goals.len(), 1);
        assert_eq!(doc.topics.len(), 3);
        assert_eq!(doc.topics[0].text, "What is a memory bus?");
        assert_eq!(doc.topics[0].tags, vec!["hardware", "os::io"]);
        assert_eq!(doc.topics[0].line, 15);
        assert_eq!(doc.topics[1].text, "Why does polling waste CPU? — and when is it still the right choice");
        assert_eq!(doc.topics[1].tags, vec!["hardware", "os::interrupts", "os::io"]);
        assert!(doc.topics[2].build && !doc.topics[0].build);
    }

    #[test]
    fn bullets_without_a_topics_heading_and_with_code() {
        let text = "# Mastery goals\n\nMode: mixed\nTags: Compilers\n\n# Book: chapter 2\n- What does a naive interpreter do?\n- What is the problem with:\n```python\ndef f(e):\n    # not a heading\n    - e\n```\nCould it handle nesting?\n- Third\n\n## Goals\n- I can write one\n";
        let doc = parse(text);
        assert_eq!(doc.tags, vec!["Compilers"]);
        assert_eq!(doc.topics.len(), 3, "{:#?}", doc.topics);
        assert_eq!(doc.topics[1].text, "What is the problem with:\n```python\ndef f(e):\n    # not a heading\n    - e\n```\nCould it handle nesting?");
        assert_eq!(doc.topics[2].text, "Third");
        assert_eq!(doc.goals.len(), 1);
    }

    #[test]
    fn a_chapter_sits_under_its_most_specific_tag() {
        assert_eq!(chapter_path(&parse("Tags: OS, OS::OSTEP::IO\n\n## Topics\n- a?\n")), vec!["OS", "OSTEP", "IO"]);
        assert_eq!(chapter_path(&parse("## Topics\n- a?\n")).len(), 0);
        let retagged = with_tags("Tags: OS\n\n## Topics\n- a?\n", "OS::OSTEP::IO");
        assert_eq!(retagged, "Tags: OS::OSTEP::IO\n\n## Topics\n- a?\n");
        assert_eq!(with_tags("## Topics\n- a?\n", "Crypto::CryptoHack"), "Tags: Crypto::CryptoHack\n\n## Topics\n- a?\n");
        // A place replaces the tag that placed the chapter; other tags stay.
        let moved = with_place("Tags: Hardware, OS::OSTEP::IO\n\n## Topics\n- a?\n", "Systems::OSTEP");
        assert_eq!(moved, "Tags: Hardware, Systems::OSTEP\n\n## Topics\n- a?\n");
        assert_eq!(chapter_path(&parse(&moved)).join("::"), "Systems::OSTEP");
        assert_eq!(chapter_path(&parse(&with_place("## Topics\n- a?\n", "A::B"))).join("::"), "A::B");
        assert_eq!(chapter_path(&parse(&with_place(&moved, ""))).len(), 0);
        for (text, to) in [("Tags: OS, OS::OSTEP::IO\n", "OS"), ("Tags: A::B, C::D\n", "E::F"), ("Tags: A::B, C::D\n", "Z")] {
            // Whatever the tags were, the chapter ends up where it was put (a second pass settles ties).
            let once = with_place(text, to);
            let twice = if chapter_path(&parse(&once)).join("::") == to { once } else { with_place(&once, to) };
            assert_eq!(chapter_path(&parse(&twice)).join("::"), to, "{text} -> {to}");
        }
        // Retagging the chapter retags its topics and keeps their history.
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        for text in ["Tags: OS\n\n## Topics\n- a?\n", retagged.as_str()] {
            let state = State::replay(&log.events, &sched);
            for e in sync_events(&state, "ch", &parse(text)) {
                log.append(e).unwrap();
            }
        }
        let state = State::replay(&log.events, &sched);
        assert_eq!(state.cards["ch/D1"].tags, vec!["os::ostep::io"]);
        assert_eq!(state.cards.len(), 1);
    }

    #[test]
    fn a_list_refined_over_time_keeps_what_was_learned() {
        use crate::events::{Grade, Review};
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let save = |log: &mut Log, text: &str| {
            let state = State::replay(&log.events, &sched);
            for e in sync_events(&state, "ch", &parse(text)) {
                log.append(e).unwrap();
            }
        };
        save(&mut log, "## Topics\n\n- What is a memory bus?\n- What is DMA?\n");
        log.append(Event::Review(Review { key: "ch/D1".into(), grade: Some(Grade::Pass), mode: "drill".into(), ..Default::default() })).unwrap();
        let before = State::replay(&log.events, &sched).cards["ch/D1"].clone();

        // Weeks later: sharpen the first question, tag it, add two more, reorder.
        save(&mut log, "## Topics\n\n- Why is DMA faster than PIO?\n- What is DMA?\n- What is a memory bus, and what does it connect? #hw::bus\n- What does an interrupt cost?\n");
        let state = State::replay(&log.events, &sched);
        let d1 = &state.cards["ch/D1"];
        assert_eq!(d1.item, "What is a memory bus, and what does it connect?");
        assert_eq!(d1.tags, vec!["hw::bus"]);
        assert_eq!(d1.history.len(), 1, "the review made before the rewording still counts");
        assert_eq!(d1.due, before.due, "and so does its schedule");
        assert!(!state.cards["ch/D2"].retired);
        let live = state.live_cards().filter(|c| c.kind == "drill").count();
        assert_eq!(live, 4);
        assert!(state.cards["ch/D3"].is_new() && state.cards["ch/D4"].is_new(), "added questions start fresh");
    }

    #[test]
    fn sync_adds_keeps_rewords_and_retires() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let apply = |log: &mut Log, text: &str| {
            let state = State::replay(&log.events, &sched);
            let events = sync_events(&state, "ch", &parse(text));
            let n = events.len();
            for e in events {
                log.append(e).unwrap();
            }
            n
        };
        assert_eq!(apply(&mut log, DOC), 4); // D1, D2, O1 (goal), O2 (build topic)
        assert_eq!(apply(&mut log, DOC), 0, "second sync is a no-op");
        let state = State::replay(&log.events, &sched);
        assert_eq!(state.cards["ch/D2"].kind, "drill");
        assert_eq!(state.cards["ch/O2"].item, "Implement a PIO driver");

        // Reword D1, delete D2, add a new one.
        let edited = "## Topics\n\n- What is a memory bus and what does it connect?\n- How does DMA differ from PIO?\n";
        apply(&mut log, edited);
        let state = State::replay(&log.events, &sched);
        assert_eq!(state.cards["ch/D1"].item, "What is a memory bus and what does it connect?");
        assert!(state.cards["ch/D2"].retired);
        assert_eq!(state.cards["ch/D3"].item, "How does DMA differ from PIO?");
        assert!(state.cards["ch/O1"].retired);

        // Bringing a bullet back revives its card instead of making a new one.
        apply(&mut log, DOC);
        let state = State::replay(&log.events, &sched);
        assert!(!state.cards["ch/D2"].retired);
        assert!(!state.cards.contains_key("ch/D4"));
    }

    #[test]
    fn labels_tag_every_topic_without_moving_the_chapter() {
        let text = "Tags: OS::OSTEP\n\n- What is a trap? #kernel\n- What is a page?\n";
        let (with, added) = add_labels(text, &["Exam".into(), " #Week::Three ".into(), "exam".into(), "os::ostep".into(), String::new()]);
        assert_eq!(added, ["Exam", "Week::Three"], "one of each, and not what it is filed under");
        assert_eq!(with, "Tags: OS::OSTEP\nLabels: Exam, Week::Three\n\n- What is a trap? #kernel\n- What is a page?\n");
        let doc = parse(&with);
        assert_eq!(chapter_path(&doc), ["OS", "OSTEP"], "still filed where it was, though a label is deeper or as deep");
        assert_eq!(doc.topics[0].tags, ["exam", "kernel", "os::ostep", "week::three"]);
        assert_eq!(doc.topics[1].tags, ["exam", "os::ostep", "week::three"]);
        assert_eq!(doc.topics.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["What is a trap?", "What is a page?"]);
        // Adding again changes nothing; taking one off leaves the other; the place is not a label.
        assert_eq!(add_labels(&with, &["EXAM".into()]), (with.clone(), vec![]));
        let (less, gone) = remove_labels(&with, &["exam".into(), "OS::OSTEP".into(), "nothing".into()]);
        assert_eq!(gone, ["Exam"]);
        assert_eq!(less, "Tags: OS::OSTEP\nLabels: Week::Three\n\n- What is a trap? #kernel\n- What is a page?\n");
        assert_eq!(remove_labels(&less, &["week::three".into()]).0, text, "with the last one gone the text is as it began");
        // A chapter filed nowhere stays filed nowhere.
        let (loose, _) = add_labels("- What is a lock?\n", &["Exam::Final".into()]);
        assert_eq!(loose, "Labels: Exam::Final\n\n- What is a lock?\n");
        assert_eq!(chapter_path(&parse(&loose)).len(), 0);
        assert_eq!(parse(&loose).topics[0].tags, ["exam::final"]);
        // A line that only looks like one, inside code or under a topic, is left alone.
        let code = "- Show a header\n```\nLabels: not one\n```\n";
        assert_eq!(add_labels(code, &["x".into()]).0, format!("Labels: x\n\n{code}"));
    }

    #[test]
    fn a_question_with_code_in_it_is_one_question() {
        let text = "Tags: C\n\n## Topics\n\n- What does this print?\n\n  ```c\n  # include <stdio.h>\n  - not a topic\n\n  ## Goals\n  Tags: no\n  int main(void) { return 0; }\n  ```\n\n  And why?\n- What is a pointer? #mem\n```\n* p = 1;\n```\n- Last one\n";
        let doc = parse(text);
        assert_eq!(doc.topics.len(), 3, "{:#?}", doc.topics);
        assert_eq!(doc.goals.len(), 0);
        assert_eq!(doc.tags, ["C"]);
        let first = &doc.topics[0].text;
        assert!(first.starts_with("What does this print?\n") && first.ends_with("\n  ```\nAnd why?"), "{first}");
        for line in ["  ```c", "  # include <stdio.h>", "  - not a topic", "", "  ## Goals", "  Tags: no", "  int main(void) { return 0; }", "  ```"] {
            assert!(first.lines().any(|l| l == line), "the code line {line:?} is not in the question as written:\n{first}");
        }
        assert_eq!(doc.topics[1].text, "What is a pointer?\n```\n* p = 1;\n```");
        assert_eq!(doc.topics[1].tags, ["c", "mem"]);
        assert_eq!(doc.topics[2].text, "Last one");
    }

    mod code_props {
        use super::*;
        use proptest::prelude::*;

        // Lines of code that look like structure: bullets, headings, the chapter's own header lines.
        fn code_line() -> impl Strategy<Value = String> {
            prop_oneof![
                "[a-z(){};= ]{0,24}",
                Just("- item".to_string()),
                Just("* p = q;".to_string()),
                Just("# comment".to_string()),
                Just("## Goals".to_string()),
                Just("## Topics".to_string()),
                Just("Tags: nope".to_string()),
                Just("Labels: nope".to_string()),
                Just("Status: nope".to_string()),
                Just(String::new()),
                Just("    indented".to_string()),
                Just("-".to_string()),
                Just("#tag::inside".to_string()),
            ]
        }
        fn question() -> impl Strategy<Value = (String, Vec<Vec<String>>, bool, bool)> {
            ("[A-Z][a-z]{2,8}( [a-z]{1,8}){0,2}\\?", proptest::collection::vec(proptest::collection::vec(code_line(), 0..6), 0..3), any::<bool>(), any::<bool>())
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 600, ..ProptestConfig::default() })]
            // However many code blocks a question holds and whatever is inside them,
            // it stays one question, the code is in it line for line, and the
            // questions around it are untouched.
            #[test]
            fn code_never_splits_a_question_or_makes_a_new_one(questions in proptest::collection::vec(question(), 1..6)) {
                let mut lines = vec!["Tags: Book::Part".to_string(), String::new(), "## Topics".to_string(), String::new()];
                for (ask, blocks, indent, gap) in &questions {
                    lines.push(format!("- {ask}"));
                    let pad = if *indent { "  " } else { "" };
                    for block in blocks {
                        if *gap {
                            lines.push(String::new());
                        }
                        lines.push(format!("{pad}```c"));
                        lines.extend(block.iter().map(|line| format!("{pad}{line}")));
                        lines.push(format!("{pad}```"));
                    }
                }
                let text = lines.join("\n") + "\n";
                let doc = parse(&text);
                prop_assert_eq!(doc.topics.len(), questions.len(), "{}", text);
                prop_assert_eq!(doc.goals.len(), 0);
                prop_assert_eq!(&doc.tags, &vec!["Book::Part".to_string()]);
                prop_assert_eq!(&doc.labels, &Vec::<String>::new());
                prop_assert_eq!(&doc.status, &None);
                for (topic, (ask, blocks, indent, _)) in doc.topics.iter().zip(&questions) {
                    prop_assert!(topic.text.starts_with(ask.trim()), "{:?} does not start with {:?}", topic.text, ask);
                    prop_assert_eq!(&topic.tags, &vec!["book::part".to_string()], "something inside the code was read as a tag");
                    let pad = if *indent { "  " } else { "" };
                    let mut want = vec![ask.trim().to_string()];
                    for block in blocks {
                        want.push(format!("{pad}```c"));
                        want.extend(block.iter().map(|l| format!("{pad}{l}").trim_end().to_string()));
                        want.push(format!("{pad}```"));
                    }
                    prop_assert_eq!(topic.text.lines().map(str::to_string).collect::<Vec<_>>(), want, "the code is not in the question as written");
                }
            }
        }
    }

    #[test]
    fn a_topic_is_added_among_the_topics_wherever_the_file_ends() {
        assert_eq!(add_topic("", "- New?").unwrap(), "- New?\n");
        assert_eq!(add_topic("- One?\n\n", "- New?").unwrap(), "- One?\n- New?\n");
        let goals_last = "## Topics\n\n- One?\n\n## Goals\n\n- I can do it\n";
        assert_eq!(add_topic(goals_last, "- New?").unwrap(), "## Topics\n\n- One?\n- New?\n\n## Goals\n\n- I can do it\n");
        let doc = parse(&add_topic(goals_last, "- New?").unwrap());
        assert_eq!((doc.topics.len(), doc.goals.len()), (2, 1));
        assert_eq!(add_topic("- One?", "not a bullet"), None);
        assert_eq!(add_topic("- One?", "- two\nlines"), None);
        // An unclosed code block at the end swallows anything after it: the topic goes above, or nowhere.
        let open = "- One?\n```\ncode";
        if let Some(new) = add_topic(open, "- New?") {
            assert_eq!(parse(&new).topics.len(), 2);
        }
    }

    mod add_props {
        use super::*;
        use proptest::prelude::*;

        fn doc() -> impl Strategy<Value = String> {
            let line = prop_oneof![
                "[A-Za-z ?]{1,16}".prop_map(|t| format!("- {t}")),
                "[A-Za-z ]{1,10}".prop_map(|t| format!("  - {t}")),
                Just("```\n- code\n## Goals\n```".to_string()),
                Just(String::new()),
                Just("## Goals".to_string()),
                Just("## Topics".to_string()),
                "[A-Za-z]{1,8}".prop_map(|t| format!("## {t}")),
                "[A-Za-z]{1,8}".prop_map(|t| format!("# {t}")),
                Just("Status: WIP".to_string()),
                "[a-z]{1,8}".prop_map(|t| format!("loose {t}")),
            ];
            (proptest::option::of("[A-Za-z]{1,6}(::[A-Za-z]{1,6}){0,2}"), proptest::collection::vec(line, 0..12))
                .prop_map(|(tags, lines)| format!("{}{}\n", tags.map_or_default(|t| format!("Tags: {t}\n\n")), lines.join("\n")))
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 1500, ..ProptestConfig::default() })]
            // Wherever the file ends (in goals, under any heading, after code), a new topic
            // lands among the topics, and nothing that was there changes or moves section.
            #[test]
            fn a_new_topic_never_disturbs_the_others(text in doc(), words in "[A-Za-z]{1,8}( [a-z]{1,8}){0,3}\\?") {
                let before = parse(&text);
                let new = add_topic(&text, &format!("- {words}"));
                prop_assert!(new.is_some(), "no place found in:\n{}", text);
                let after = parse(&new.unwrap());
                let words_of = |t: &[Topic]| t.iter().map(|t| (t.text.clone(), t.tags.clone())).collect::<Vec<_>>();
                prop_assert_eq!(words_of(&after.goals), words_of(&before.goals));
                prop_assert_eq!(&after.tags, &before.tags);
                prop_assert_eq!(&after.status, &before.status);
                prop_assert_eq!(after.topics.len(), before.topics.len() + 1);
                prop_assert_eq!(after.topics.iter().filter(|t| t.text == words).count(), 1 + before.topics.iter().filter(|t| t.text == words).count());
                for t in &before.topics {
                    prop_assert!(after.topics.iter().any(|a| a.text == t.text && a.tags == t.tags), "{:?} changed", t);
                }
            }
        }
    }

    mod label_props {
        use super::*;
        use proptest::prelude::*;

        fn chapter() -> impl Strategy<Value = String> {
            let line = prop_oneof![
                "[A-Za-z ?]{1,20}".prop_map(|t| format!("- {t}")),
                "[A-Za-z ]{1,12}".prop_map(|t| format!("  - {t}")),
                Just("```\nLabels: code\n- not a topic\n```".to_string()),
                Just(String::new()),
                "[A-Za-z ]{1,12}".prop_map(|t| format!("## {t}")),
                Just("Status: WIP".to_string()),
            ];
            (proptest::option::of("[A-Za-z]{1,6}(::[A-Za-z]{1,6}){0,2}"), proptest::collection::vec(line, 0..10)).prop_map(|(tags, lines)| {
                let head = tags.map_or_default(|t| format!("Tags: {t}\n\n"));
                format!("{head}{}\n", lines.join("\n"))
            })
        }
        fn label() -> impl Strategy<Value = String> {
            "[ #]{0,2}[A-Za-z0-9]{1,6}(::[A-Za-z0-9]{1,5}){0,3} {0,2}"
        }
        fn bare(doc: &MasteryDoc) -> Vec<(String, Vec<String>)> {
            let extra: Vec<String> = doc.labels.iter().map(|l| norm_tag(l)).collect();
            let filed: Vec<String> = doc.tags.iter().map(|t| norm_tag(t)).collect();
            doc.topics.iter().map(|t| (t.text.clone(), t.tags.iter().filter(|x| !extra.contains(x) || filed.contains(x)).cloned().collect())).collect()
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 600, ..ProptestConfig::default() })]
            // Labels reach every topic, move nothing, change no topic's words, and come off again cleanly.
            #[test]
            fn labels_go_on_and_come_off_without_touching_anything_else(text in chapter(), add in proptest::collection::vec(label(), 1..5)) {
                let before = parse(&text);
                let (with, added) = add_labels(&text, &add);
                let after = parse(&with);
                prop_assert_eq!(chapter_path(&after), chapter_path(&before), "the chapter moved");
                prop_assert_eq!(&after.tags, &before.tags);
                prop_assert_eq!(&after.status, &before.status);
                prop_assert_eq!(bare(&after), bare(&before), "a topic's words or its own tags changed");
                for l in &add {
                    let n = norm_tag(l);
                    for t in &after.topics {
                        prop_assert!(t.tags.contains(&n), "{} is not on {:?}", n, t);
                        prop_assert!(crate::state::tag_matches(&t.tags, l), "/drill {} would not find {:?}", l, t);
                    }
                }
                // No label twice, and adding the same again is no change at all.
                let mut seen: Vec<String> = after.labels.iter().map(|l| norm_tag(l)).collect();
                seen.sort();
                let n = seen.len();
                seen.dedup();
                prop_assert_eq!(seen.len(), n);
                prop_assert_eq!(add_labels(&with, &add), (with.clone(), vec![]));
                // Off again: what was added goes, the topics are as they were.
                let (without, gone) = remove_labels(&with, &added);
                prop_assert_eq!(gone.len(), added.len());
                let end = parse(&without);
                prop_assert_eq!(&end.labels, &before.labels);
                prop_assert_eq!(end.topics.iter().map(|t| (&t.text, &t.tags)).collect::<Vec<_>>(), before.topics.iter().map(|t| (&t.text, &t.tags)).collect::<Vec<_>>());
                prop_assert_eq!(chapter_path(&end), chapter_path(&before));
            }
        }
    }
}
