//! Card state derived from the event log, and the FSRS scheduler that drives it.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use fsrs::{MemoryState, FSRS};

use crate::config::Config;
use crate::events::{Envelope, Event, Grade};

/// The learner's day a moment falls in: the study day, in their own timezone.
///
/// It turns over at four in the morning, as Anki's does. "Today", "a different day" and
/// what is due are all judged by it, so an answer at one at night belongs to the evening before.
pub fn local_date(at: DateTime<Utc>) -> NaiveDate {
    sched_day(at)
}

/// The hour a new study day begins, as in Anki: answers before 4 in the morning belong to the day before.
pub const ROLLOVER_HOUR: u32 = 4;
const DAY_SECS: i64 = 86_400;

/// The study day a moment falls in (it turns over at [`ROLLOVER_HOUR`], local time).
#[must_use]
pub fn sched_day(at: DateTime<Utc>) -> NaiveDate {
    // By the clock on the wall, so a day the clocks change is still one day.
    (at.with_timezone(&Local).naive_local() - Duration::hours(i64::from(ROLLOVER_HOUR))).date()
}

/// The moment a study day begins.
#[must_use]
pub fn day_begins(day: NaiveDate) -> DateTime<Utc> {
    let wall = day.and_hms_opt(ROLLOVER_HOUR, 0, 0).unwrap_or_default();
    // Where the clocks jump over that hour, the first moment after it.
    Local
        .from_local_datetime(&wall)
        .earliest()
        .or_else(|| Local.from_local_datetime(&(wall + Duration::hours(1))).earliest())
        .map_or_else(|| wall.and_utc(), |t| t.with_timezone(&Utc))
}

pub struct Scheduler {
    fsrs: FSRS,
    pub retention: f32,
    pub max_interval: u32,
    /// Learning and relearning steps, in seconds.
    pub learn_steps: Vec<i64>,
    pub relearn_steps: Vec<i64>,
    /// Treat a partial answer as a miss for scheduling (FSRS "Again", not "Hard").
    pub partial_is_lapse: bool,
    /// Spread longer waits a little either way, as Anki does (its "fuzz").
    pub spread_intervals: bool,
}

/// Anki's interval fuzz, line for line (`rslib/src/scheduler/states/fuzz.rs`).
pub mod fuzz {
    /// How far either way a wait may move: nothing under two and a half days, then a day
    /// plus 15% of its days from 2.5 to 7, 10% of those from 7 to 20 and 5% of those past 20.
    #[must_use]
    pub fn delta(interval: f32) -> f32 {
        if interval < 2.5 {
            return 0.0;
        }
        [(2.5, 7.0, 0.15), (7.0, 20.0, 0.1), (20.0, f32::MAX, 0.05)]
            .iter()
            .fold(1.0, |d, (start, end, factor): &(f32, f32, f32)| d + factor * (interval.min(*end) - start).max(0.0))
    }

    #[must_use]
    pub fn bounds(interval: f32) -> (u32, u32) {
        let d = delta(interval);
        ((interval - d).round() as u32, (interval + d).round() as u32)
    }

    /// The range, kept inside `minimum..=maximum`.
    #[must_use]
    pub fn constrained_bounds(interval: f32, minimum: u32, maximum: u32) -> (u32, u32) {
        let minimum = minimum.min(maximum);
        let interval = interval.clamp(minimum as f32, maximum as f32);
        let (mut lower, mut upper) = bounds(interval);
        lower = lower.clamp(minimum, maximum);
        upper = upper.clamp(minimum, maximum);
        if upper == lower && upper > 2 && upper < maximum {
            upper = lower + 1;
        }
        (lower, upper)
    }

    /// The wait in whole days: spread by `factor` (0 up to 1) over its range, or rounded when there is none.
    #[must_use]
    pub fn with_review_fuzz(factor: Option<f32>, interval: f32, minimum: u32, maximum: u32) -> u32 {
        factor.map_or_else(
            || (interval.round() as u32).clamp(minimum, maximum),
            |f| {
                let (lower, upper) = constrained_bounds(interval, minimum, maximum);
                f.mul_add((1 + upper - lower) as f32, lower as f32).floor() as u32
            },
        )
    }

    /// The least a new wait may be, given the wait the topic was on.
    #[must_use]
    pub fn minimum_review_interval(interval: f32, previous: u32, maximum: u32) -> u32 {
        let rounded = interval.round() as u32;
        let (_, upper) = constrained_bounds(interval, 1, maximum);
        if rounded > previous {
            previous + 1
        } else if previous <= upper {
            previous
        } else {
            0
        }
    }
}

