//! The study method on top of the schedule: what a topic builds on, and what
//! follows from that.
//!
//! A topic can be given a name, say what it comes after, and say what it is
//! easily confused with, in the learner's own words in the topics file:
//!
//! ```text
//! - What does a page table map? #name::page-table
//! - Why does a TLB make translation fast? #after::page-table
//! - Segmentation against paging: which splits by size? #like::memory-split
//! ```
//!
//! These are ordinary tags, so they travel in the records every version of the
//! app already reads. From them:
//!
//! - **Mastery first.** A topic that has never been asked stays locked until
//!   everything it comes after has been recalled.
//! - **Credit flows down.** Recalling a topic is practice of what it builds on,
//!   so those come due later (a share of the time, never the whole of it), and a
//!   topic whose pass would stand in for several due ones is asked first.
//! - **Misses flow up.** While a topic is shaky, what builds on it is asked sooner.
//! - **No interference.** Topics marked alike are never new on the same day and
//!   never asked back to back.
//!
//! Nothing here is stored. It is worked out from the history each time, so two
//! computers with the same history agree, and a topics file with none of these
//! tags behaves exactly as it did before.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Duration, Utc};

use crate::state::{local_date, Card, Scheduler, State};

/// The share of a review a topic gets when something built on it is recalled.
pub const CREDIT: f64 = 0.5;
/// A topic missed this often is learned slowly: it gets no credit from others
/// and is always reviewed itself.
pub const SLOW_AFTER_MISSES: usize = 2;
/// How far up the chain credit is passed.
const DEPTH: usize = 3;

const NAME: &str = "name";
const AFTER: &str = "after";
const LIKE: &str = "like";

fn labels<'a>(card: &'a Card, kind: &'static str) -> impl Iterator<Item = &'a str> {
    card.tags.iter().filter_map(move |t| t.strip_prefix(kind)?.strip_prefix("::")).filter(|l| !l.is_empty())
}

/// Whether a tag is one of the method's own (a name or a link), not a subject.
pub fn is_link(tag: &str) -> bool {
    [NAME, AFTER, LIKE].iter().any(|k| tag.strip_prefix(k).is_some_and(|r| r.starts_with("::")))
}

