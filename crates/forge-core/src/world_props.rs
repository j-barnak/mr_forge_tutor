//! Several computers, several versions, clocks that disagree: whatever order
//! things happen in, every computer must end with the same history and the
//! same state, and nothing written anywhere may be missing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};

use crate::config::Config;
use crate::events::{Event, Grade, Log, Review};
use crate::state::{Scheduler, State};
use crate::sync::{set_remote, sync};

/// A tiny fixed random source, so a failing run repeats from its seed.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 33) as usize % n
    }
}

/// Everything derived from the history, in a form two computers can compare.
fn picture(root: &Path, device: &str) -> (usize, usize, usize, String) {
    let log = Log::open(&root.join("log"), device).unwrap();
    let state = State::replay(&log.events, &Scheduler::new(&Config::default()).unwrap());
    let ids: Vec<&str> = log.events.iter().map(|e| e.id.as_str()).collect();
    let text = format!("{ids:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}", state.cards, state.goals_mastered, state.wip, state.shelves, state.place, state.removed, state.order, state.renamed);
    (log.events.len(), log.damaged, log.newer, text)
}

fn fixture(name: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read_to_string(path).unwrap().lines().map(str::to_string).collect()
}

fn id_of(line: &str) -> String {
    line.split("\"id\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or_default().to_string()
}

struct Computer {
    name: &'static str,
    root: PathBuf,
    /// Records an earlier release wrote, fed in a few at a time as that computer "works".
    pending: Vec<String>,
    /// How far this computer's clock is from the true time.
    skew: Duration,
}

impl Computer {
    /// An older release at work: the next of its own records, byte for byte as that release wrote them.
    fn old_work(&mut self, written: &mut BTreeSet<String>, rng: &mut Rng) {
        let dir = self.root.join("log");
        std::fs::create_dir_all(&dir).unwrap();
        let take = (1 + rng.below(4)).min(self.pending.len());
        let lines: Vec<String> = self.pending.drain(..take).collect();
        let file = dir.join(format!("{}.jsonl", self.name));
        let mut text = std::fs::read_to_string(&file).unwrap_or_default();
        for line in lines {
            written.insert(id_of(&line));
            text.push_str(&line);
            text.push('\n');
        }
        std::fs::write(file, text).unwrap();
    }

    /// This release at work, on a clock that is off, and that sometimes jumps back.
    fn new_work(&self, n: usize, now: DateTime<Utc>, written: &mut BTreeSet<String>, rng: &mut Rng) {
        let mut log = Log::open(&self.root.join("log"), self.name).unwrap();
        let key = format!("mixed/D{}", n % 5);
        let jump = if rng.below(4) == 0 { Duration::days(-(1 + rng.below(30) as i64)) } else { Duration::zero() };
        let at = now + self.skew + jump;
        let event = match rng.below(4) {
            0 => Event::CardAdded { key, kind: "drill".into(), item: format!("Question {n}"), tags: vec![], source: None },
            1 => Event::ChapterStatus { chapter: "mixed".into(), wip: n.is_multiple_of(2) },
            _ => Event::Review(Review { key, grade: Some([Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy][rng.below(4)]), mode: "drill".into(), ..Default::default() }),
        };
        written.insert(log.append_at(event, at).unwrap().id);
    }
}

async fn world(seed: u64) {
    let dir = tempfile::tempdir().unwrap();
    let bare = dir.path().join("remote.git");
    crate::sync::git(dir.path(), &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]).await.unwrap();
    let mut rng = Rng(seed);
    // Three computers: two still on earlier releases, one on this one. Their clocks disagree by days.
    let mut computers = vec![
        Computer { name: "old-a", root: dir.path().join("a"), pending: fixture("log-0.1.4.jsonl"), skew: Duration::hours(2) },
        Computer { name: "old-b", root: dir.path().join("b"), pending: [fixture("log-0.1.5.jsonl"), fixture("log-0.1.6.jsonl")].concat(), skew: Duration::days(-3) },
        Computer { name: "new-c", root: dir.path().join("c"), pending: fixture("log-0.1.7.jsonl"), skew: Duration::days(400) },
    ];
    for c in &computers {
        std::fs::create_dir_all(c.root.join("log")).unwrap();
        set_remote(&c.root, bare.to_str().unwrap()).await.unwrap();
    }
    let mut written = BTreeSet::new();
    let start = "2026-12-20T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
    for step in 0..18 {
        let who = rng.below(computers.len());
        let now = start + Duration::minutes(step as i64 * 7);
        if !computers[who].pending.is_empty() && (who < 2 || rng.below(2) == 0) {
            computers[who].old_work(&mut written, &mut rng);
        } else if who == 2 {
            computers[who].new_work(step, now, &mut written, &mut rng);
        }
        // Not every piece of work is followed by a sync.
        if rng.below(3) > 0 {
            let report = sync(&computers[who].root, computers[who].name).await.unwrap();
            assert_eq!(report.problem, None, "seed {seed} step {step}");
        }
    }
    // Everything left over is written, then everyone syncs until nothing moves.
    for c in &mut computers {
        while !c.pending.is_empty() {
            c.old_work(&mut written, &mut rng);
        }
    }
    for _ in 0..2 {
        for c in &computers {
            assert_eq!(sync(&c.root, c.name).await.unwrap().problem, None, "seed {seed}");
        }
    }
    let pictures: Vec<_> = computers.iter().map(|c| picture(&c.root, c.name)).collect();
    for (c, p) in computers.iter().zip(&pictures) {
        assert_eq!((p.0, p.1, p.2), (written.len(), 0, 0), "seed {seed}: {} has every record ever written, none damaged, none unreadable", c.name);
        assert_eq!(p.3, pictures[0].3, "seed {seed}: {} sees the same history in the same order, and the same state", c.name);
    }
}

