//! The append-only event log. Everything the app knows about progress is an
//! event; card state, goals and tracker numbers are all derived by replay.
//!
//! Each device appends to its own file (`log/<device>.jsonl`), so two machines
//! never edit the same file and a git merge cannot conflict.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// A grade on one answer. Maps one-to-one onto FSRS ratings.
#[derive(Serialize, Deserialize, schemars::JsonSchema, Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Grade {
    /// ❌ gap (Again)
    Fail,
    /// 🟡 partial (Hard)
    Partial,
    /// ✅ solid (Good)
    Pass,
    /// ✅✅ effortless (Easy)
    Easy,
}

impl Grade {
    pub fn rating(self) -> u32 {
        match self {
            Grade::Fail => 1,
            Grade::Partial => 2,
            Grade::Pass => 3,
            Grade::Easy => 4,
        }
    }

    pub fn from_rating(r: u32) -> Grade {
        match r {
            1 => Grade::Fail,
            2 => Grade::Partial,
            4 => Grade::Easy,
            _ => Grade::Pass,
        }
    }

    pub fn is_pass(self) -> bool {
        matches!(self, Grade::Pass | Grade::Easy)
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Grade::Fail => "❌",
            Grade::Partial => "🟡",
            Grade::Pass => "✅",
            Grade::Easy => "✅✅",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Grade::Fail => "fail",
            Grade::Partial => "partial",
            Grade::Pass => "pass",
            Grade::Easy => "easy",
        }
    }

    pub fn parse(s: &str) -> Option<Grade> {
        match s.trim().to_lowercase().as_str() {
            "fail" | "again" | "gap" | "1" => Some(Grade::Fail),
            "partial" | "hard" | "2" => Some(Grade::Partial),
            "pass" | "good" | "solid" | "3" => Some(Grade::Pass),
            "easy" | "4" => Some(Grade::Easy),
            _ => None,
        }
    }
}