/// Why a new topic is not asked yet.
#[derive(Debug, PartialEq)]
pub enum Wait<'a> {
    /// It comes after this topic, which has not been recalled yet.
    Needs(&'a Card),
    /// This topic, easily confused with it, was new today.
    Like(&'a Card),
}

/// What builds on what, among the topics in rotation.
#[derive(Default, Debug)]
pub struct Graph {
    needs: BTreeMap<String, Vec<String>>,
    feeds: BTreeMap<String, Vec<String>>,
    like: BTreeMap<String, BTreeSet<String>>,
    /// Links that name nothing: (topic, the name it comes after).
    pub unknown: Vec<(String, String)>,
    /// Links left out because they would make a circle: (topic, what it said it comes after).
    pub circles: Vec<(String, String)>,
}

impl Graph {
    pub fn build(state: &State) -> Self {
        let cards: Vec<&Card> = state.live_cards().filter(|c| c.kind == "drill").collect();
        let mut graph = Self::default();
        if !cards.iter().any(|c| c.tags.iter().any(|t| is_link(t))) {
            return graph;
        }
        let mut named: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for card in &cards {
            for label in labels(card, NAME) {
                named.entry(label).or_default().push(&card.key);
            }
            for label in labels(card, LIKE) {
                graph.like.entry(card.key.clone()).or_default().insert(label.to_string());
            }
        }
        for card in &cards {
            for label in labels(card, AFTER) {
                let targets: Vec<&str> = named.get(label).into_iter().flatten().copied().filter(|k| *k != card.key).collect();
                if targets.is_empty() {
                    graph.unknown.push((card.key.clone(), label.to_string()));
                }
                for target in targets {
                    // "A after B" when B already comes after A would be a circle: left out, and said so.
                    if graph.reaches(target, &card.key) {
                        graph.circles.push((card.key.clone(), target.to_string()));
                        continue;
                    }
                    let needs = graph.needs.entry(card.key.clone()).or_default();
                    if !needs.iter().any(|k| k == target) {
                        needs.push(target.to_string());
                        graph.feeds.entry(target.to_string()).or_default().push(card.key.clone());
                    }
                }
            }
        }
        graph
    }

    /// No topic names, comes after or is like another: nothing changes.
    pub fn is_empty(&self) -> bool {
        self.needs.is_empty() && self.like.is_empty()
    }

    /// Whether `from` comes after `to`, directly or through others.
    fn reaches(&self, from: &str, to: &str) -> bool {
        let mut seen = BTreeSet::new();
        let mut todo = vec![from];
        while let Some(key) = todo.pop() {
            if key == to {
                return true;
            }
            if seen.insert(key) {
                todo.extend(self.needs.get(key).into_iter().flatten().map(std::string::String::as_str));
            }
        }
        false
    }

    /// What this topic comes after, directly.
    pub fn needs(&self, key: &str) -> &[String] {
        self.needs.get(key).map_or(&[], |v| v.as_slice())
    }

    /// What comes after this topic, directly.
    pub fn feeds(&self, key: &str) -> &[String] {
        self.feeds.get(key).map_or(&[], |v| v.as_slice())
    }

    /// Marked as easily confused with each other.
    pub fn alike(&self, a: &str, b: &str) -> bool {
        a != b && matches!((self.like.get(a), self.like.get(b)), (Some(x), Some(y)) if !x.is_disjoint(y))
    }

    /// Recalled, and not missed since: what comes after it may begin.
    pub fn known(card: &Card) -> bool {
        card.memory.is_some() && card.last_grade().is_none_or(super::events::Grade::is_pass)
    }

    /// Why this topic must wait, if it must. Only a topic never asked can wait:
    /// one already in rotation is never taken out of it.
    pub fn wait<'a>(&self, state: &'a State, card: &Card, now: DateTime<Utc>) -> Option<Wait<'a>> {
        if self.is_empty() || !card.is_new() {
            return None;
        }
        for key in self.needs(&card.key) {
            if let Some(first) = state.cards.get(key).filter(|c| !Self::known(c)) {
                return Some(Wait::Needs(first));
            }
        }
        let today = local_date(now);
        let groups = self.like.get(&card.key)?;
        self.like
            .iter()
            .filter(|(key, theirs)| *key != &card.key && !theirs.is_disjoint(groups))
            .filter_map(|(key, _)| state.cards.get(key))
            .find(|c| c.history.first().is_some_and(|p| local_date(p.at) == today))
            .map(Wait::Like)
    }

    /// Whether credit from other topics counts for this one.
    fn takes_credit(card: &Card) -> bool {
        // Only once it is on a whole-day wait: a topic still in its learning steps is reviewed itself.
        Self::known(card) && !card.step && card.lapses() < SLOW_AFTER_MISSES
    }

    /// How much later this topic comes due because topics built on it were
    /// recalled since its own last review. A share of the time that had passed
    /// by then, smaller the further up the chain the recall was.
    pub fn credit(&self, state: &State, card: &Card) -> Duration {
        let Some(last) = card.last_review.filter(|_| !self.feeds.is_empty() && Self::takes_credit(card)) else {
            return Duration::zero();
        };
        let mut best = Duration::zero();
        let mut seen = BTreeSet::from([card.key.as_str()]);
        let mut level: Vec<&str> = vec![&card.key];
        let mut share = 1.0;
        for _ in 0..DEPTH {
            share *= CREDIT;
            let mut next = Vec::new();
            for key in level {
                for above in self.feeds(key) {
                    if !seen.insert(above) {
                        continue;
                    }
                    next.push(above.as_str());
                    let Some(above) = state.cards.get(above) else { continue };
                    let recalled = above.history.iter().rev().find(|p| p.grade.is_pass() && !p.aided).map(|p| p.at);
                    if let Some(at) = recalled.filter(|at| *at > last) {
                        let secs = ((at - last).num_seconds() as f64 * share) as i64;
                        best = best.max(Duration::seconds(secs));
                    }
                }
            }
            level = next;
        }
        best
    }

    /// When this topic is due, counting credit from what builds on it.
    pub fn due(&self, state: &State, card: &Card) -> Option<DateTime<Utc>> {
        let due = card.due?;
        Some(if card.step { due } else { due + self.credit(state, card) })
    }

    /// Due now, counting credit. Without links this is the card's own answer.
    pub fn is_due(&self, state: &State, card: &Card, now: DateTime<Utc>) -> bool {
        if self.feeds.is_empty() {
            return card.is_due(now);
        }
        match self.due(state, card) {
            None => false,
            Some(due) if card.step => due <= now,
            Some(due) => local_date(due) <= local_date(now),
        }
    }

    /// Predicted recall now, counting credit.
    pub fn recall(&self, state: &State, sched: &Scheduler, card: &Card, now: DateTime<Utc>) -> Option<f32> {
        match card.last_review {
            Some(last) if !self.feeds.is_empty() => sched.recall_since(card, last + self.credit(state, card), now),
            _ => sched.recall(card, now),
        }
    }

    /// How much more (or less) this topic should be preferred as the next
    /// question, for what asking it does to the topics around it.
    pub fn pull(&self, state: &State, card: &Card, now: DateTime<Utc>) -> f32 {
        let needs = self.needs(&card.key);
        if needs.is_empty() {
            return 1.0;
        }
        let below: Vec<&Card> = needs.iter().filter_map(|k| state.cards.get(k)).collect();
        if card.is_new() {
            // Moving on: a new topic that exercises known ones is the better next step.
            return 1.3;
        }
        let mut pull = 1.0;
        // One recall that stands in for several due reviews.
        let covered = below.iter().filter(|c| Self::takes_credit(c) && self.is_due(state, c, now)).count().min(3);
        pull *= 0.5f32.mul_add(covered as f32, 1.0);
        // What it builds on is shaky: this one is checked sooner too.
        if below.iter().any(|c| !c.is_new() && !Self::known(c)) {
            pull *= 1.5;
        }
        pull
    }
}