/// Where in its range a topic's wait falls: fixed by the topic and how many times it has been
/// answered (Anki seeds its own draw the same way), so the same history gives the same wait
/// on every device, and what the grade keys promise is what happens.
fn roll(key: &str, reps: u32) -> f32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in key.bytes().chain(reps.to_le_bytes()) {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    // The low bits of this hash move least: mix them before use.
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h >> 8) as f32 / 16_777_216.0
}

/// Steps given in minutes, as seconds (Anki's `to_secs`); a step of no length is left out.
fn secs(minutes: &[f32]) -> Vec<i64> {
    minutes.iter().map(|m| (m * 60.0) as i64).filter(|s| *s > 0).collect()
}

/// A delay of more than a day, in whole days, so it is the same early and late in the day.
fn round_in_days(secs: i64) -> i64 {
    if secs > DAY_SECS { (secs as f32 / DAY_SECS as f32).round() as i64 * DAY_SECS } else { secs }
}

/// Anki's learning steps (`rslib/src/scheduler/states/steps.rs`): where a topic with `left` steps to go stands in them.
struct Steps<'a>(&'a [i64]);

impl Steps<'_> {
    fn index(&self, left: u32) -> usize {
        let total = self.0.len();
        total.saturating_sub(left as usize).min(total.saturating_sub(1))
    }

    const fn again(&self) -> Option<i64> {
        self.0.first().copied()
    }

    /// Hard repeats the step it is on; on the first, half-way to the second, or half as long again (a day more at most).
    fn hard(&self, left: u32) -> Option<i64> {
        let idx = self.index(left);
        let current = self.0.get(idx).or_else(|| self.0.first()).copied()?;
        Some(if idx > 0 {
            current
        } else if let Some(next) = self.0.get(1) {
            round_in_days(current.saturating_add(*next) / 2)
        } else {
            round_in_days((current.saturating_mul(3) / 2).min(current.saturating_add(DAY_SECS)))
        })
    }

    /// Good moves to the next step, if there is one: its delay and the steps then left.
    fn good(&self, left: u32) -> Option<(i64, u32)> {
        let idx = self.index(left);
        self.0.get(idx + 1).map(|s| (*s, self.0.len().saturating_sub(idx + 1) as u32))
    }
}

/// What one answer does to a topic.
struct Outcome {
    memory: Memory,
    /// Back within the sitting after this many seconds, or on a later day.
    wait: Wait,
    /// Steps still to go, and whether they are relearning steps.
    left: u32,
    relearning: bool,
    /// The whole-day wait it is on once it is out of its retries.
    interval: u32,
    /// The wait as the grade keys show it.
    shown: Duration,
}

enum Wait {
    Secs(i64),
    Days(u32),
}

