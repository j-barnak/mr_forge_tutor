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
    pub const fn rating(self) -> u32 {
        match self {
            Self::Fail => 1,
            Self::Partial => 2,
            Self::Pass => 3,
            Self::Easy => 4,
        }
    }

    pub const fn from_rating(r: u32) -> Self {
        match r {
            1 => Self::Fail,
            2 => Self::Partial,
            4 => Self::Easy,
            _ => Self::Pass,
        }
    }

    pub const fn is_pass(self) -> bool {
        matches!(self, Self::Pass | Self::Easy)
    }

    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Fail => "❌",
            Self::Partial => "🟡",
            Self::Pass => "✅",
            Self::Easy => "✅✅",
        }
    }

    /// The name on the grade buttons, the same four as every spaced-repetition tool.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Fail => "Again",
            Self::Partial => "Hard",
            Self::Pass => "Good",
            Self::Easy => "Easy",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Fail => "fail",
            Self::Partial => "partial",
            Self::Pass => "pass",
            Self::Easy => "easy",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "fail" | "again" | "gap" | "1" => Some(Self::Fail),
            "partial" | "hard" | "2" => Some(Self::Partial),
            "pass" | "good" | "solid" | "3" => Some(Self::Pass),
            "easy" | "4" => Some(Self::Easy),
            _ => None,
        }
    }
}

/// One graded answer.
// Each flag is a field of the saved record format.
#[allow(clippy::struct_excessive_bools)]
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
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
    /// This record takes back an earlier review (its record id), as if it had
    /// never been graded. It carries no grade of its own; the review is graded
    /// again with an ordinary record. Kept as a field of a kind every version
    /// knows, so an older copy of the app still reads the history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amends: Option<String>,
}

/// The records of reviews that were taken back afterwards. Whatever counts or
/// schedules reviews leaves these out, as if they had never been graded.
pub fn taken_back(events: &[Envelope]) -> std::collections::BTreeSet<&str> {
    events
        .iter()
        .filter_map(|env| match &env.event {
            Event::Review(r) => r.amends.as_deref(),
            _ => None,
        })
        .collect()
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

/// The format this version writes. A record with a higher number was written
/// by a later version of the app and is kept, not interpreted.
pub const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Envelope {
    pub id: String,
    pub at: DateTime<Utc>,
    pub device: String,
    /// Format number. Absent (0) on records from before 0.1.6.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub v: u32,
    #[serde(flatten)]
    pub event: Event,
}

/// Serde hands the field over by reference, whatever its size.
fn is_zero<T: PartialEq + Default>(n: &T) -> bool {
    *n == T::default()
}

/// What one line of a log file turned out to be.
#[derive(Debug, PartialEq)]
pub enum Line {
    Blank,
    Event(Box<Envelope>),
    /// A whole record this version does not understand: a kind, a value or a
    /// format from a later version. Carries the kind it names.
    Newer(String),
    /// Cut off, or not what was written: the checksum or the shape is wrong.
    Damaged,
}

const SEAL: &str = ",\"crc\":\"";

/// A record as its line on disk: the JSON, closed by a CRC-32C of everything
/// before the seal. An older version reads the same line and ignores the seal.
pub fn seal(env: &Envelope) -> Result<String> {
    let body = serde_json::to_string(env)?;
    let open = &body[..body.len() - 1];
    Ok(format!("{open}{SEAL}{:08x}\"}}", crc32c::crc32c(open.as_bytes())))
}

/// Read one line. Never fails: damage and records from a later version are
/// told apart and reported as what they are.
pub fn read_line(line: &str) -> Line {
    let line = line.trim_end_matches('\r');
    if line.trim().is_empty() {
        return Line::Blank;
    }
    // A sealed line must match its checksum exactly, whatever it holds.
    let tail = SEAL.len() + 10;
    let sealed = line.len() > tail && line.is_char_boundary(line.len() - tail) && line[line.len() - tail..].starts_with(SEAL) && line.ends_with("\"}");
    if sealed {
        let (open, rest) = line.split_at(line.len() - tail);
        let sum = &rest[SEAL.len()..SEAL.len() + 8];
        if u32::from_str_radix(sum, 16).ok() != Some(crc32c::crc32c(open.as_bytes())) {
            return Line::Damaged;
        }
    }
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(line) else {
        return Line::Damaged;
    };
    // A record has an id, a time and a kind. Anything else in a log is damage.
    let text = |k: &str| map.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty());
    let (Some(_), Some(at), Some(kind)) = (text("id"), text("at"), text("type")) else {
        return Line::Damaged;
    };
    if at.parse::<DateTime<Utc>>().is_err() {
        return Line::Damaged;
    }
    // From format 1 on every record is sealed, so one without its seal has lost it.
    if !sealed && map.get("v").is_some_and(|v| v.as_u64() != Some(0)) {
        return Line::Damaged;
    }
    let kind = kind.to_string();
    match serde_json::from_value::<Envelope>(serde_json::Value::Object(map)) {
        Ok(env) if env.v <= FORMAT => Line::Event(Box::new(env)),
        _ => Line::Newer(kind),
    }
}

