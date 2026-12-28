//! Card state derived from the event log, and the FSRS scheduler that drives it.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, Local, NaiveDate, Utc};
use fsrs::{MemoryState, FSRS};

use crate::config::Config;
use crate::events::{Envelope, Event, Grade};

/// Local calendar date of a timestamp. "Today" and "a different day" are
/// always judged in the learner's own timezone.
pub fn local_date(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Local).date_naive()
}

pub struct Scheduler {
    fsrs: FSRS,
    pub retention: f32,
    pub max_interval: u32,
    pub relearn_minutes: i64,
    /// Treat a partial answer as a miss for scheduling (FSRS "Again", not "Hard").
    pub partial_is_lapse: bool,
}

impl Scheduler {
    pub fn new(cfg: &Config) -> Result<Self> {
        let fsrs = FSRS::new(&cfg.fsrs_parameters).map_err(|e| anyhow!("FSRS parameters: {e}"))?;
        Ok(Self {
            fsrs,
            retention: cfg.desired_retention,
            max_interval: cfg.maximum_interval,
            relearn_minutes: cfg.relearn_minutes,
            partial_is_lapse: cfg.partial_is_lapse,
        })
    }

    fn memory(card: &Card) -> Option<MemoryState> {
        card.memory.map(|m| MemoryState {
            stability: m.stability,
            difficulty: m.difficulty,
            stability_fast: m.stability,
        })
    }

    /// Probability the learner can recall this card right now. `None` if never reviewed.
    pub fn recall(&self, card: &Card, now: DateTime<Utc>) -> Option<f32> {
        let mem = Self::memory(card)?;
        let last = card.last_review?;
        let days = (now - last).num_seconds().max(0) as f32 / 86_400.0;
        Some(self.fsrs.current_retrievability(mem, days))
    }

    /// Recall now, had the card last been reviewed at `last` (its memory unchanged).
    pub fn recall_since(&self, card: &Card, last: DateTime<Utc>, now: DateTime<Utc>) -> Option<f32> {
        let mem = Self::memory(card)?;
        let days = (now - last).num_seconds().max(0) as f32 / 86_400.0;
        Some(self.fsrs.current_retrievability(mem, days))
    }

    /// When the card would next come due under each grade, in words, for the
    /// grade buttons: fail, partial, pass, easy.
    pub fn preview(&self, card: &Card, now: DateTime<Utc>) -> [String; 4] {
        [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy].map(|g| {
            let mut c = card.clone();
            self.review(&mut c, g, now);
            c.due.map_or(String::new(), |due| span_words(due - now))
        })
    }

    /// Apply one graded review to the card's memory state and due date.
    fn review(&self, card: &mut Card, grade: Grade, at: DateTime<Utc>) {
        let prev = Self::memory(card);
        let elapsed = match (prev, card.last_review) {
            (Some(_), Some(last)) => (at - last).num_seconds().max(0) as f32 / 86_400.0,
            _ => 0.0,
        };
        let Ok(next) = self.fsrs.next_states_with_elapsed_days(prev, self.retention, elapsed) else {
            return;
        };
        let chosen = match grade {
            Grade::Fail => next.again,
            Grade::Partial if self.partial_is_lapse => next.again,
            Grade::Partial => next.hard,
            Grade::Pass => next.good,
            Grade::Easy => next.easy,
        };
        let was_learning = card.step || prev.is_none();
        card.memory = Some(Memory {
            stability: chosen.memory.stability,
            difficulty: chosen.memory.difficulty,
        });
        card.last_review = Some(at);
        // A miss comes back in the same session; so does a shaky answer on a
        // card that is still being learned. Everything else waits whole days.
        let short = grade == Grade::Fail
            || (grade == Grade::Partial && (was_learning || self.partial_is_lapse));
        if short {
            card.step = true;
            card.due = Some(at + Duration::minutes(self.relearn_minutes));
        } else {
            let days = (chosen.interval.round() as i64).clamp(1, i64::from(self.max_interval));
            card.step = false;
            card.due = Some(at + Duration::days(days));
        }
    }
}