/// The learner's usual time for a correct answer, in seconds: the middle one of
/// the recent passes that were timed. `None` until there are enough to say.
pub fn usual_seconds(state: &State) -> Option<u32> {
    let mut timed: Vec<(DateTime<Utc>, u32)> = state
        .cards
        .values()
        .flat_map(|c| c.history.iter())
        .filter(|p| p.grade.is_pass() && !p.aided)
        .filter_map(|p| Some((p.at, p.seconds.filter(|s| *s > 0)?)))
        .collect();
    if timed.len() < 8 {
        return None;
    }
    timed.sort();
    let mut recent: Vec<u32> = timed.iter().rev().take(60).map(|(_, s)| *s).collect();
    recent.sort_unstable();
    Some(recent[recent.len() / 2])
}

/// A correct answer that took far longer than usual: known, but not yet fluent.
pub const fn slow(seconds: u32, usual: u32) -> bool {
    seconds > usual.saturating_mul(2) && seconds >= usual + 30
}

/// Whether a topic asks too much at once to be one recall, and why.
pub fn load(text: &str) -> Option<&'static str> {
    let prose = text.split("\n```").next().unwrap_or(text);
    if prose.matches('?').count() >= 2 {
        return Some("asks more than one question");
    }
    if prose.split_whitespace().count() > 45 {
        return Some("is long for one recall");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::drill::{self, Scope};
    use crate::events::{Envelope, Event, Grade, Review};
    use chrono::TimeZone;
    use proptest::prelude::*;

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 3, 2, 12, 0, 0).unwrap()
    }

    fn sched() -> Scheduler {
        Scheduler::new(&Config::default()).unwrap()
    }

    struct World {
        events: Vec<Envelope>,
        sched: Scheduler,
    }

    impl World {
        fn new(cards: &[(&str, &[&str])]) -> Self {
            let mut w = Self { events: vec![], sched: sched() };
            for (key, tags) in cards {
                w.push(t0() - Duration::days(1), Event::CardAdded { key: key.to_string(), kind: "drill".into(), item: format!("q {key}"), tags: tags.iter().map(ToString::to_string).collect(), source: None });
            }
            w
        }
        fn push(&mut self, at: DateTime<Utc>, event: Event) {
            let id = format!("e{}", self.events.len());
            self.events.push(Envelope { id, at, device: "t".into(), v: 0, event });
        }
        fn review(&mut self, key: &str, grade: Grade, at: DateTime<Utc>) {
            self.push(at, Event::Review(Review { key: key.into(), grade: Some(grade), mode: "drill".into(), ..Default::default() }));
        }
        fn state(&self) -> State {
            State::replay(&self.events, &self.sched)
        }
    }

    #[test]
    fn links_are_read_from_ordinary_tags() {
        let w = World::new(&[("a/D1", &["name::table", "os"]), ("a/D2", &["after::table"]), ("b/D1", &["after::table", "like::split"]), ("b/D2", &["like::split"])]);
        let g = Graph::build(&w.state());
        assert_eq!(g.needs("a/D2"), ["a/D1"]);
        assert_eq!(g.feeds("a/D1"), ["a/D2", "b/D1"]);
        assert!(g.alike("b/D1", "b/D2") && !g.alike("a/D1", "b/D1") && !g.alike("b/D1", "b/D1"));
        assert!(g.unknown.is_empty() && g.circles.is_empty());
        assert!(is_link("after::x") && is_link("name::x::y") && !is_link("os::after") && !is_link("after"));
    }

    #[test]
    fn a_name_on_several_topics_means_all_of_them() {
        // A whole chapter can carry one name on its Tags line.
        let w = World::new(&[("a/D1", &["name::basics"]), ("a/D2", &["name::basics"]), ("b/D1", &["after::basics"])]);
        assert_eq!(Graph::build(&w.state()).needs("b/D1"), ["a/D1", "a/D2"]);
    }

    #[test]
    fn a_link_to_nothing_and_a_circle_are_left_out_and_reported() {
        let w = World::new(&[("a/D1", &["name::one", "after::two"]), ("a/D2", &["name::two", "after::one"]), ("a/D3", &["after::nowhere"]), ("a/D4", &["name::self", "after::self"])]);
        let g = Graph::build(&w.state());
        assert_eq!(g.unknown, [("a/D3".to_string(), "nowhere".to_string()), ("a/D4".to_string(), "self".to_string())]);
        assert_eq!(g.circles.len(), 1, "one of the two links is kept, the other left out");
        assert_eq!(g.needs("a/D1").len() + g.needs("a/D2").len(), 1);
        // Something can always be asked.
        let state = w.state();
        assert!(state.cards.values().any(|c| g.wait(&state, c, t0()).is_none()));
    }

    #[test]
    fn a_new_topic_waits_until_what_it_comes_after_is_recalled() {
        let mut w = World::new(&[("a/D1", &["name::table"]), ("a/D2", &["after::table"])]);
        let state = w.state();
        let g = Graph::build(&state);
        assert_eq!(g.wait(&state, &state.cards["a/D2"], t0()), Some(Wait::Needs(&state.cards["a/D1"])));
        assert_eq!(g.wait(&state, &state.cards["a/D1"], t0()), None);
        // Only the first can be asked, whatever the roll.
        for i in 0..200 {
            assert_eq!(drill::pick(&state, &w.sched, &Scope::All, t0(), &[], i as f32 / 200.0).unwrap().key, "a/D1");
        }
        // A miss does not unlock it; a recall does.
        w.review("a/D1", Grade::Fail, t0());
        let state = w.state();
        assert!(Graph::build(&state).wait(&state, &state.cards["a/D2"], t0() + Duration::minutes(1)).is_some());
        w.review("a/D1", Grade::Pass, t0() + Duration::minutes(12));
        let state = w.state();
        assert_eq!(Graph::build(&state).wait(&state, &state.cards["a/D2"], t0() + Duration::minutes(13)), None);
    }

    #[test]
    fn a_topic_already_in_rotation_is_never_locked_again() {
        let mut w = World::new(&[("a/D1", &["name::table"]), ("a/D2", &["after::table"])]);
        w.review("a/D1", Grade::Pass, t0());
        w.review("a/D2", Grade::Pass, t0() + Duration::minutes(5));
        w.review("a/D1", Grade::Fail, t0() + Duration::days(3));
        let state = w.state();
        let g = Graph::build(&state);
        assert_eq!(g.wait(&state, &state.cards["a/D2"], t0() + Duration::days(3)), None);
        // But it is pulled forward while what it builds on is shaky.
        assert!(g.pull(&state, &state.cards["a/D2"], t0() + Duration::days(3)) > 1.0);
    }

    #[test]
    fn recalling_a_topic_is_part_credit_for_what_it_builds_on() {
        let mut w = World::new(&[("a/D1", &["name::table"]), ("a/D2", &["after::table", "name::tlb"]), ("a/D3", &["after::tlb"])]);
        // Learned: through both learning steps.
        for key in ["a/D1", "a/D2", "a/D3"] {
            w.review(key, Grade::Pass, t0() - Duration::minutes(11));
            w.review(key, Grade::Pass, t0());
        }
        let before = w.state();
        let g = Graph::build(&before);
        assert_eq!(g.credit(&before, &before.cards["a/D1"]), Duration::zero(), "nothing built on it was recalled since");
        // Ten days on, the topic at the top is recalled.
        let later = t0() + Duration::days(10);
        w.review("a/D3", Grade::Pass, later);
        let state = w.state();
        let g = Graph::build(&state);
        assert_eq!(g.credit(&state, &state.cards["a/D2"]), Duration::days(5), "half of the ten days, one step down");
        assert_eq!(g.credit(&state, &state.cards["a/D1"]), Duration::hours(60), "a quarter, two steps down");
        assert_eq!(g.credit(&state, &state.cards["a/D3"]), Duration::zero(), "credit never flows up");
        let own = state.cards["a/D2"].due.unwrap();
        assert_eq!(g.due(&state, &state.cards["a/D2"]), Some(own + Duration::days(5)));
        // The stored schedule itself is untouched: the same history gives the same memory as before.
        assert_eq!(state.cards["a/D1"].memory, before.cards["a/D1"].memory);
        assert_eq!(state.cards["a/D1"].due, before.cards["a/D1"].due);
        // And recall is predicted higher than by its own review alone, but below a full review.
        let (plain, with) = (w.sched.recall(&state.cards["a/D2"], later).unwrap(), g.recall(&state, &w.sched, &state.cards["a/D2"], later).unwrap());
        assert!(with > plain && with < 1.0, "{plain} < {with} < 1");
    }

    #[test]
    fn a_topic_learned_slowly_gets_no_credit_and_a_helped_answer_gives_none() {
        let mut w = World::new(&[("a/D1", &["name::table"]), ("a/D2", &["after::table"])]);
        w.review("a/D1", Grade::Fail, t0() - Duration::days(9));
        w.review("a/D1", Grade::Fail, t0() - Duration::days(8));
        w.review("a/D1", Grade::Pass, t0() - Duration::days(7));
        w.review("a/D2", Grade::Pass, t0());
        let state = w.state();
        assert_eq!(Graph::build(&state).credit(&state, &state.cards["a/D1"]), Duration::zero(), "missed twice: always reviewed itself");

        let mut w = World::new(&[("a/D1", &["name::table"]), ("a/D2", &["after::table"])]);
        w.review("a/D1", Grade::Pass, t0() - Duration::days(7));
        w.push(t0(), Event::Review(Review { key: "a/D2".into(), grade: Some(Grade::Pass), mode: "drill".into(), aided: true, ..Default::default() }));
        let state = w.state();
        assert_eq!(Graph::build(&state).credit(&state, &state.cards["a/D1"]), Duration::zero(), "a helped answer is not practice of what it builds on");
    }

    #[test]
    fn one_recall_that_stands_in_for_due_reviews_is_asked_first() {
        let mut w = World::new(&[("a/D1", &["name::x"]), ("a/D2", &["name::x"]), ("a/D3", &["after::x"]), ("a/D4", &[])]);
        for key in ["a/D1", "a/D2", "a/D3", "a/D4"] {
            w.review(key, Grade::Pass, t0() - Duration::minutes(11));
            w.review(key, Grade::Pass, t0());
        }
        let now = t0() + Duration::days(30);
        let state = w.state();
        let g = Graph::build(&state);
        assert_eq!(g.pull(&state, &state.cards["a/D3"], now), 2.0, "it covers two due topics");
        assert_eq!(g.pull(&state, &state.cards["a/D4"], now), 1.0);
        let (mut top, mut plain) = (0, 0);
        for i in 0..2000 {
            match drill::pick(&state, &w.sched, &Scope::All, now, &[], i as f32 / 2000.0).unwrap().key.as_str() {
                "a/D3" => top += 1,
                "a/D4" => plain += 1,
                _ => {}
            }
        }
        assert!(top as f32 > plain as f32 * 1.7, "the covering topic {top} against an equal one without links {plain}");
    }

    #[test]
    fn topics_marked_alike_are_never_new_on_one_day_or_back_to_back() {
        let mut w = World::new(&[("a/D1", &["like::split"]), ("a/D2", &["like::split"]), ("a/D3", &[]), ("a/D4", &[])]);
        let state = w.state();
        let first = drill::pick_where(&state, &w.sched, &Scope::All, t0(), &[], 0.0, |c| c.key.ends_with("D1")).unwrap().key.clone();
        w.review(&first, Grade::Pass, t0());
        let state = w.state();
        let g = Graph::build(&state);
        assert_eq!(g.wait(&state, &state.cards["a/D2"], t0() + Duration::minutes(5)), Some(Wait::Like(&state.cards["a/D1"])));
        for i in 0..300 {
            let next = drill::pick(&state, &w.sched, &Scope::All, t0() + Duration::minutes(5), std::slice::from_ref(&first), i as f32 / 300.0).unwrap();
            assert_ne!(next.key, "a/D2", "the look-alike is not new on the same day");
        }
        // The next day it may begin, but not straight after its look-alike.
        let tomorrow = t0() + Duration::days(1);
        assert_eq!(g.wait(&state, &state.cards["a/D2"], tomorrow), None);
        w.review("a/D2", Grade::Pass, tomorrow);
        let state = w.state();
        for i in 0..300 {
            let next = drill::pick(&state, &w.sched, &Scope::All, tomorrow + Duration::days(20), &["a/D2".to_string()], i as f32 / 300.0).unwrap();
            assert_ne!(next.key, "a/D1", "never back to back");
        }
    }

    #[test]
    fn without_links_nothing_changes() {
        let mut w = World::new(&[("a/D1", &["os"]), ("a/D2", &["os::after"]), ("b/D1", &[])]);
        w.review("a/D1", Grade::Pass, t0());
        w.review("a/D2", Grade::Fail, t0());
        let state = w.state();
        let g = Graph::build(&state);
        assert!(g.is_empty());
        let now = t0() + Duration::days(4);
        for card in state.cards.values() {
            assert_eq!(g.wait(&state, card, now), None);
            assert_eq!(g.is_due(&state, card, now), card.is_due(now));
            assert_eq!(g.due(&state, card), card.due);
            assert_eq!(g.recall(&state, &w.sched, card, now), w.sched.recall(card, now));
            assert_eq!(g.pull(&state, card, now), 1.0);
        }
    }

    #[test]
    fn a_slow_correct_answer_is_told_from_a_fluent_one() {
        let mut w = World::new(&[("a/D1", &[])]);
        assert_eq!(usual_seconds(&w.state()), None, "too few timed answers to say");
        for (i, secs) in [40, 50, 45, 60, 55, 48, 52, 44, 300].iter().enumerate() {
            w.push(t0() + Duration::days(i as i64), Event::Review(Review { key: "a/D1".into(), grade: Some(Grade::Pass), mode: "drill".into(), seconds: Some(*secs), ..Default::default() }));
        }
        let usual = usual_seconds(&w.state()).unwrap();
        assert_eq!(usual, 50, "the middle one, so one long answer does not move it");
        assert!(slow(180, usual) && !slow(90, usual) && !slow(usual, usual));
        assert!(!slow(25, 10), "short answers are never called slow over a few seconds");
    }

    #[test]
    fn a_topic_that_asks_too_much_is_flagged() {
        assert_eq!(load("What does a page table map?"), None);
        assert_eq!(load("What is a TLB? And why is it fast?"), Some("asks more than one question"));
        assert_eq!(load("Explain this\n```c\nint x = a ? b : c; int y = d ? e : f;\n```"), None, "code is not counted");
        assert_eq!(load(&"word ".repeat(60)), Some("is long for one recall"));
    }

    // ---- any links, any history ----

    const N: usize = 7;

    fn key(i: usize) -> String {
        format!("{}/D{}", if i.is_multiple_of(2) { "a" } else { "b" }, i)
    }

    /// The tags of each topic, and the answers given: which topic, the grade, the days since.
    type Made = (Vec<Vec<String>>, Vec<(usize, Grade, i64)>);

    /// Topics with arbitrary links (circles and dangling names included) and an arbitrary history.
    fn world() -> impl Strategy<Value = Made> {
        let tag = prop_oneof![
            (0usize..N).prop_map(|i| format!("name::n{i}")),
            (0usize..N + 2).prop_map(|i| format!("after::n{i}")),
            (0usize..3).prop_map(|i| format!("like::g{i}")),
            Just("os".to_string()),
        ];
        let grade = prop_oneof![Just(Grade::Fail), Just(Grade::Partial), Just(Grade::Pass), Just(Grade::Easy)];
        let gap = prop_oneof![1i64..120, 120i64..3_000, 3_000i64..80_000];
        (proptest::collection::vec(proptest::collection::vec(tag, 0..4), N), proptest::collection::vec((0usize..N, grade, gap), 0..30))
    }

    fn make(tags: &[Vec<String>]) -> World {
        let mut w = World { events: vec![], sched: sched() };
        for (i, t) in tags.iter().enumerate() {
            w.push(t0() - Duration::days(1), Event::CardAdded { key: key(i), kind: "drill".into(), item: format!("q{i}"), tags: t.clone(), source: None });
        }
        w
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(150))]

        /// A history played the way the app plays it (each question chosen by
        /// the app) never serves a locked topic, never asks look-alikes back to
        /// back while there is anything else, and never starts two on one day.
        #[test]
        fn nothing_locked_is_ever_served((tags, steps) in world(), rolls in proptest::collection::vec(0.0f32..1.0, 40)) {
            let mut w = make(&tags);
            let mut at = t0();
            let mut recent: Vec<String> = vec![];
            for (i, roll) in rolls.iter().enumerate() {
                let (_, grade, gap) = steps.get(i % steps.len().max(1)).copied().unwrap_or((0, Grade::Pass, 30));
                at += Duration::minutes(gap);
                let state = w.state();
                let g = Graph::build(&state);
                let Some(card) = drill::pick(&state, &w.sched, &Scope::All, at, &recent, *roll) else { break };
                prop_assert_eq!(g.wait(&state, card, at), None, "{} was served while it must wait", &card.key);
                if let Some(last) = recent.last() {
                    let others = state.live_cards().any(|c| &c.key != last && !g.alike(&c.key, last) && g.wait(&state, c, at).is_none());
                    prop_assert!(!(others && g.alike(&card.key, last)), "{} straight after its look-alike {}", &card.key, last);
                }
                let key = card.key.clone();
                w.review(&key, grade, at);
                recent.push(key);
            }
            // No two look-alikes had their first answer on the same day.
            let state = w.state();
            let g = Graph::build(&state);
            let firsts: Vec<(&String, chrono::NaiveDate)> = state.cards.values().filter_map(|c| Some((&c.key, local_date(c.history.first()?.at)))).collect();
            for (a, day_a) in &firsts {
                for (b, day_b) in &firsts {
                    prop_assert!(!(g.alike(a, b) && day_a == day_b), "{} and {} were both new on {}", a, b, day_a);
                }
            }
        }

        /// The links never make a circle, whatever was written, so there is
        /// always an order in which everything can be learned.
        #[test]
        fn the_links_can_always_be_learned_in_some_order((tags, _) in world()) {
            let w = make(&tags);
            let g = Graph::build(&w.state());
            let mut done: BTreeSet<String> = BTreeSet::new();
            loop {
                let ready: Vec<String> = (0..N).map(key).filter(|k| !done.contains(k) && g.needs(k).iter().all(|n| done.contains(n))).collect();
                if ready.is_empty() { break }
                done.extend(ready);
            }
            prop_assert_eq!(done.len(), N);
        }

        /// Credit only ever puts a review later, never by more than the time
        /// that had passed, and never changes what is stored.
        #[test]
        fn credit_only_postpones_and_never_by_more_than_the_time_passed((tags, steps) in world()) {
            let mut w = make(&tags);
            let mut at = t0();
            for (k, grade, gap) in &steps {
                at += Duration::minutes(*gap);
                w.review(&key(*k), *grade, at);
            }
            let state = w.state();
            let g = Graph::build(&state);
            for card in state.cards.values() {
                let credit = g.credit(&state, card);
                prop_assert!(credit >= Duration::zero());
                if let Some(last) = card.last_review {
                    prop_assert!(credit <= (at - last) / 2 + Duration::seconds(1), "{:?} for {:?} elapsed", credit, at - last);
                }
                if card.step || card.lapses() >= SLOW_AFTER_MISSES {
                    prop_assert_eq!(credit, Duration::zero());
                }
                prop_assert_eq!(g.due(&state, card), card.due.map(|d| d + credit));
                if let (Some(with), Some(plain)) = (g.recall(&state, &w.sched, card, at), w.sched.recall(card, at)) {
                    prop_assert!(with >= plain - 1e-6 && with <= 1.0);
                }
            }
            // Working it out twice gives the same answer: nothing is kept between calls.
            let again = Graph::build(&State::replay(&w.events, &w.sched));
            for card in state.cards.values() {
                prop_assert_eq!(again.credit(&state, card), g.credit(&state, card));
            }
        }
    }

    // ---- a simulated learner ----

    /// A learner whose memory is known exactly: each topic has a strength in
    /// days and a last practice, and recalling a topic really does practise
    /// what it builds on (by `spill` of a review).
    struct Learner {
        strength: Vec<f64>,
        last: Vec<Option<DateTime<Utc>>>,
        below: Vec<Vec<usize>>,
        spill: f64,
        seed: u64,
    }

    impl Learner {
        fn chance(&mut self) -> f64 {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            (self.seed >> 11) as f64 / (1u64 << 53) as f64
        }
        fn recall(&self, i: usize, now: DateTime<Utc>) -> Option<f64> {
            let days = (now - self.last[i]?).num_seconds() as f64 / 86_400.0;
            Some((1.0 + 19.0 / 81.0 * days / self.strength[i]).powf(-0.5))
        }
        /// Answer topic `i` now: whether it was recalled.
        fn answer(&mut self, i: usize, now: DateTime<Utc>) -> bool {
            // First met: learned from the chapter text.
            let ok = self.recall(i, now).is_none_or(|p| self.chance() < p);
            let gain = self.recall(i, now).map_or(1.0, |p| 2.4f64.mul_add((1.0 - p).max(0.05).sqrt(), 1.0));
            self.strength[i] = if ok { (self.strength[i] * gain).min(400.0) } else { (self.strength[i] * 0.4).max(0.5) };
            self.last[i] = Some(now);
            if ok {
                // Recalling it exercised what it builds on: a share of a review
                // for each, smaller the further down, in freshness and in strength.
                let (mut level, mut share) = (self.below[i].clone(), self.spill);
                for _ in 0..DEPTH {
                    let mut next = vec![];
                    for b in level {
                        if let (Some(last), Some(p)) = (self.last[b], self.recall(b, now)) {
                            let gain = 2.4f64.mul_add((1.0 - p).max(0.05).sqrt(), 1.0);
                            self.strength[b] = (self.strength[b] * share.mul_add(gain - 1.0, 1.0)).min(400.0);
                            self.last[b] = Some(last + Duration::seconds(((now - last).num_seconds() as f64 * share) as i64));
                        }
                        next.extend(self.below[b].clone());
                    }
                    level = next;
                    share *= self.spill;
                }
            }
            ok
        }
    }

    /// Months of study: each day, every due topic is reviewed and a few new
    /// ones are begun. Returns (reviews done, average true recall over the last
    /// two thirds of the run, new topics served while locked).
    fn study(linked: bool, spill: f64, days: i64, seed: u64) -> (usize, f64, usize) {
        // 8 chains of 5 topics, each topic building on the one before it.
        let (chains, len) = (8usize, 5usize);
        let n = chains * len;
        let name = |i: usize| format!("c{}/D{}", i / len, i % len + 1);
        let mut w = World { events: vec![], sched: sched() };
        let mut below = vec![vec![]; n];
        for (i, under) in below.iter_mut().enumerate() {
            let mut tags = vec![format!("name::t{i}")];
            if i % len > 0 {
                tags.push(format!("after::t{}", i - 1));
                under.push(i - 1);
            }
            if !linked {
                tags.clear();
            }
            w.push(t0() - Duration::days(1), Event::CardAdded { key: name(i), kind: "drill".into(), item: format!("q{i}"), tags, source: None });
        }
        let index: BTreeMap<String, usize> = (0..n).map(|i| (name(i), i)).collect();
        let mut learner = Learner { strength: vec![1.0; n], last: vec![None; n], below, spill, seed };
        let mut state = w.state();
        let (mut reviews, mut locked_served) = (0, 0);
        let (mut recall_sum, mut recall_n) = (0.0, 0usize);
        for day in 0..days {
            let mut now = t0() + Duration::days(day);
            // Reviews: whatever is due, the most useful first, until nothing is.
            for _ in 0..400 {
                let g = Graph::build(&state);
                let mut due: Vec<&Card> = state.live_cards().filter(|c| !c.is_new() && g.is_due(&state, c, now)).collect();
                due.sort_by(|a, b| g.pull(&state, b, now).total_cmp(&g.pull(&state, a, now)).then_with(|| a.key.cmp(&b.key)));
                let Some(card) = due.first() else { break };
                let (key, i) = (card.key.clone(), index[&card.key]);
                let grade = if learner.answer(i, now) { Grade::Pass } else { Grade::Fail };
                let id = format!("r{day}-{reviews}");
                reviews += 1;
                state.apply(&Envelope { id, at: now, device: "t".into(), v: 0, event: Event::Review(Review { key, grade: Some(grade), mode: "drill".into(), ..Default::default() }) }, &w.sched);
                now += Duration::minutes(4);
            }
            // New topics: three a day, chosen by the app.
            for k in 0..3 {
                let g = Graph::build(&state);
                let Some(card) = drill::pick_where(&state, &w.sched, &Scope::All, now, &[], learner.chance() as f32, Card::is_new) else { break };
                let (key, i) = (card.key.clone(), index[&card.key]);
                // Met before what it builds on was ever learned: it does not stick.
                let unready = learner.below[i].iter().any(|b| learner.last[*b].is_none());
                locked_served += usize::from(g.wait(&state, card, now).is_some());
                let ok = learner.answer(i, now) && !unready;
                if unready {
                    learner.strength[i] = 0.5;
                }
                let grade = if ok { Grade::Pass } else { Grade::Fail };
                state.apply(&Envelope { id: format!("n{day}-{k}"), at: now, device: "t".into(), v: 0, event: Event::Review(Review { key, grade: Some(grade), mode: "drill".into(), ..Default::default() }) }, &w.sched);
                now += Duration::minutes(4);
            }
            if day >= days / 3 {
                let end = t0() + Duration::days(day) + Duration::hours(20);
                for i in 0..n {
                    if let Some(p) = learner.recall(i, end) {
                        recall_sum += p;
                        recall_n += 1;
                    }
                }
            }
        }
        (reviews, recall_sum / recall_n.max(1) as f64, locked_served)
    }

    /// Six learners, 150 days each: (reviews, average true recall), with links and without.
    fn compare(spill: f64) -> ((usize, f64), (usize, f64)) {
        let (mut with, mut plain) = ((0usize, 0.0f64), (0usize, 0.0f64));
        let seeds = [11u64, 29, 47, 83, 101, 137];
        for seed in seeds {
            let (r, p, locked) = study(true, spill, 150, seed);
            assert_eq!(locked, 0, "a locked topic was served (seed {seed})");
            with = (with.0 + r, with.1 + p);
            let (r, p, _) = study(false, spill, 150, seed);
            plain = (plain.0 + r, plain.1 + p);
        }
        ((with.0, with.1 / seeds.len() as f64), (plain.0, plain.1 / seeds.len() as f64))
    }

    #[test]
    fn over_months_the_method_needs_fewer_reviews_for_the_same_recall() {
        // The premise of the method: recalling a topic is real practice of what
        // it builds on (here, 0.6 of a review one step down).
        let (with, plain) = compare(0.6);
        println!("links that hold: {} reviews with, {} without · true recall {:.3} against {:.3}", with.0, plain.0, with.1, plain.1);
        assert!((with.0 as f64) < plain.0 as f64 * 0.9, "reviews with links {} against {} without", with.0, plain.0);
        // Recall stays above what is asked for (95%), and within two points of reviewing everything.
        assert!(with.1 >= plain.1 - 0.02, "recall with links {:.3} against {:.3} without", with.1, plain.1);
        assert!(with.1 >= 0.95, "recall held at {:.3}", with.1);
    }

    #[test]
    fn links_that_do_not_hold_cost_little() {
        // The learner linked topics that do not really exercise each other:
        // the credit is then unearned. Recall must still hold up.
        let (with, plain) = compare(0.0);
        println!("links that do not hold: {} reviews with, {} without · true recall {:.3} against {:.3}", with.0, plain.0, with.1, plain.1);
        assert!(with.1 >= plain.1 - 0.04 && with.1 >= 0.9, "recall with unearned credit {:.3} against {:.3}", with.1, plain.1);
    }

    #[test]
    fn a_mixed_drill_keeps_changing_chapter() {
        // Four chapters of equal size, all equally forgotten.
        let cards: Vec<(String, Vec<&str>)> = (0..24).map(|i| (format!("c{}/D{}", i % 4, i / 4 + 1), vec![])).collect();
        let refs: Vec<(&str, &[&str])> = cards.iter().map(|(k, t)| (k.as_str(), t.as_slice())).collect();
        let w = World::new(&refs);
        let state = w.state();
        let mut learner = Learner { strength: vec![], last: vec![], below: vec![], spill: 0.0, seed: 7 };
        let (mut same, mut total) = (0, 0);
        for _ in 0..300 {
            let mut recent: Vec<String> = vec![];
            for _ in 0..12 {
                let card = drill::pick(&state, &w.sched, &Scope::All, t0(), &recent, learner.chance() as f32).unwrap();
                if let Some(last) = recent.last() {
                    total += 1;
                    same += usize::from(state.cards[last].chapter == card.chapter);
                }
                recent.push(card.key.clone());
            }
        }
        let rate = same as f64 / f64::from(total);
        // Chosen blindly, one question in four (less the repeat) would stay in the same chapter.
        assert!(rate < 0.16, "the next question stayed in the same chapter {:.1}% of the time", rate * 100.0);
    }
}