/// All events from every device, in time order, plus the file this device appends to.
pub struct Log {
    dir: PathBuf,
    device: String,
    pub events: Vec<Envelope>,
    /// Lines that could not be read (damage on disk). They are left in place.
    pub damaged: usize,
    /// Whole records written by a later version of the app. They are left in
    /// place and a later version reads them; this one does not act on them.
    pub newer: usize,
}

impl Log {
    /// Load every `*.jsonl` under `dir`. Unreadable lines are skipped, never fatal.
    pub fn open(dir: &Path, device: &str) -> Result<Self> {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let mut events = Vec::new();
        let (mut damaged, mut newer) = (0, 0);
        let mut files: Vec<PathBuf> = fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .collect();
        files.sort();
        for file in files {
            // Bytes, not text: one damaged stretch must not hide the rest of the file.
            let bytes = fs::read(&file).unwrap_or_default();
            for line in String::from_utf8_lossy(&bytes).split('\n') {
                match read_line(line) {
                    Line::Event(env) => events.push(*env),
                    Line::Blank => {}
                    Line::Newer(_) => newer += 1,
                    Line::Damaged => damaged += 1,
                }
            }
        }
        events.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        events.dedup_by(|a, b| a.id == b.id);
        Ok(Self { dir: dir.to_path_buf(), device: device.to_string(), events, damaged, newer })
    }

    pub fn append(&mut self, event: Event) -> Result<Envelope> {
        self.append_at(event, Utc::now())
    }