#[tokio::test]
async fn computers_on_different_releases_with_wrong_clocks_end_the_same() {
    for seed in [1, 2, 3, 5, 8, 13, 21, 34] {
        world(seed).await;
    }
}

fn review(log: &mut Log, key: &str, grade: Grade, at: DateTime<Utc>) -> String {
    log.append_at(Event::Review(Review { key: key.into(), grade: Some(grade), mode: "drill".into(), ..Default::default() }), at).unwrap().id
}

fn card(log: &mut Log, key: &str, at: DateTime<Utc>) {
    log.append_at(Event::CardAdded { key: key.into(), kind: "drill".into(), item: key.into(), tags: vec![], source: None }, at).unwrap();
}

#[test]
fn a_clock_that_jumps_back_hides_nothing_and_reorders_nothing_already_agreed() {
    let dir = tempfile::tempdir().unwrap();
    let t = "2026-12-20T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
    let mut log = Log::open(dir.path(), "me").unwrap();
    card(&mut log, "ch/D1", t);
    let first = review(&mut log, "ch/D1", Grade::Pass, t + Duration::hours(1));
    // The clock is set back a week, and study goes on.
    let second = review(&mut log, "ch/D1", Grade::Fail, t - Duration::days(7));
    let third = review(&mut log, "ch/D1", Grade::Pass, t + Duration::hours(2));
    let again = Log::open(dir.path(), "me").unwrap();
    assert_eq!((again.events.len(), again.damaged), (4, 0), "every record is still there");
    let order: Vec<&str> = again.events.iter().map(|e| e.id.as_str()).collect();
    assert!(order.contains(&first.as_str()) && order.contains(&second.as_str()) && order.contains(&third.as_str()));
    // Read by time, the same on every computer, whatever order they were written in.
    assert!(again.events.windows(2).all(|w| (w[0].at, &w[0].id) <= (w[1].at, &w[1].id)));
    let state = State::replay(&again.events, &Scheduler::new(&Config::default()).unwrap());
    assert_eq!(state.cards["ch/D1"].history.len(), 3, "all three answers count");
}

#[test]
fn two_records_at_the_same_instant_are_ordered_the_same_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    let t = "2026-12-20T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
    let mut a = Log::open(dir.path(), "a").unwrap();
    card(&mut a, "ch/D1", t - Duration::hours(1));
    review(&mut a, "ch/D1", Grade::Pass, t);
    let mut b = Log::open(dir.path(), "b").unwrap();
    review(&mut b, "ch/D1", Grade::Fail, t);
    let (seen_a, seen_b) = (Log::open(dir.path(), "a").unwrap(), Log::open(dir.path(), "b").unwrap());
    let ids = |l: &Log| l.events.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&seen_a), ids(&seen_b));
    let sched = Scheduler::new(&Config::default()).unwrap();
    assert_eq!(State::replay(&seen_a.events, &sched).cards, State::replay(&seen_b.events, &sched).cards);
}

#[test]
fn a_record_stamped_far_in_the_future_breaks_nothing_today() {
    let dir = tempfile::tempdir().unwrap();
    let now = "2026-12-20T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
    let mut log = Log::open(dir.path(), "me").unwrap();
    card(&mut log, "ch/D1", now - Duration::days(3));
    card(&mut log, "ch/D2", now - Duration::days(3));
    review(&mut log, "ch/D1", Grade::Pass, now - Duration::days(2));
    // Another computer's clock was a year ahead when this was answered.
    review(&mut log, "ch/D1", Grade::Pass, now + Duration::days(365));
    review(&mut log, "ch/D2", Grade::Pass, now - Duration::days(1));
    let sched = Scheduler::new(&Config::default()).unwrap();
    let state = State::replay(&log.events, &sched);
    for card in state.cards.values() {
        let recall = sched.recall(card, now).unwrap();
        assert!(recall.is_finite() && (0.0..=1.0).contains(&recall), "{recall}");
        let _ = card.is_due(now);
        assert!(card.memory.is_some_and(|m| m.stability.is_finite() && m.stability > 0.0));
    }
    // The topic answered on the right clock is scheduled as usual.
    assert!(state.cards["ch/D2"].due.is_some_and(|d| d > now - Duration::days(1)));
    assert_eq!(state.cards["ch/D1"].history.len(), 2);
}