/// One graded answer.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Review {
    /// `<chapter>/<id>`, e.g. `ostep-36/D4`.
    pub key: String,
    pub grade: Option<Grade>,
    /// `drill`, `goal`, `tutor`, `review`.
    #[serde(default)]
    pub mode: String,
    /// Question form: `recall`, `why`, `scenario`, `contrast`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// The question asked for a why/how explanation rather than bare recall.
    #[serde(default)]
    pub elaboration: bool,
    /// Graded by the learner (coding answers), not by the tutor.
    #[serde(default)]
    pub self_reported: bool,
    /// A hint or lookup came before the answer. Aided passes do not count toward mastery.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aided: bool,
    /// Learner's confidence before feedback, 0-100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<u8>,
    /// Seconds from question shown to answer submitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub question: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback: String,
    /// Imported history: counts for pass-days and stats, but the memory state
    /// comes from the `CardSeeded` snapshot that follows it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub imported: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    CardAdded {
        key: String,
        /// `drill` (a MASTERY topic), `outcome` (a MASTERY goal), `probe`, ...
        kind: String,
        item: String,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<String>,
    },
    CardEdited {
        key: String,
        item: String,
        #[serde(default)]
        tags: Vec<String>,
    },
    CardRetired {
        key: String,
    },
    /// Memory state carried over from another tool.
    CardSeeded {
        key: String,
        stability: f32,
        difficulty: f32,
        last_review: Option<DateTime<Utc>>,
        due: Option<DateTime<Utc>>,
    },
    Review(Review),
    /// A free-recall brain dump over a scope, checked by the tutor.
    Dump {
        chapter: String,
        scope: String,
        #[serde(default)]
        predicted: Option<u8>,
        stuck: u32,
        missing: u32,
        wrong: u32,
    },
    /// Active study time, flushed periodically.
    Time {
        mode: String,
        seconds: u32,
    },
    GoalMastered {
        goal: String,
    },
    /// A chapter is work in progress (its topics are not asked yet) or finished.
    ChapterStatus {
        chapter: String,
        wip: bool,
    },
    /// A book (one level) or a section inside one exists, or was taken away while empty.
    Shelf {
        path: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        gone: bool,
    },
    /// A book or section renamed or moved, with everything in it.
    ShelfMoved {
        from: String,
        to: String,
    },
    /// Where a chapter sits: its book and sections, joined with `::`. Empty is unfiled.
    ChapterPlaced {
        chapter: String,
        path: String,
    },
    /// A chapter put on the Removed list, or brought back from it. Nothing is erased.
    ChapterRemoved {
        chapter: String,
        removed: bool,
    },
    /// The learner's own order of what sits directly under a book or section.
    Ordered {
        parent: String,
        items: Vec<String>,
    },
    AnkiSent {
        note_id: i64,
        deck: String,
        front: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card_key: Option<String>,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Envelope {
    pub id: String,
    pub at: DateTime<Utc>,
    pub device: String,
    #[serde(flatten)]
    pub event: Event,
}

/// All events from every device, in time order, plus the file this device appends to.
pub struct Log {
    dir: PathBuf,
    device: String,
    pub events: Vec<Envelope>,
    /// Lines that could not be read (damage on disk). They are left in place.
    pub damaged: usize,
}

impl Log {
    /// Load every `*.jsonl` under `dir`. Unreadable lines are skipped, never fatal.
    pub fn open(dir: &Path, device: &str) -> Result<Log> {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let mut events = Vec::new();
        let mut damaged = 0;
        let mut files: Vec<PathBuf> = fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .collect();
        files.sort();
        for file in files {
            // Bytes, not text: one damaged stretch must not hide the rest of the file.
            let bytes = fs::read(&file).unwrap_or_default();
            for line in String::from_utf8_lossy(&bytes).lines() {
                match serde_json::from_str::<Envelope>(line) {
                    Ok(env) => events.push(env),
                    Err(_) if line.trim().is_empty() => {}
                    Err(_) => damaged += 1,
                }
            }
        }
        events.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        events.dedup_by(|a, b| a.id == b.id);
        Ok(Log { dir: dir.to_path_buf(), device: device.to_string(), events, damaged })
    }

    pub fn append(&mut self, event: Event) -> Result<Envelope> {
        self.append_at(event, Utc::now())
    }

    pub fn append_at(&mut self, event: Event, at: DateTime<Utc>) -> Result<Envelope> {
        let env = Envelope {
            id: uuid::Uuid::new_v4().to_string(),
            at,
            device: self.device.clone(),
            event,
        };
        let path = self.dir.join(format!("{}.jsonl", self.device));
        crate::safe::append_line(&path, &serde_json::to_string(&env)?).with_context(|| format!("writing {}", path.display()))?;
        // Keep time order even when an imported event carries an old timestamp.
        let pos = self.events.partition_point(|e| (e.at, &e.id) <= (env.at, &env.id));
        self.events.insert(pos, env.clone());
        Ok(env)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::Write;

    #[test]
    fn damage_in_the_middle_of_a_log_hides_only_itself() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "dev").unwrap();
        for n in 0..3 {
            log.append(Event::ChapterStatus { chapter: format!("c{n}"), wip: true }).unwrap();
        }
        let file = dir.path().join("dev.jsonl");
        let mut bytes = fs::read(&file).unwrap();
        // Bytes that are not text, where the second record was.
        let first = bytes.iter().position(|b| *b == b'\n').unwrap() + 1;
        for b in bytes.iter_mut().skip(first).take(20) {
            *b = 0xff;
        }
        fs::write(&file, &bytes).unwrap();
        let log = Log::open(dir.path(), "dev").unwrap();
        assert_eq!(log.events.len(), 2);
        assert_eq!(log.damaged, 1);
    }

    #[test]
    fn a_torn_line_from_a_crash_loses_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "a").unwrap();
        log.append(Event::GoalMastered { goal: "g1".into() }).unwrap();
        // The process died halfway through writing the next event.
        let path = dir.path().join("a.jsonl");
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"{\"id\":\"x\",\"at\":\"2026-").unwrap();
        drop(f);
        let mut log = Log::open(dir.path(), "a").unwrap();
        assert_eq!(log.events.len(), 1);
        log.append(Event::GoalMastered { goal: "g2".into() }).unwrap();
        assert_eq!(Log::open(dir.path(), "a").unwrap().events.len(), 2);
    }

    #[test]
    fn round_trip_and_merge_devices() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Log::open(dir.path(), "a").unwrap();
        a.append(Event::CardAdded {
            key: "c/D1".into(),
            kind: "drill".into(),
            item: "What is a bus?".into(),
            tags: vec!["os".into()],
            source: None,
        })
        .unwrap();
        let mut b = Log::open(dir.path(), "b").unwrap();
        assert_eq!(b.events.len(), 1);
        b.append(Event::Review(Review {
            key: "c/D1".into(),
            grade: Some(Grade::Pass),
            mode: "drill".into(),
            ..Default::default()
        }))
        .unwrap();
        let merged = Log::open(dir.path(), "a").unwrap();
        assert_eq!(merged.events.len(), 2);
        assert!(matches!(merged.events[1].event, Event::Review(_)));
        assert!(dir.path().join("a.jsonl").exists() && dir.path().join("b.jsonl").exists());
    }

    #[test]
    fn bad_lines_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("x.jsonl"), "not json\n{}\n").unwrap();
        assert_eq!(Log::open(dir.path(), "a").unwrap().events.len(), 0);
    }
}