/// A wait in the shortest honest unit: `10 min`, `1 day`, `3 wk`, `4 mo`.
pub fn span_words(d: Duration) -> String {
    let days = d.num_days();
    match days {
        0 if d.num_minutes() < 60 => format!("{} min", d.num_minutes().max(1)),
        0 => format!("{} h", d.num_hours()),
        1 => "1 day".to_string(),
        2..=20 => format!("{days} days"),
        21..=59 => format!("{} wk", days / 7),
        _ => format!("{} mo", days / 30),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    pub stability: f32,
    pub difficulty: f32,
}

/// One past answer on a card, kept small for stats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    pub at: DateTime<Utc>,
    pub grade: Grade,
    pub mode: String,
    pub form: Option<String>,
    pub elaboration: bool,
    pub self_reported: bool,
    pub aided: bool,
    /// How long the answer took, when it was timed.
    pub seconds: Option<u32>,
}

/// How well a topic is known, by the two-different-days rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mastery {
    /// Never asked.
    New,
    /// Last answer was a miss or partial.
    Shaky,
    /// Passed, but not yet on two different days.
    Solid,
    /// Passed on two or more different days and not missed since.
    Mastered,
}

impl Mastery {
    pub const fn label(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Shaky => "shaky",
            Self::Solid => "solid",
            Self::Mastered => "mastered",
        }
    }
}

/// What "mastered" requires of one card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MasteryRule {
    /// Passes on this many different days.
    pub pass_days: usize,
    /// First and latest pass at least this many days apart.
    pub span_days: i64,
}

impl MasteryRule {
    pub fn from_config(cfg: &Config) -> Self {
        Self { pass_days: cfg.mastery_pass_days.max(1), span_days: cfg.mastery_span_days.max(0) }
    }
}

