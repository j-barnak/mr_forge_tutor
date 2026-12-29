//! One-time import from a `BookDojo` folder.
//!
//! Brings over every chapter's EXCERPT and MASTERY, the drill cards with their
//! exact memory state, the review history, the drill goals and the FSRS
//! settings. Running it twice changes nothing the second time. The `BookDojo`
//! folder is only read.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;

use crate::config::Workspace;
use crate::events::{Event, Grade, Log, Review};
use crate::state::{Scheduler, State};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ImportReport {
    pub chapters: usize,
    pub cards: usize,
    pub reviews: usize,
    pub goals: usize,
    /// Outcome rows the old tutor reworded; rebuilt from each chapter's own goals instead.
    pub skipped_rows: usize,
    /// Rows of the old tutor's tracker (goals, probes, theory, exercises, challenges), kept with their history.
    pub tracker_rows: usize,
    /// Anki cards from the old `cards/` files, now in the card editor.
    pub anki_cards: usize,
    pub settings: bool,
    /// Chapters that came over without their text: not drillable until it is added.
    pub no_text: Vec<String>,
}

impl ImportReport {
    pub fn summary(&self) -> String {
        format!(
            "imported {} chapters, {} topics, {} tutor-tracker rows, {} reviews, {} goals, {} Anki cards{}{}",
            self.chapters,
            self.cards,
            self.tracker_rows,
            self.reviews,
            self.goals,
            self.anki_cards,
            if self.settings { ", FSRS settings" } else { "" },
            if self.skipped_rows > 0 { format!("; {} outcome rows are rebuilt from each chapter's goals instead", self.skipped_rows) } else { String::new() },
        ) + &if self.no_text.is_empty() { String::new() } else { format!("; without their text, so not asked until it is added: {}", self.no_text.join(", ")) }
    }
}

fn time(v: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v.as_str()?).ok().map(|d| d.with_timezone(&Utc))
}

fn copy_if_missing(from: &Path, to: &Path) -> Result<bool> {
    if !from.exists() || to.exists() {
        return Ok(false);
    }
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::copy(from, to).with_context(|| format!("copying {}", from.display()))?;
    Ok(true)
}

/// The learner's topics without the old tool's instructions: template
/// comments, its settings lines and its fixed heading go; every line the
/// learner wrote stays as it is.
pub fn clean_mastery(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let (mut in_comment, mut in_fence) = (false, false);
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") && !in_comment {
            in_fence = !in_fence;
        }
        if !in_fence {
            if in_comment {
                in_comment = !t.contains("-->");
                continue;
            }
            if t.starts_with("<!--") {
                in_comment = !t.contains("-->");
                continue;
            }
            let setting = ["Mode:", "Modes:", "Domain:", "Language:", "Status:"].iter().any(|k| line.starts_with(k));
            if setting || t.eq_ignore_ascii_case("# Mastery goals") {
                continue;
            }
            if t.is_empty() && out.last().is_none_or(|l| l.trim().is_empty()) {
                continue;
            }
        }
        out.push(line);
    }
    out.join("\n").trim().to_string() + "\n"
}