impl Scheduler {
    pub fn new(cfg: &Config) -> Result<Self> {
        let fsrs = FSRS::new(&cfg.fsrs_parameters).map_err(|e| anyhow!("FSRS parameters: {e}"))?;
        Ok(Self {
            fsrs,
            retention: cfg.desired_retention,
            max_interval: cfg.maximum_interval,
            learn_steps: secs(&cfg.learn_steps),
            relearn_steps: secs(&cfg.relearn_steps),
            partial_is_lapse: cfg.partial_is_lapse,
            spread_intervals: cfg.spread_intervals,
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
        [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy].map(|g| self.outcome(card, g, now).map_or_else(String::new, |o| span_words(o.shown)))
    }

    /// What Anki's scheduler does with this answer, FSRS on, with one learning step and one
    /// relearning step by default (`rslib/src/scheduler/states`): the four grades
    /// are its Again, Hard, Good and Easy.
    fn outcome(&self, card: &Card, grade: Grade, at: DateTime<Utc>) -> Option<Outcome> {
        let prev = Self::memory(card);
        // Whole days, counted in study days: a second answer on one day is zero days on.
        let elapsed = match (prev, card.last_review) {
            (Some(_), Some(last)) => (sched_day(at) - sched_day(last)).num_days().max(0) as f32,
            _ => 0.0,
        };
        let next = self.fsrs.next_states_with_elapsed_days(prev, self.retention, elapsed).ok()?;
        let button = match grade {
            Grade::Fail => 1,
            Grade::Partial if self.partial_is_lapse => 1,
            Grade::Partial => 2,
            Grade::Pass => 3,
            Grade::Easy => 4,
        };
        let chosen = match button {
            1 => &next.again,
            2 => &next.hard,
            3 => &next.good,
            _ => &next.easy,
        };
        let memory = Memory { stability: chosen.memory.stability, difficulty: chosen.memory.difficulty };
        let factor = self.spread_intervals.then(|| roll(&card.key, card.reps));
        let max = self.max_interval.max(1);
        let learning = card.step || prev.is_none();
        let relearning = if learning { card.relearning && prev.is_some() } else { button == 1 };
        let steps = Steps(if relearning { &self.relearn_steps } else { &self.learn_steps });
        // A topic never answered stands before the first step.
        let left = if prev.is_none() { steps.0.len() as u32 } else { card.left };
        // A retry comes back a little later than its step: up to a quarter more, five minutes at most.
        let soon = |secs: i64, left: u32| {
            let extra = (secs as f32 * 0.25).min(300.0).floor();
            let wait = secs + factor.map_or(0, |f| (f * extra).floor() as i64);
            (Wait::Secs(wait), Duration::seconds(secs), card.interval, left)
        };
        let days = |n: u32| (Wait::Days(n), Duration::days(i64::from(n)), n, 0);
        // Out of steps: the model's own wait, a day at least. With no steps at all, a wait it
        // puts under half a day is kept within the sitting.
        let graduate = |interval: f32| {
            if steps.0.is_empty() && interval < 0.5 {
                let secs = ((interval * DAY_SECS as f32) as i64).max(1);
                (Wait::Secs(secs), Duration::seconds(secs), card.interval, 0)
            } else {
                days(fuzz::with_review_fuzz(factor, interval.round().max(1.0), 1, max))
            }
        };
        let (wait, shown, interval, left) = if learning {
            match button {
                1 => steps.again().map_or_else(
                    || graduate(next.again.interval),
                    |secs| {
                        let (wait, shown, kept, left) = soon(secs, steps.0.len() as u32);
                        // Missed again while relearning: the whole-day wait kept for afterwards is worked out afresh.
                        (wait, shown, if relearning { next.again.interval.round().max(1.0) as u32 } else { kept }, left)
                    },
                ),
                2 => steps.hard(left).map_or_else(|| graduate(next.hard.interval), |secs| soon(secs, left)),
                3 => steps.good(left).map_or_else(|| graduate(next.good.interval), |(secs, left)| soon(secs, left)),
                _ => {
                    let good = fuzz::with_review_fuzz(factor, next.good.interval, 1, max);
                    days(fuzz::with_review_fuzz(factor, next.easy.interval.round().max(1.0), (good + 1).clamp(1, max), max))
                }
            }
        } else if button == 1 {
            // A lapse: into the relearning steps. The whole-day wait kept for afterwards is the model's own.
            let kept = next.again.interval.round().max(1.0) as u32;
            if let Some(secs) = steps.again() {
                let (wait, shown, _, left) = soon(secs, steps.0.len() as u32);
                (wait, shown, kept, left)
            } else if next.again.interval < 0.5 {
                let secs = ((next.again.interval * DAY_SECS as f32) as i64).max(1);
                (Wait::Secs(secs), Duration::seconds(secs), kept, 0)
            } else {
                days(kept)
            }
        } else {
            // On a whole-day wait: Hard under Good under Easy, each at least a day apart,
            // and none shorter than the wait it was on unless the model itself shrank it.
            let passing = |interval: f32, least: u32| {
                let minimum = fuzz::minimum_review_interval(interval, card.interval, max).max(least).clamp(1, max);
                fuzz::with_review_fuzz(factor, interval, minimum, max)
            };
            let hard = passing(next.hard.interval, 1);
            if button == 2 {
                days(hard)
            } else {
                let good = passing(next.good.interval, hard + 1);
                if button == 3 { days(good) } else { days(passing(next.easy.interval, good + 1)) }
            }
        };
        Some(Outcome { memory, relearning: relearning && matches!(wait, Wait::Secs(_)), wait, left, interval, shown })
    }

    /// The model's own wait for a stability at the retention aimed for, before any rounding.
    #[cfg(test)]
    pub(crate) fn plain_interval(&self, stability: f32) -> f32 {
        self.fsrs.next_interval(Some(stability), self.retention, 3)
    }

    /// Apply one graded review to the card's memory state and due date.
    fn review(&self, card: &mut Card, grade: Grade, at: DateTime<Utc>) {
        let Some(o) = self.outcome(card, grade, at) else {
            return;
        };
        card.memory = Some(o.memory);
        card.last_review = Some(at);
        card.reps += 1;
        card.interval = o.interval;
        card.left = o.left;
        card.relearning = o.relearning;
        match o.wait {
            // A step that runs past the end of the study day is due when a later day begins (Anki's `maybe_as_days`).
            Wait::Secs(secs) => {
                card.step = true;
                card.step_secs = o.shown.num_seconds();
                let today = sched_day(at);
                let until = (day_begins(today + Duration::days(1)) - at).num_seconds();
                let step = o.shown.num_seconds();
                card.due = Some(if step >= until { day_begins(today + Duration::days((step - until) / DAY_SECS + 1)) } else { at + Duration::seconds(secs) });
            }
            // Due from the start of that study day, whatever hour it was answered.
            Wait::Days(n) => {
                card.step = false;
                card.step_secs = 0;
                card.due = Some(day_begins(sched_day(at) + Duration::days(i64::from(n))));
            }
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
    /// The whole-day wait it was last put on (0 until it has one).
    pub interval: u32,
    /// Graded answers so far.
    pub reps: u32,
    /// Learning or relearning steps still to go.
    pub left: u32,
    /// The steps it is in are relearning steps: it was on a whole-day wait and was missed.
    pub relearning: bool,
    /// The length of the retry step it is on, as the grade keys showed it (0 when on a whole-day wait).
    pub step_secs: i64,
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
                    interval: 0,
                    reps: 0,
                    left: 0,
                    relearning: false,
                    step_secs: 0,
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
                    // A follow-up that was missed is a miss on the topic, which comes back as
                    // after any miss. Any other grade leaves the topic's schedule alone.
                    if grade == Grade::Fail && !r.imported {
                        sched.review(card, grade, env.at);
                    }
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
        review(&mut log, Grade::Pass, now - Duration::days(10) - Duration::minutes(11));
        review(&mut log, Grade::Pass, now - Duration::days(10));
        let state = State::replay(&log.events, &sched);
        let card = &state.cards["ch/D1"];
        let p = sched.preview(card, now);
        assert_eq!(p[0], "10 min");
        assert!(p[2].ends_with("days") || p[2].ends_with("wk"), "{p:?}");
        // The preview is exactly what recording that grade then does.
        review(&mut log, Grade::Pass, now);
        let after = State::replay(&log.events, &sched);
        let c = &after.cards["ch/D1"];
        assert_eq!(span_words(Duration::days((sched_day(c.due.unwrap()) - sched_day(now)).num_days())), p[2]);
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
        // The first learning step: a minute and up to a quarter more (or the start of the next study day, if that is sooner).
        assert!(card.due.unwrap() <= t0 + Duration::seconds(75));
        assert!(!card.is_due(t0 + Duration::seconds(30)) || day_begins(sched_day(t0) + Duration::days(1)) - t0 < Duration::minutes(1));
        assert!(card.is_due(t0 + Duration::minutes(2)));
        assert_eq!(card.mastery(MasteryRule::default()), Mastery::Shaky);
    }

    #[test]
    fn a_pass_schedules_whole_days_and_grows() {
        let (_d, mut log, sched) = setup();
        // The middle of a study day, a month back.
        let t0 = day_begins(sched_day(Utc::now()) - Duration::days(30)) + Duration::hours(8);
        // Right on both learning steps.
        review(&mut log, Grade::Pass, t0 - Duration::minutes(11));
        assert!(State::replay(&log.events, &sched).cards["ch/D1"].step, "one step still to go");
        review(&mut log, Grade::Pass, t0);
        let s1 = State::replay(&log.events, &sched);
        let c1 = s1.cards["ch/D1"].clone();
        assert!(!c1.step);
        let first = (sched_day(c1.due.unwrap()) - sched_day(t0)).num_days();
        assert!(first >= 1);
        assert_eq!(c1.due.unwrap(), day_begins(sched_day(t0) + Duration::days(first)), "due from the start of its day");
        review(&mut log, Grade::Pass, c1.due.unwrap() + Duration::hours(8));
        let s2 = State::replay(&log.events, &sched);
        let c2 = &s2.cards["ch/D1"];
        let second = (sched_day(c2.due.unwrap()) - sched_day(c1.due.unwrap() + Duration::hours(8))).num_days();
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
        let t0 = day_begins(sched_day(Utc::now())) + Duration::hours(8);
        review(&mut log, Grade::Easy, t0);
        let state = State::replay(&log.events, &sched);
        let card = &state.cards["ch/D1"];
        let now = sched.recall(card, t0).unwrap();
        // The wait is in whole study days: recall that many days on.
        let days = (sched_day(card.due.unwrap()) - sched_day(t0)).num_days();
        let at_due = sched.recall(card, t0 + Duration::days(days)).unwrap();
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
