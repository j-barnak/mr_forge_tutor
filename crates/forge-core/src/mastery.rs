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

#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    pub text: String,
    pub tags: Vec<String>,
    /// 1-based line of the bullet in the file.
    pub line: usize,
    /// Describes something to build; shown under goals, never drilled.
    pub build: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MasteryDoc {
    /// Chapter-level tags from the `Tags:` line, as written.
    pub tags: Vec<String>,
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
            tags.extend(doc.tags.iter().map(|t| norm_tag(t)));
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
            topic.text.push_str(" — ");
            topic.text.push_str(text.trim());
        } else if let (false, Some((topic, _))) = (trimmed.is_empty(), current.as_mut()) {
            topic.text.push(' ');
            topic.text.push_str(trimmed);
        }
    }
    flush(&mut current, &mut doc);
    doc
}

/// Strip `#Tag::Sub` tokens from a bullet; returns the text and the normalised tags.
fn split_tags(text: &str) -> (String, Vec<String>) {
    // Tags are only recognised in the prose before any code.
    let (head, code) = text.split_once("\n").map_or((text, ""), |(h, c)| (h, c));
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
        .max_by_key(|parts| parts.len())
        .unwrap_or_default()
}

/// The topics text with its `Tags:` line set to `tags` (added at the top if there was none).
pub fn with_tags(text: &str, tags: &str) -> String {
    let line = format!("Tags: {}", tags.trim());
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut in_fence = false;
    for l in lines.iter_mut() {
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
        match best {
            Some((_, card)) => {
                used.insert(&card.key);
                out.push(Event::CardEdited { key: card.key.clone(), item: topic.text.clone(), tags: topic.tags.clone() });
            }
            None => {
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
        assert_eq!(doc.topics[1].text, "What is the problem with:\n```python\ndef f(e):\n    # not a heading\n    - e\n``` Could it handle nesting?");
        assert_eq!(doc.topics[2].text, "Third");
        assert_eq!(doc.goals.len(), 1);
    }

    #[test]
    fn a_chapter_sits_under_its_most_specific_tag() {
        assert_eq!(chapter_path(&parse("Tags: OS, OS::OSTEP::IO\n\n## Topics\n- a?\n")), vec!["OS", "OSTEP", "IO"]);
        assert!(chapter_path(&parse("## Topics\n- a?\n")).is_empty());
        let retagged = with_tags("Tags: OS\n\n## Topics\n- a?\n", "OS::OSTEP::IO");
        assert_eq!(retagged, "Tags: OS::OSTEP::IO\n\n## Topics\n- a?\n");
        assert_eq!(with_tags("## Topics\n- a?\n", "Crypto::CryptoHack"), "Tags: Crypto::CryptoHack\n\n## Topics\n- a?\n");
        // A place replaces the tag that placed the chapter; other tags stay.
        let moved = with_place("Tags: Hardware, OS::OSTEP::IO\n\n## Topics\n- a?\n", "Systems::OSTEP");
        assert_eq!(moved, "Tags: Hardware, Systems::OSTEP\n\n## Topics\n- a?\n");
        assert_eq!(chapter_path(&parse(&moved)).join("::"), "Systems::OSTEP");
        assert_eq!(chapter_path(&parse(&with_place("## Topics\n- a?\n", "A::B"))).join("::"), "A::B");
        assert!(chapter_path(&parse(&with_place(&moved, ""))).is_empty());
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
        let live: Vec<&str> = state.live_cards().filter(|c| c.kind == "drill").map(|c| c.item.as_str()).collect();
        assert_eq!(live.len(), 4);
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
}