    pub fn append_at(&mut self, event: Event, at: DateTime<Utc>) -> Result<Envelope> {
        let env = Envelope {
            id: uuid::Uuid::new_v4().to_string(),
            at,
            device: self.device.clone(),
            v: FORMAT,
            event,
        };
        let path = self.dir.join(format!("{}.jsonl", self.device));
        crate::safe::append_line(&path, &seal(&env)?).with_context(|| format!("writing {}", path.display()))?;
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


    const FUTURE: &str = r#"{"id":"f1","at":"2027-03-01T10:00:00Z","device":"other","v":1,"type":"shelf_colour","path":"OS","colour":"red"}"#;

    /// A record as a version before the seal wrote it.
    fn unsealed(line: &str) -> String {
        line.replace(r#""v":1,"#, "")
    }

    fn write(dir: &Path, name: &str, lines: &[&str]) {
        std::fs::write(dir.join(name), lines.join("\n") + "\n").unwrap();
    }

    #[test]
    fn history_from_every_release_reads_whole() {
        for (name, records) in [("log-0.1.4.jsonl", 15), ("log-0.1.5.jsonl", 21), ("log-0.1.6.jsonl", 21), ("log-0.1.7.jsonl", 22)] {
            let dir = tempfile::tempdir().unwrap();
            let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
            std::fs::copy(&from, dir.path().join("fixture.jsonl")).unwrap();
            let log = Log::open(dir.path(), "me").unwrap();
            assert_eq!((log.events.len(), log.newer, log.damaged), (records, 0, 0), "{name}");
        }
    }

    /// The report that started this: 0.1.4 met the book and section records of
    /// 0.1.5 and called them unreadable. Records of a kind this version does
    /// not know are from a later version, and are never counted as damage.
    #[test]
    fn a_kind_from_a_later_version_is_not_damage() {
        let dir = tempfile::tempdir().unwrap();
        let sealed = seal(&Envelope { id: "k".into(), at: Utc::now(), device: "d".into(), v: FORMAT, event: Event::GoalMastered { goal: "g".into() } }).unwrap();
        // The same seal on a kind that does not exist yet.
        let second = FUTURE.replace("f1", "f2");
        let open = second.strip_suffix('}').unwrap();
        let future_sealed = format!("{open}{SEAL}{:08x}\"}}", crc32c::crc32c(open.as_bytes()));
        write(dir.path(), "other.jsonl", &[&unsealed(FUTURE), &sealed, &future_sealed]);
        let log = Log::open(dir.path(), "me").unwrap();
        assert_eq!((log.events.len(), log.newer, log.damaged), (1, 2, 0));
        assert_eq!(read_line(&unsealed(FUTURE)), Line::Newer("shelf_colour".into()));
        // Format 1 without its seal has lost it.
        assert_eq!(read_line(FUTURE), Line::Damaged);
    }

    #[test]
    fn a_later_format_or_value_in_a_known_kind_is_held_not_guessed() {
        // A known kind in a format this version has not seen.
        let later = r#"{"id":"a","at":"2027-03-01T10:00:00Z","device":"d","v":2,"type":"goal_mastered","goal":"g""#;
        let later = format!("{later}{SEAL}{:08x}\"}}", crc32c::crc32c(later.as_bytes()));
        assert_eq!(read_line(&later), Line::Newer("goal_mastered".into()));
        // A grade that does not exist yet: the answer is not turned into something else.
        let grade = r#"{"id":"b","at":"2027-03-01T10:00:00Z","device":"d","type":"review","key":"c/D1","grade":"brilliant","mode":"drill"}"#;
        assert_eq!(read_line(grade), Line::Newer("review".into()));
        // A field that changed its shape.
        let shape = r#"{"id":"c","at":"2027-03-01T10:00:00Z","device":"d","type":"time","mode":"drill","seconds":{"active":3}}"#;
        assert_eq!(read_line(shape), Line::Newer("time".into()));
        // Extra fields on a known kind are simply not used.
        let extra = r#"{"id":"e","at":"2027-03-01T10:00:00Z","device":"d","type":"goal_mastered","goal":"g","by":"tutor","weight":2}"#;
        assert!(matches!(read_line(extra), Line::Event(_)));
    }

    #[test]
    fn records_from_a_later_version_stay_on_disk_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let future = unsealed(FUTURE);
        write(dir.path(), "me.jsonl", &[&future]);
        write(dir.path(), "other.jsonl", &[future.replace("f1", "f9").as_str()]);
        let before = std::fs::read(dir.path().join("other.jsonl")).unwrap();
        let mut log = Log::open(dir.path(), "me").unwrap();
        log.append(Event::GoalMastered { goal: "g".into() }).unwrap();
        // Even in this device's own file, the line is only ever added to.
        let mine = std::fs::read_to_string(dir.path().join("me.jsonl")).unwrap();
        assert!(mine.starts_with(&format!("{future}\n")));
        assert_eq!(std::fs::read(dir.path().join("other.jsonl")).unwrap(), before);
        let log = Log::open(dir.path(), "me").unwrap();
        assert_eq!((log.events.len(), log.newer, log.damaged), (1, 2, 0));
    }

    fn sealed_line() -> String {
        seal(&Envelope { id: "k1".into(), at: Utc::now(), device: "d".into(), v: FORMAT, event: Event::ChapterPlaced { chapter: "io".into(), path: "Operating Systems".into() } }).unwrap()
    }

    #[test]
    fn the_checksum_catches_every_single_changed_byte() {
        let line = sealed_line();
        assert!(matches!(read_line(&line), Line::Event(_)));
        for at in 0..line.len() {
            for with in *b"x0 \"}" {
                let mut bytes = line.clone().into_bytes();
                if bytes[at] == with {
                    continue;
                }
                bytes[at] = with;
                let changed = String::from_utf8_lossy(&bytes).to_string();
                assert_eq!(read_line(&changed), Line::Damaged, "byte {at} set to {:?}: {changed}", with as char);
            }
        }
    }

    #[test]
    fn a_cut_off_line_and_a_line_with_another_lines_seal_are_damage() {
        let line = sealed_line();
        for cut in 1..line.len() {
            if line.is_char_boundary(cut) {
                assert_eq!(read_line(&line[..cut]), Line::Damaged, "cut at {cut}");
            }
        }
        // One record's body under another record's checksum.
        let other = seal(&Envelope { id: "k2".into(), at: Utc::now(), device: "d".into(), v: FORMAT, event: Event::GoalMastered { goal: "g".into() } }).unwrap();
        let swapped = format!("{}{}", &line[..line.len() - 10], &other[other.len() - 10..]);
        assert_eq!(read_line(&swapped), Line::Damaged);
        // Two lines run together, as when a newline is lost.
        assert_eq!(read_line(&format!("{line}{other}")), Line::Damaged);
    }

    #[test]
    fn things_that_are_not_records_are_damage() {
        for line in ["not json", "{}", "[1,2]", "42", "null", r#"{"id":"a","type":"shelf"}"#, r#"{"id":"a","at":"yesterday","type":"shelf","path":"x"}"#, r#"{"id":"","at":"2027-03-01T10:00:00Z","type":"x"}"#] {
            assert_eq!(read_line(line), Line::Damaged, "{line}");
        }
        assert_eq!(read_line("   "), Line::Blank);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("x.jsonl"), "not json\n{}\n").unwrap();
        let log = Log::open(dir.path(), "a").unwrap();
        assert_eq!((log.events.len(), log.newer, log.damaged), (0, 0, 2));
    }