pub fn import_bookdojo(src: &Path, ws: &Workspace, log: &mut Log, sched: &Scheduler) -> Result<ImportReport> {
    anyhow::ensure!(src.join("state/fsrs").exists() || src.join("archive").exists(), "{} does not look like a BookDojo folder", src.display());
    let mut report = ImportReport::default();

    // Settings first, so imported memory state is read with the parameters that made it.
    if let Ok(text) = fs::read_to_string(src.join("state/fsrs/config.json")) {
        if let Ok(old) = serde_json::from_str::<Value>(&text) {
            let mut cfg = ws.config();
            if let Some(r) = old["desired_retention"].as_f64() {
                cfg.desired_retention = r as f32;
            }
            if let Some(m) = old["maximum_interval"].as_u64() {
                cfg.maximum_interval = m as u32;
            }
            if let Some(p) = old["parameters"].as_array() {
                let params: Vec<f32> = p.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
                if matches!(params.len(), 17 | 19 | 21 | 34) {
                    cfg.fsrs_parameters = params;
                }
            }
            if let Ok(anki) = fs::read_to_string(src.join("state/anki/config.json")) {
                if let Some(url) = serde_json::from_str::<Value>(&anki).ok().and_then(|v| v["url"].as_str().map(str::to_string)) {
                    cfg.anki_url = url;
                }
            }
            if cfg != ws.config() {
                ws.save_config(&cfg)?;
                report.settings = true;
            }
        }
    }

    // Chapters: every archived excerpt.
    if let Ok(entries) = fs::read_dir(src.join("archive")) {
        for entry in entries.flatten() {
            let dir = entry.path();
            let Some(slug) = dir.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            if !dir.join("MASTERY.md").exists() {
                continue;
            }
            let a = !ws.mastery(&slug).exists();
            if a {
                fs::create_dir_all(ws.chapter_dir(&slug))?;
                crate::safe::write_atomic(&ws.mastery(&slug), clean_mastery(&fs::read_to_string(dir.join("MASTERY.md"))?))?;
            }
            // The text is the other half of the chapter: brought over if there is none here yet
            // (a missing file, or the empty template), never over text that is already there.
            let from = dir.join("EXCERPT.md");
            let b = if !ws.has_text(&slug) && fs::read_to_string(&from).is_ok_and(|t| !crate::config::excerpt_is_blank(&t)) {
                fs::copy(&from, ws.excerpt(&slug)).with_context(|| format!("copying {}", from.display()))?;
                true
            } else {
                copy_if_missing(&from, &ws.excerpt(&slug))?
            };
            report.chapters += usize::from(a || b);
            if !ws.has_text(&slug) {
                report.no_text.push(slug);
            }
        }
    }

    // Cards and their history.
    let cards: BTreeMap<String, Value> = fs::read_to_string(src.join("state/fsrs/cards.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let mut history: BTreeMap<String, Vec<(DateTime<Utc>, Grade)>> = BTreeMap::new();
    if let Ok(text) = fs::read_to_string(src.join("state/fsrs/reviews.jsonl")) {
        for line in text.lines() {
            let Ok(r) = serde_json::from_str::<Value>(line) else { continue };
            let (Some(ex), Some(id), Some(at)) = (r["excerpt"].as_str(), r["id"].as_str(), time(&r["review_datetime"])) else { continue };
            let grade = r["grade"].as_str().and_then(Grade::parse).unwrap_or_else(|| Grade::from_rating(r["rating"].as_u64().unwrap_or(3) as u32));
            history.entry(format!("{ex}/{id}")).or_default().push((at, grade));
        }
    }
    let existing = State::replay(&log.events, sched);
    for (key, card) in &cards {
        let kind = card["kind"].as_str().unwrap_or("");
        // Outcome rows were reworded by the old tutor; they are rebuilt from each
        // chapter's own `## Goals` bullets instead.
        if kind == "outcome" || kind.is_empty() {
            report.skipped_rows += 1;
            continue;
        }
        if existing.cards.contains_key(key) {
            continue;
        }
        // Rows of the old tutor's tracker are kept with their history. They are
        // marked as coming from it, so editing a chapter's topics never retires them.
        let tracker = kind != "drill";
        let reviews = history.remove(key).unwrap_or_default();
        let last = time(&card["last_review"]);
        // The card must exist before its first review in the log's time order.
        let born = reviews.iter().map(|r| r.0).chain(last).min().unwrap_or_else(Utc::now) - Duration::hours(1);
        let tags = card["tags"].as_array().map_or_default(|t| t.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
        log.append_at(
            Event::CardAdded {
                key: key.clone(),
                kind: kind.to_string(),
                item: card["item"].as_str().unwrap_or("").to_string(),
                tags,
                source: card["source"].as_str().map(str::to_string).or_else(|| tracker.then(|| "bookdojo".to_string())),
            },
            born,
        )?;
        if tracker {
            report.tracker_rows += 1;
        } else {
            report.cards += 1;
        }
        let mut latest = born;
        for (at, grade) in reviews {
            log.append_at(
                Event::Review(Review { key: key.clone(), grade: Some(grade), mode: "drill".into(), imported: true, ..Default::default() }),
                at,
            )?;
            latest = latest.max(at);
            report.reviews += 1;
        }
        if let (Some(last), Some(s), Some(d)) = (last, card["stability"].as_f64(), card["difficulty"].as_f64()) {
            log.append_at(
                Event::CardSeeded { key: key.clone(), stability: s as f32, difficulty: d as f32, last_review: Some(last), due: time(&card["due"]) },
                latest.max(last) + Duration::seconds(1),
            )?;
        }
    }

    // Drill goals: carried over only into an untouched GOALS.md.
    if let Ok(old) = fs::read_to_string(src.join("DRILL_GOALS.md")) {
        let goals = crate::goals::parse(&old);
        let current = fs::read_to_string(ws.goals()).unwrap_or_default();
        if !goals.is_empty() && crate::goals::parse(&current).is_empty() {
            let from = old.lines().position(|l| l.starts_with("## Goal") && !l.contains('<')).unwrap_or(0);
            // Skip the commented format example at the top of the old file.
            let body: Vec<&str> = old.lines().collect();
            let start = body.iter().rposition(|l| l.trim() == "-->").map_or(from, |i| i + 1);
            crate::safe::write_atomic(&ws.goals(), format!("{}\n{}\n", current.trim_end(), body[start..].join("\n").trim()))?;
            report.goals = goals.len();
        }
    }

    report.anki_cards = import_anki_cards(src, ws, log)?;
    Ok(report)
}

/// One card of an old `cards/anki-*.md` file.
#[derive(Default, Debug, PartialEq)]
struct OldCard {
    front: String,
    back: String,
    tags: String,
    rows: String,
    note_id: Option<i64>,
    rejected: bool,
}

fn old_cards(text: &str) -> (String, String, Vec<OldCard>) {
    let (mut deck, mut slug, mut cards) = (String::new(), String::new(), Vec::<OldCard>::new());
    let mut cur: Option<OldCard> = None;
    // Which field a continuation line belongs to: 1 Front, 2 Back.
    let mut field = 0;
    for line in text.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("TARGET DECK:") {
            deck = v.trim().to_string();
        } else if let Some(v) = t.strip_prefix("SLUG:") {
            slug = v.trim().to_string();
        } else if t == "START" {
            cur = Some(OldCard::default());
            field = 0;
        } else if t == "END" {
            cards.extend(cur.take());
        } else if let Some(card) = cur.as_mut() {
            // A cloze card has its sentence under `Text:`; here that is its Front.
            if let Some(v) = line.strip_prefix("Front:").or_else(|| line.strip_prefix("Text:")) {
                card.front = v.trim().to_string();
                field = 1;
            } else if let Some(v) = line.strip_prefix("Back:").or_else(|| line.strip_prefix("Extra:")).or_else(|| line.strip_prefix("Back Extra:")) {
                card.back = v.trim().to_string();
                field = 2;
            } else if let Some(v) = line.strip_prefix("Tags:") {
                card.tags = v.trim().to_string();
                field = 0;
            } else if let Some(v) = line.strip_prefix("Rows:") {
                card.rows = v.trim().to_string();
                field = 0;
            } else if field == 1 {
                card.front = format!("{}\n{line}", card.front);
            } else if field == 2 {
                card.back = format!("{}\n{line}", card.back);
            }
        } else if let Some(last) = cards.last_mut() {
            // Status and note id follow the card they belong to.
            if t.starts_with("<!-- STATUS:") {
                last.rejected = t.contains("rejected");
            } else if let Some(id) = t.strip_prefix("<!--ID:").and_then(|r| r.trim_end_matches("-->").trim().parse().ok()) {
                last.note_id = Some(id);
            }
        }
    }
    (deck, slug, cards)
}

/// Bring the old Anki card files into the card editor. A card already there
/// (same note, or same Front) is left alone, so importing twice adds nothing.
fn import_anki_cards(src: &Path, ws: &Workspace, log: &mut Log) -> Result<usize> {
    let Ok(entries) = fs::read_dir(src.join("cards")) else { return Ok(0) };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")).collect();
    files.sort();
    let current = fs::read_to_string(ws.cards()).unwrap_or_default();
    let have = crate::cards::parse(&current);
    let sent: std::collections::BTreeSet<i64> = log.events.iter().filter_map(|e| if let Event::AnkiSent { note_id, .. } = &e.event { Some(*note_id) } else { None }).collect();
    let mut added = String::new();
    let mut count = 0;
    for file in files {
        let (deck, slug, cards) = old_cards(&fs::read_to_string(&file)?);
        for card in cards.into_iter().filter(|c| !c.rejected && !c.front.trim().is_empty()) {
            let known = have.iter().any(|h| (card.note_id.is_some() && h.note_id == card.note_id) || h.front.trim() == card.front.trim());
            if known {
                continue;
            }
            let key = card.rows.split_whitespace().next().filter(|_| !slug.is_empty()).map(|row| format!("{slug}/{row}"));
            let _ = writeln!(added, "\nDeck: {deck}\nTags: {}", card.tags);
            if let Some(key) = &key {
                let _ = writeln!(added, "Source: {key}");
            }
            let _ = writeln!(added, "\n## Front\n\n{}\n\n## Back\n\n{}", card.front.trim(), card.back.trim());
            if let Some(id) = card.note_id {
                // Sent as it stands, so a later edit is noticed and vetted again.
                let as_sent = crate::cards::Card {
                    deck: deck.clone(),
                    tags: card.tags.split([' ', ',']).map(|t| t.trim().trim_start_matches('#').to_string()).filter(|t| !t.is_empty()).collect(),
                    front: card.front.trim().to_string(),
                    back: card.back.trim().to_string(),
                    ..Default::default()
                };
                let _ = writeln!(added, "<!-- anki: {id} {} -->", as_sent.fingerprint());
                if !sent.contains(&id) {
                    log.append(Event::AnkiSent { note_id: id, deck: deck.clone(), front: card.front.trim().to_string(), card_key: key })?;
                }
            }
            count += 1;
        }
    }
    if count > 0 {
        // An untouched editor (just the blank template) is replaced; anything written there stays on top.
        let keep = if have.iter().all(|c| c.front.is_empty() && c.back.is_empty()) { String::new() } else { format!("{}\n", current.trim_end()) };
        crate::safe::write_atomic(&ws.cards(), format!("{keep}{}", added.trim_start()))?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::state::Memory;

    fn fake_bookdojo(root: &Path) {
        fs::create_dir_all(root.join("state/fsrs")).unwrap();
        fs::create_dir_all(root.join("archive/ostep-36")).unwrap();
        fs::write(root.join("archive/ostep-36/MASTERY.md"), "Tags: OS\n\n## Topics\n\n- What is a bus?\n").unwrap();
        fs::write(root.join("archive/ostep-36/EXCERPT.md"), "# I/O Devices\n\nA bus connects devices to the CPU.\n").unwrap();
        fs::write(
            root.join("state/fsrs/config.json"),
            r#"{"desired_retention": 0.9, "maximum_interval": 180, "parameters": [0.2172,1.2931,2.3065,8.2956,6.4133,0.8334,3.0194,0.001,1.8722,0.1666,0.796,1.4835,0.0614,0.2629,1.6483,0.6014,1.8729,0.5425,0.0912,0.0658,0.1542]}"#,
        )
        .unwrap();
        fs::write(
            root.join("state/fsrs/cards.json"),
            r#"{
              "ostep-36/D1": {"excerpt":"ostep-36","item_id":"D1","kind":"drill","item":"What is a bus?","tags":["os"],
                 "stability":4.25,"difficulty":5.5,"last_review":"2026-11-02T10:00:00+00:00","due":"2026-11-06T10:00:00+00:00"},
              "ostep-36/D2": {"excerpt":"ostep-36","item_id":"D2","kind":"drill","item":"Never asked","tags":[],
                 "stability":null,"difficulty":null,"last_review":null,"due":null},
              "ostep-36/G1": {"excerpt":"ostep-36","item_id":"G1","kind":"goal","item":"tracker row","tags":[]},
              "ostep-36/O1": {"excerpt":"ostep-36","item_id":"O1","kind":"outcome","item":"reworded outcome","tags":[]}
            }"#,
        )
        .unwrap();
        fs::write(
            root.join("state/fsrs/reviews.jsonl"),
            "{\"rating\":1,\"review_datetime\":\"2026-11-01T10:00:00+00:00\",\"excerpt\":\"ostep-36\",\"id\":\"D1\",\"grade\":\"fail\"}\n{\"rating\":3,\"review_datetime\":\"2026-11-02T10:00:00+00:00\",\"excerpt\":\"ostep-36\",\"id\":\"D1\",\"grade\":\"pass\"}\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("cards")).unwrap();
        fs::write(
            root.join("cards/anki-ostep-36-2026-11-02.md"),
            "TARGET DECK: BookDojo::OS\nSLUG: ostep-36\n<!-- Vet every card -->\n# Session Cards\nSTART\nBasic\nFront: What is a bus?\nBack: A shared set of wires.\n\n```c\nint x;\n```\nTags: os io\nRows: D1 G1\nEND\n<!-- STATUS: approved -->\n<!--ID: 1796001328524-->\n\nSTART\nBasic\nFront: Rejected one?\nBack: No.\nTags: os\nRows: D1\nEND\n<!-- STATUS: rejected -->\n\nSTART\nBasic\nFront: Not sent yet?\nBack: Pending.\nTags: os\nRows: D2\nEND\n<!-- STATUS: pending -->\n",
        )
        .unwrap();
        fs::write(
            root.join("DRILL_GOALS.md"),
            "# Drill goals\n\n<!-- Format:\n## Goal g1 · <short title>\n-->\n\n## Goal g1 · IO basics\nOutcome: I can explain buses\nCards:\n- ostep-36/D1  \"What is a bus?\"\n",
        )
        .unwrap();
    }

    #[test]
    fn cleaning_drops_boilerplate_and_keeps_every_topic() {
        let old = "# Mastery goals\n\n<!-- Optional overrides:\nModes: theory\n-->\n\nModes: theory\nDomain: general\nTags: OS, OS::IO\n\n## Goals\n\n<!-- Outcomes -->\n\n- I can explain a bus\n\n## Topics\n- What is a bus?\n- What is wrong with:\n```c\n<!-- not a comment -->\nMode: x\n```\n";
        let clean = clean_mastery(old);
        assert_eq!(clean, "Tags: OS, OS::IO\n\n## Goals\n\n- I can explain a bus\n\n## Topics\n- What is a bus?\n- What is wrong with:\n```c\n<!-- not a comment -->\nMode: x\n```\n");
        let (a, b) = (crate::mastery::parse(old), crate::mastery::parse(&clean));
        let texts = |d: &crate::mastery::MasteryDoc| d.topics.iter().chain(d.goals.iter()).map(|t| (t.text.clone(), t.tags.clone())).collect::<Vec<_>>();
        assert_eq!(texts(&a), texts(&b));
    }

    #[test]
    fn a_chapter_arrives_as_a_pair_and_a_second_import_fills_a_missing_half() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("BookDojo");
        fake_bookdojo(&src);
        let text = fs::read_to_string(src.join("archive/ostep-36/EXCERPT.md")).unwrap();
        // The old tool's copy has no text yet: the chapter arrives, named as needing it.
        fs::write(src.join("archive/ostep-36/EXCERPT.md"), "# I/O Devices\n").unwrap();
        let ws = Workspace::open(&dir.path().join("data")).unwrap();
        let mut log = Log::open(&ws.log_dir(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let r = import_bookdojo(&src, &ws, &mut log, &sched).unwrap();
        assert_eq!(r.no_text, vec!["ostep-36"]);
        assert!(r.summary().contains("ostep-36"));
        assert!(!ws.has_text("ostep-36"));
        assert_eq!(ws.without_text().into_iter().collect::<Vec<_>>(), vec!["ostep-36"]);

        // The text turns up there later: importing again fills it in, byte for byte.
        fs::write(src.join("archive/ostep-36/EXCERPT.md"), &text).unwrap();
        let r = import_bookdojo(&src, &ws, &mut log, &sched).unwrap();
        assert_eq!(r.no_text.len(), 0);
        assert_eq!(fs::read_to_string(ws.excerpt("ostep-36")).unwrap(), text);

        // Either half changed here is never overwritten by another import.
        fs::write(ws.excerpt("ostep-36"), "# I/O Devices\n\nMy own corrected text.\n").unwrap();
        fs::write(ws.mastery("ostep-36"), "## Topics\n\n- My own topic?\n").unwrap();
        import_bookdojo(&src, &ws, &mut log, &sched).unwrap();
        assert!(fs::read_to_string(ws.excerpt("ostep-36")).unwrap().contains("My own corrected text."));
        assert!(fs::read_to_string(ws.mastery("ostep-36")).unwrap().contains("My own topic?"));
    }

    /// Every chapter of the real `BookDojo` folder, when it is there, arrives with its text byte for byte.
    #[test]
    fn every_sample_chapter_arrives_paired() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Sample/BookDojo");
        if !src.join("archive").exists() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::open(dir.path()).unwrap();
        let mut log = Log::open(&ws.log_dir(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let r = import_bookdojo(&src, &ws, &mut log, &sched).unwrap();
        assert!(r.no_text.is_empty(), "{:?}", r.no_text);
        let mut n = 0;
        for entry in fs::read_dir(src.join("archive")).unwrap().flatten() {
            let slug = entry.file_name().to_string_lossy().to_string();
            if !entry.path().join("MASTERY.md").exists() {
                continue;
            }
            n += 1;
            assert_eq!(fs::read(entry.path().join("EXCERPT.md")).unwrap(), fs::read(ws.excerpt(&slug)).unwrap(), "{slug}");
            assert!(!crate::mastery::parse(&fs::read_to_string(ws.mastery(&slug)).unwrap()).topics.is_empty(), "{slug}");
        }
        assert!(n >= 23, "{n}");
        assert!(ws.without_text().is_empty());
    }

    #[test]
    fn imports_once_with_exact_memory_state() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("BookDojo");
        fake_bookdojo(&src);
        let ws = Workspace::open(&dir.path().join("data")).unwrap();
        let mut log = Log::open(&ws.log_dir(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();

        let r = import_bookdojo(&src, &ws, &mut log, &sched).unwrap();
        assert_eq!(r, ImportReport { chapters: 1, cards: 2, reviews: 2, goals: 1, skipped_rows: 1, tracker_rows: 1, anki_cards: 2, settings: true, no_text: vec![] });
        assert_eq!(ws.chapters(), vec!["ostep-36"]);
        assert_eq!(ws.config().desired_retention, 0.9);
        assert_eq!(ws.config().maximum_interval, 180);

        let log = Log::open(&ws.log_dir(), "t").unwrap();
        let state = State::replay(&log.events, &sched);
        let d1 = &state.cards["ostep-36/D1"];
        assert_eq!(d1.memory, Some(Memory { stability: 4.25, difficulty: 5.5 }));
        assert_eq!(d1.history.len(), 2);
        assert_eq!(d1.pass_days(), 1);
        assert_eq!(d1.tags, vec!["os"]);
        assert!(state.cards["ostep-36/D2"].is_new());
        // A row of the old tutor's tracker is kept, marked as such, and never drilled or retired by an edit.
        let g1 = &state.cards["ostep-36/G1"];
        assert_eq!((g1.kind.as_str(), g1.source.as_deref()), ("goal", Some("bookdojo")));
        assert!(!state.cards.contains_key("ostep-36/O1"));
        assert_eq!(crate::drill::pool(&state, &crate::drill::Scope::Chapter("ostep-36".into())).len(), 2);

        // Anki cards arrive in the card editor: code kept, the note id kept, the rejected one left out.
        let cards = crate::cards::parse(&fs::read_to_string(ws.cards()).unwrap());
        assert_eq!(cards.len(), 2);
        assert_eq!((cards[0].deck.as_str(), cards[0].front.as_str(), cards[0].note_id), ("BookDojo::OS", "What is a bus?", Some(1_796_001_328_524)));
        assert!(cards[0].back.contains("```c\nint x;\n```") && cards[0].source.as_deref() == Some("ostep-36/D1"));
        assert_eq!((cards[1].front.as_str(), cards[1].note_id), ("Not sent yet?", None));
        assert_eq!((cards[0].state(), cards[1].state()), (crate::cards::CardState::Sent, crate::cards::CardState::ToVet));
        assert!(crate::cards::lint(&fs::read_to_string(ws.cards()).unwrap()).iter().all(|d| d.severity != crate::cards::Severity::Error));
        assert_eq!(log.events.iter().filter(|e| matches!(e.event, Event::AnkiSent { note_id: 1_796_001_328_524, .. })).count(), 1);

        let goals = crate::goals::parse(&fs::read_to_string(ws.goals()).unwrap());
        assert_eq!(goals.len(), 1);
        assert_eq!(goals[0].cards, vec!["ostep-36/D1"]);

        // The chapter's MASTERY.md matches the imported card, so syncing adds nothing.
        let doc = crate::mastery::parse(&fs::read_to_string(ws.mastery("ostep-36")).unwrap());
        let events = crate::mastery::sync_events(&state, "ostep-36", &doc);
        assert_eq!(events, vec![Event::CardRetired { key: "ostep-36/D2".into() }]);

        // A second run is a no-op.
        let mut log = Log::open(&ws.log_dir(), "t").unwrap();
        let n = log.events.len();
        let again = import_bookdojo(&src, &ws, &mut log, &sched).unwrap();
        assert_eq!((again.cards, again.reviews, again.chapters, again.goals), (0, 0, 0, 0));
        assert_eq!(log.events.len(), n);
    }
}