impl Default for MasteryRule {
    fn default() -> Self {
        Self { pass_days: 2, span_days: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub key: String,
    pub chapter: String,
    /// The id within the chapter, e.g. `D4`.
    pub id: String,
    pub kind: String,
    pub item: String,
    pub tags: Vec<String>,
    pub source: Option<String>,
    pub retired: bool,
    pub memory: Option<Memory>,
    pub last_review: Option<DateTime<Utc>>,
    pub due: Option<DateTime<Utc>>,
    /// In a same-session (minutes) step rather than on a whole-day interval.
    pub step: bool,
    /// Recall attempts, oldest first. These drive scheduling and mastery.
    pub history: Vec<Past>,
    /// Why/how follow-ups answered after a pass. Tracked, never scheduled.
    pub elaborations: Vec<Past>,
}

impl Card {
    pub const fn is_new(&self) -> bool {
        self.history.is_empty() && self.memory.is_none()
    }

    /// Distinct local dates on which this card was passed without help.
    pub fn pass_days(&self) -> usize {
        self.history
            .iter()
            .filter(|p| p.grade.is_pass() && !p.aided)
            .map(|p| local_date(p.at))
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// The latest answer today was a pass.
    pub fn clean_today(&self, now: DateTime<Utc>) -> bool {
        let today = local_date(now);
        self.history
            .iter()
            .rev()
            .find(|p| local_date(p.at) == today)
            .is_some_and(|p| p.grade.is_pass())
    }

    pub fn last_grade(&self) -> Option<Grade> {
        self.history.last().map(|p| p.grade)
    }

    pub fn lapses(&self) -> usize {
        self.history.iter().filter(|p| p.grade == Grade::Fail).count()
    }

    /// Days between the first and the latest pass.
    pub fn pass_span_days(&self) -> i64 {
        let mut days = self.history.iter().filter(|p| p.grade.is_pass() && !p.aided).map(|p| local_date(p.at));
        match (days.next(), days.next_back()) {
            (Some(first), Some(last)) => (last - first).num_days(),
            _ => 0,
        }
    }

    /// Passed on enough different days, far enough apart, and not missed since.
    pub fn spaced(&self, rule: MasteryRule) -> bool {
        self.last_grade().is_some_and(super::events::Grade::is_pass)
            && self.pass_days() >= rule.pass_days
            && self.pass_span_days() >= rule.span_days
    }

    pub fn mastery(&self, rule: MasteryRule) -> Mastery {
        match self.last_grade() {
            None if self.memory.is_some() => Mastery::Solid, // seeded from another tool
            None => Mastery::New,
            Some(g) if !g.is_pass() => Mastery::Shaky,
            Some(_) if self.spaced(rule) => Mastery::Mastered,
            Some(_) => Mastery::Solid,
        }
    }

    /// Due now: a minutes step compares clock time, a day interval compares dates.
    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        match self.due {
            None => false,
            Some(due) if self.step => due <= now,
            Some(due) => local_date(due) <= local_date(now),
        }
    }

    /// True if every answer that counts toward mastery was graded by the learner.
    pub fn self_reported(&self) -> bool {
        !self.history.is_empty() && self.history.iter().all(|p| p.self_reported)
    }
}

pub fn split_key(key: &str) -> (&str, &str) {
    key.rsplit_once('/').unwrap_or((key, ""))
}

/// Level-prefix tag match: `os` covers `os::linux::x`; `linux` does not cover `os::linux`.
pub fn norm_tag(t: &str) -> String {
    t.trim()
        .trim_matches('#')
        .split("::")
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("::")
}

pub fn tag_matches(card_tags: &[String], query: &str) -> bool {
    let q = norm_tag(query);
    if q.is_empty() {
        return false;
    }
    card_tags.iter().any(|t| {
        let n = norm_tag(t);
        n == q || n.starts_with(&format!("{q}::"))
    })
}

/// Everything derived from the log.
#[derive(Default)]
pub struct State {
    pub cards: BTreeMap<String, Card>,
    /// Goal id -> when it was first mastered.
    pub goals_mastered: BTreeMap<String, DateTime<Utc>>,
    /// Chapters still being written: their topics are not asked.
    pub wip: std::collections::BTreeSet<String>,
    /// Chapters whose text is missing: a topic cannot be checked without it, so
    /// none of theirs is asked. Not part of the log: whoever holds the state
    /// fills this in from the files (`Workspace::without_text`).
    pub no_text: std::collections::BTreeSet<String>,
    /// Books and sections made by hand: lowercase path -> path as written.
    pub shelves: BTreeMap<String, String>,
    /// Chapter -> the book and sections it sits under (`OS::OSTEP`). Empty is unfiled.
    pub place: BTreeMap<String, String>,
    /// Chapters on the Removed list, and when they went there.
    pub removed: BTreeMap<String, DateTime<Utc>>,
    /// Lowercase parent path -> the learner's order of what is directly under it.
    pub order: BTreeMap<String, Vec<String>>,
    /// Lowercase old path -> what a book or section was renamed to.
    pub renamed: BTreeMap<String, String>,
    /// Answers stamped earlier than their topic (a clock that was set back, or
    /// another computer's wrong clock): held until the topic appears, then counted.
    early: BTreeMap<String, Vec<Envelope>>,
}

impl State {
    pub fn replay(events: &[Envelope], sched: &Scheduler) -> Self {
        // A review that was taken back is left out, as if it had never been graded.
        let taken_back = crate::events::taken_back(events);
        let mut state = Self::default();
        for env in events {
            if !taken_back.contains(env.id.as_str()) {
                state.apply(env, sched);
            }
        }
        state
    }

    pub fn apply(&mut self, env: &Envelope, sched: &Scheduler) {
        // Work on a chapter after it was removed means it is wanted: the later edit wins.
        let touched = match &env.event {
            Event::CardAdded { key, .. } | Event::CardEdited { key, .. } | Event::CardRetired { key } => Some(split_key(key).0),
            Event::Review(r) if !r.imported => Some(split_key(&r.key).0),
            Event::ChapterStatus { chapter, .. } => Some(chapter.as_str()),
            _ => None,
        };
        if let Some(chapter) = touched {
            self.removed.remove(chapter);
        }
        match &env.event {
            Event::CardAdded { key, kind, item, tags, source } => {
                let (chapter, id) = split_key(key);
                let card = self.cards.entry(key.clone()).or_insert_with(|| Card {
                    key: key.clone(),
                    chapter: chapter.to_string(),
                    id: id.to_string(),
                    kind: kind.clone(),
                    item: String::new(),
                    tags: vec![],
                    source: None,
                    retired: false,
                    memory: None,
                    last_review: None,
                    due: None,
                    step: false,
                    history: vec![],
                    elaborations: vec![],
                });
                card.kind.clone_from(kind);
                card.item.clone_from(item);
                card.tags.clone_from(tags);
                card.source.clone_from(source);
                card.retired = false;
                if let Some(held) = self.early.remove(key) {
                    for early in &held {
                        self.apply(early, sched);
                    }
                }
            }
            Event::CardEdited { key, item, tags } => {
                if let Some(card) = self.cards.get_mut(key) {
                    card.item.clone_from(item);
                    card.tags.clone_from(tags);
                    card.retired = false;
                }
            }
            Event::CardRetired { key } => {
                if let Some(card) = self.cards.get_mut(key) {
                    card.retired = true;
                }
            }
            Event::CardSeeded { key, stability, difficulty, last_review, due } => {
                if let Some(card) = self.cards.get_mut(key) {
                    card.memory = Some(Memory { stability: *stability, difficulty: *difficulty });
                    card.last_review = *last_review;
                    card.due = *due;
                    card.step = false;
                }
            }
            Event::Review(r) => {
                let Some(grade) = r.grade else { return };
                let Some(card) = self.cards.get_mut(&r.key) else {
                    self.early.entry(r.key.clone()).or_default().push(env.clone());
                    return;
                };
                let past = Past {
                    at: env.at,
                    grade,
                    mode: r.mode.clone(),
                    form: r.form.clone(),
                    elaboration: r.elaboration,
                    self_reported: r.self_reported,
                    aided: r.aided,
                    seconds: r.seconds,
                };
                if r.elaboration {
                    card.elaborations.push(past);
                    return;
                }
                card.history.push(past);
                if !r.imported {
                    sched.review(card, grade, env.at);
                }
            }
            Event::GoalMastered { goal } => {
                self.goals_mastered.entry(goal.clone()).or_insert(env.at);
            }
            Event::ChapterStatus { chapter, wip } => {
                if *wip {
                    self.wip.insert(chapter.clone());
                } else {
                    self.wip.remove(chapter);
                }
            }
            Event::Shelf { path, gone } => {
                let path = crate::tree::clean(path);
                if *gone {
                    self.shelves.remove(&crate::tree::key(&path));
                    // Only an empty one goes, so its order is of things no longer in it: a later book of the same name starts clean.
                    self.order.remove(&crate::tree::key(&path));
                } else if !path.is_empty() {
                    self.renamed.remove(&crate::tree::key(&path));
                    self.shelves.entry(crate::tree::key(&path)).or_insert(path);
                }
            }
            Event::ShelfMoved { from, to } => {
                use crate::tree::{clean, key, name, parent, rebase, under};
                let (mut from, to) = (clean(from), clean(to));
                if from.is_empty() || to.is_empty() {
                    return;
                }
                // Renamed on another computer in the meantime: this later rename is of the same
                // thing under its newer name, so the later one wins and nothing is left behind.
                let asked = key(&from);
                let mut hops = 0;
                while !self.shelves.contains_key(&key(&from)) && !self.place.values().any(|p| under(p, &from)) {
                    match self.renamed.get(&key(&from)) {
                        Some(next) if hops < 16 => from.clone_from(next),
                        _ => return,
                    }
                    hops += 1;
                }
                self.renamed.insert(asked, to.clone());
                self.renamed.insert(key(&from), to.clone());
                self.renamed.remove(&key(&to));
                // Nothing is at the new name yet: an order left there by something long gone is not this one's.
                if !self.shelves.contains_key(&key(&to)) && !self.place.values().any(|p| under(p, &to)) && !under(&to, &from) {
                    self.order.retain(|k, _| !under(k, &to));
                }
                let shelves = std::mem::take(&mut self.shelves);
                for (_, path) in shelves {
                    let path = if under(&path, &from) { rebase(&path, &from, &to) } else { path };
                    self.shelves.insert(key(&path), path);
                }
                for path in self.place.values_mut() {
                    if under(path, &from) {
                        *path = rebase(path, &from, &to);
                    }
                }
                let order = std::mem::take(&mut self.order);
                for (parent_key, items) in order {
                    let parent_key = if under(&parent_key, &from) { key(&rebase(&parent_key, &from, &to)) } else { parent_key };
                    self.order.insert(parent_key, items);
                }
                // Its entry in the order of where it was: renamed in place, or gone if it moved away.
                let (old, new) = (format!("s:{}", key(name(&from))), format!("s:{}", key(name(&to))));
                let same_parent = key(parent(&from)) == key(parent(&to));
                if let Some(items) = self.order.get_mut(&key(parent(&from))) {
                    if same_parent {
                        // An entry left behind by something that once had the new name is not this one's place.
                        if old != new {
                            items.retain(|i| *i != new);
                        }
                        for item in items.iter_mut().filter(|i| **i == old) {
                            item.clone_from(&new);
                        }
                    } else {
                        items.retain(|i| *i != old);
                    }
                }
            }
            Event::ChapterPlaced { chapter, path } => {
                self.place.insert(chapter.clone(), crate::tree::clean(path));
            }
            Event::ChapterRemoved { chapter, removed } => {
                if *removed {
                    self.removed.insert(chapter.clone(), env.at);
                } else {
                    self.removed.remove(chapter);
                }
            }
            Event::Ordered { parent, items } => {
                let parent = crate::tree::key(parent);
                if items.is_empty() {
                    self.order.remove(&parent);
                } else {
                    self.order.insert(parent, items.clone());
                }
            }
            Event::Dump { .. } | Event::Time { .. } | Event::AnkiSent { .. } => {}
        }
    }

    pub fn live_cards(&self) -> impl Iterator<Item = &Card> {
        self.cards.values().filter(|c| !c.retired && !self.wip.contains(&c.chapter) && !self.no_text.contains(&c.chapter) && !self.removed.contains_key(&c.chapter))
    }

    /// Next free id with this prefix in a chapter (`D7` after `D6`).
    pub fn next_id(&self, chapter: &str, prefix: &str) -> String {
        let max = self
            .cards
            .values()
            .filter(|c| c.chapter == chapter)
            .filter_map(|c| c.id.strip_prefix(prefix)?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("{prefix}{}", max + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Log, Review};

    fn setup() -> (tempfile::TempDir, Log, Scheduler) {
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "t").unwrap();
        log.append_at(
            Event::CardAdded {
                key: "ch/D1".into(),
                kind: "drill".into(),
                item: "q".into(),
                tags: vec!["os::linux".into()],
                source: None,
            },
            Utc::now() - Duration::days(90),
        )
        .unwrap();
        (dir, log, Scheduler::new(&Config::default()).unwrap())
    }

    #[test]
    fn a_chapter_without_its_text_is_not_asked_and_keeps_its_history() {
        let (_d, log, sched) = setup();
        let mut state = State::replay(&log.events, &sched);
        assert_eq!(state.live_cards().count(), 1);
        state.no_text.insert("ch".into());
        assert_eq!(state.live_cards().count(), 0, "no text, no question");
        assert_eq!(state.cards.len(), 1, "the topic and its history are kept");
        // Nothing of it is picked by a drill, by the next-in-order question, or counted as due.
        for scope in [crate::drill::Scope::All, crate::drill::Scope::Chapter("ch".into())] {
            assert!(crate::drill::pick(&state, &sched, &scope, Utc::now(), &[], 0.5).is_none());
            assert_eq!(crate::drill::pool(&state, &scope).len(), 0);
        }
        state.no_text.clear();
        assert_eq!(state.live_cards().count(), 1, "back in rotation once the text is there");
    }

    #[test]
    fn a_chapter_in_progress_is_not_asked_and_returns_when_finished() {
        let (_d, mut log, sched) = setup();
        log.append(Event::ChapterStatus { chapter: "ch".into(), wip: true }).unwrap();
        let state = State::replay(&log.events, &sched);
        assert_eq!(state.live_cards().count(), 0);
        assert_eq!(state.cards.len(), 1, "nothing is deleted");
        log.append(Event::ChapterStatus { chapter: "ch".into(), wip: false }).unwrap();
        assert_eq!(State::replay(&log.events, &sched).live_cards().count(), 1);
    }

    #[test]
    fn preview_matches_what_each_grade_would_schedule() {
        let (_d, mut log, sched) = setup();
        let now = Utc::now();
        review(&mut log, Grade::Pass, now - Duration::days(10));
        let state = State::replay(&log.events, &sched);
        let card = &state.cards["ch/D1"];
        let p = sched.preview(card, now);
        assert_eq!(p[0], "10 min");
        assert!(p[2].ends_with("days") || p[2].ends_with("wk"), "{p:?}");
        // The preview is exactly what recording that grade then does.
        review(&mut log, Grade::Pass, now);
        let after = State::replay(&log.events, &sched);
        assert_eq!(span_words(after.cards["ch/D1"].due.unwrap() - now), p[2]);
        assert_eq!(span_words(Duration::minutes(0)), "1 min");
        assert_eq!(span_words(Duration::days(45)), "6 wk");
        assert_eq!(span_words(Duration::days(200)), "6 mo");
    }

    fn review(log: &mut Log, grade: Grade, at: DateTime<Utc>) {
        log.append_at(
            Event::Review(Review { key: "ch/D1".into(), grade: Some(grade), mode: "drill".into(), ..Default::default() }),
            at,
        )
        .unwrap();
    }

    #[test]
    fn new_card_is_not_due_and_has_no_recall() {
        let (_d, log, sched) = setup();
        let state = State::replay(&log.events, &sched);
        let card = &state.cards["ch/D1"];
        assert!(card.is_new());
        assert!(!card.is_due(Utc::now()));
        assert_eq!(sched.recall(card, Utc::now()), None);
        assert_eq!(card.mastery(MasteryRule::default()), Mastery::New);
    }

    #[test]
    fn a_miss_returns_within_the_session() {
        let (_d, mut log, sched) = setup();
        let t0 = Utc::now();
        review(&mut log, Grade::Fail, t0);
        let state = State::replay(&log.events, &sched);
        let card = &state.cards["ch/D1"];
        assert!(card.step);
        assert_eq!(card.due, Some(t0 + Duration::minutes(10)));
        assert!(!card.is_due(t0 + Duration::minutes(5)));
        assert!(card.is_due(t0 + Duration::minutes(11)));
        assert_eq!(card.mastery(MasteryRule::default()), Mastery::Shaky);
    }

    #[test]
    fn a_pass_schedules_whole_days_and_grows() {
        let (_d, mut log, sched) = setup();
        let t0 = Utc::now() - Duration::days(30);
        review(&mut log, Grade::Pass, t0);
        let s1 = State::replay(&log.events, &sched);
        let c1 = s1.cards["ch/D1"].clone();
        assert!(!c1.step);
        let first = (c1.due.unwrap() - t0).num_days();
        assert!(first >= 1);
        review(&mut log, Grade::Pass, c1.due.unwrap());
        let s2 = State::replay(&log.events, &sched);
        let c2 = &s2.cards["ch/D1"];
        let second = (c2.due.unwrap() - c1.due.unwrap()).num_days();
        assert!(second > first, "interval should grow: {first} then {second}");
        assert_eq!(c2.pass_days(), 2);
        assert_eq!(c2.mastery(MasteryRule::default()), Mastery::Mastered);
    }

    #[test]
    fn same_day_passes_do_not_master() {
        let (_d, mut log, sched) = setup();
        let noon = Local::now().date_naive().and_hms_opt(12, 0, 0).unwrap();
        let t0 = noon.and_local_timezone(Local).unwrap().with_timezone(&Utc);
        review(&mut log, Grade::Pass, t0);
        review(&mut log, Grade::Pass, t0 + Duration::minutes(30));
        let state = State::replay(&log.events, &sched);
        let card = &state.cards["ch/D1"];
        assert_eq!(card.pass_days(), 1);
        assert_eq!(card.mastery(MasteryRule::default()), Mastery::Solid);
        assert!(card.clean_today(t0 + Duration::hours(1)));
    }

    #[test]
    fn recall_decays_and_matches_target_at_due() {
        let (_d, mut log, sched) = setup();
        let t0 = Utc::now();
        review(&mut log, Grade::Easy, t0);
        let state = State::replay(&log.events, &sched);
        let card = &state.cards["ch/D1"];
        let now = sched.recall(card, t0).unwrap();
        let at_due = sched.recall(card, card.due.unwrap()).unwrap();
        assert!(now > 0.99);
        assert!((at_due - sched.retention).abs() < 0.03, "recall at due was {at_due}");
    }

    #[test]
    fn tags_match_by_level_prefix() {
        let tags = vec!["OS::Linux::PageAllocator".to_string()];
        assert!(tag_matches(&tags, "os"));
        assert!(tag_matches(&tags, "#OS::Linux"));
        assert!(!tag_matches(&tags, "linux"));
        assert!(!tag_matches(&tags, ""));
    }

    #[test]
    fn imported_history_keeps_seeded_memory() {
        let (_d, mut log, sched) = setup();
        let t0 = Utc::now() - Duration::days(3);
        log.append_at(
            Event::Review(Review { key: "ch/D1".into(), grade: Some(Grade::Pass), imported: true, ..Default::default() }),
            t0,
        )
        .unwrap();
        log.append_at(
            Event::CardSeeded { key: "ch/D1".into(), stability: 7.5, difficulty: 4.0, last_review: Some(t0), due: Some(t0 + Duration::days(2)) },
            t0 + Duration::seconds(1),
        )
        .unwrap();
        let state = State::replay(&log.events, &sched);
        let card = &state.cards["ch/D1"];
        assert_eq!(card.memory, Some(Memory { stability: 7.5, difficulty: 4.0 }));
        assert_eq!(card.pass_days(), 1);
        assert!(card.is_due(Utc::now()));
    }
}