    /// The reader of 0.1.5, as released: the seal must not trouble it.
    #[test]
    fn the_last_release_reads_a_sealed_line() {
        #[derive(Deserialize)]
        struct Before {
            id: String,
            #[serde(flatten)]
            event: Event,
        }
        let read: Before = serde_json::from_str(&sealed_line()).unwrap();
        assert_eq!(read.id, "k1");
        assert!(matches!(read.event, Event::ChapterPlaced { .. }));
    }

    mod mix {
        use super::*;
        use proptest::prelude::*;

        #[derive(Clone, Debug)]
        enum Kind {
            Known,
            Old,
            Future,
            FutureSealed,
            Flipped(usize),
            Cut(usize),
            Junk(String),
            Blank,
        }

        fn kind() -> impl Strategy<Value = Kind> {
            prop_oneof![
                3 => Just(Kind::Known),
                2 => Just(Kind::Old),
                2 => Just(Kind::Future),
                1 => Just(Kind::FutureSealed),
                2 => any::<usize>().prop_map(Kind::Flipped),
                2 => any::<usize>().prop_map(Kind::Cut),
                1 => "[ -~]{0,40}".prop_map(Kind::Junk),
                1 => Just(Kind::Blank),
            ]
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

            /// Any mix of known, older, later and spoiled lines, over several
            /// files: each is counted as exactly what it is, and nothing panics.
            #[test]
            fn every_line_is_counted_as_what_it_is(kinds in proptest::collection::vec((kind(), 0..3usize), 0..60)) {
                let dir = tempfile::tempdir().unwrap();
                let mut files = vec![String::new(); 3];
                let (mut known, mut newer, mut damaged) = (0, 0, 0);
                for (n, (kind, file)) in kinds.iter().enumerate() {
                    let env = Envelope { id: format!("id-{n}"), at: Utc::now(), device: "d".into(), v: FORMAT, event: Event::Shelf { path: format!("Book {n}"), gone: n % 2 == 0 } };
                    let sealed = seal(&env).unwrap();
                    let line = match kind {
                        Kind::Known => { known += 1; sealed }
                        Kind::Old => { known += 1; serde_json::to_string(&Envelope { v: 0, ..env }).unwrap() }
                        Kind::Future => { newer += 1; unsealed(FUTURE).replace("f1", &format!("f-{n}")) }
                        Kind::FutureSealed => {
                            newer += 1;
                            let body = FUTURE.replace("f1", &format!("f-{n}"));
                            let open = body.strip_suffix('}').unwrap();
                            format!("{open}{SEAL}{:08x}\"}}", crc32c::crc32c(open.as_bytes()))
                        }
                        Kind::Flipped(at) => {
                            damaged += 1;
                            let mut bytes = sealed.into_bytes();
                            let at = at % bytes.len();
                            bytes[at] = if bytes[at] == b'#' { b'%' } else { b'#' };
                            String::from_utf8(bytes).unwrap()
                        }
                        Kind::Cut(at) => { damaged += 1; sealed[..=at % (sealed.len() - 1)].to_string() }
                        Kind::Junk(text) => { if !text.trim().is_empty() { damaged += 1; } text.clone() }
                        Kind::Blank => String::new(),
                    };
                    files[*file].push_str(&line);
                    files[*file].push('\n');
                }
                for (n, text) in files.iter().enumerate() {
                    std::fs::write(dir.path().join(format!("dev{n}.jsonl")), text).unwrap();
                }
                let log = Log::open(dir.path(), "me").unwrap();
                prop_assert_eq!((log.events.len(), log.newer, log.damaged), (known, newer, damaged));
            }

            /// Whatever bytes a file holds, opening it does not fail.
            #[test]
            fn any_bytes_open(bytes in proptest::collection::vec(any::<u8>(), 0..600)) {
                let dir = tempfile::tempdir().unwrap();
                std::fs::write(dir.path().join("x.jsonl"), &bytes).unwrap();
                prop_assert!(Log::open(dir.path(), "me").is_ok());
            }
        }
    }
}
