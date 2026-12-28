//! Choosing the next drill question.
//!
//! `/drill` is weighted-random by forgetting: the lower the predicted recall,
//! the likelier the pick. It never walks the list in order, mixes chapters when
//! the pool spans more than one, and brings a missed card back after at least
//! one other question.

use chrono::{DateTime, Utc};

use crate::method::Graph;
use crate::state::{tag_matches, Card, Scheduler, State};

/// Which cards a drill draws from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// One chapter's topics.
    Chapter(String),
    /// Every chapter, interleaved.
    All,
    /// Every topic under a tag prefix, across chapters.
    Tag(String),
    /// An explicit card list (a drill goal).
    Keys(Vec<String>),
}

impl Scope {
    pub fn label(&self) -> String {
        match self {
            Self::Chapter(c) => c.clone(),
            Self::All => "all chapters".to_string(),
            Self::Tag(t) => format!("#{t}"),
            Self::Keys(k) => format!("{} goal cards", k.len()),
        }
    }
}

/// Recall assumed for a card that has never been asked: surfaced early, not always first.
const NEW_RECALL: f32 = 0.3;

pub fn pool<'a>(state: &'a State, scope: &Scope) -> Vec<&'a Card> {
    state
        .live_cards()
        .filter(|c| c.kind == "drill")
        .filter(|c| match scope {
            Scope::Chapter(ch) => &c.chapter == ch,
            Scope::All => true,
            Scope::Tag(t) => tag_matches(&c.tags, t),
            Scope::Keys(keys) => keys.contains(&c.key),
        })
        .collect()
}

fn weight(card: &Card, sched: &Scheduler, now: DateTime<Utc>, recent: &[String], many_chapters: bool, state: &State, graph: &Graph) -> f32 {
    // With links between topics, recalling one is part-practice of what it
    // builds on; without any, this is the card's own recall and nothing more.
    let recall = graph.recall(state, sched, card, now).unwrap_or(NEW_RECALL);
    let mut w = (1.0 - recall).max(0.02) * graph.pull(state, card, now);
    if card.step {
        // Missed earlier this session: strongly preferred once its step is up,
        // held back until then so something else comes in between.
        w = if card.is_due(now) { w.max(0.5) * 4.0 } else { w * 0.1 };
    } else if card.clean_today(now) {
        w *= 0.1;
    }
    if many_chapters {
        let chapter_of = |key: &String| state.cards.get(key).map(|c| c.chapter.as_str());
        let mut last = recent.iter().rev().map(chapter_of);
        if last.next().flatten() == Some(card.chapter.as_str()) {
            w *= 0.5;
            if last.next().flatten() == Some(card.chapter.as_str()) {
                w *= 0.4;
            }
        }
    }
    w
}

/// Why nothing in scope can be asked although topics are waiting: the first
/// waiting topic and what it waits for.
pub fn waiting<'a>(state: &'a State, scope: &Scope, now: DateTime<Utc>) -> Option<(&'a Card, crate::method::Wait<'a>)> {
    let graph = Graph::build(state);
    pool(state, scope).into_iter().find_map(|c| Some((c, graph.wait(state, c, now)?)))
}

/// A uniform random number in `[0, 1)` for [`pick`].
pub fn roll() -> f32 {
    rand::random::<f32>()
}

/// Pick the next card. `recent` is the keys asked so far this session, oldest
/// first; `roll` is a uniform random number in `[0, 1)`.
pub fn pick<'a>(
    state: &'a State,
    sched: &Scheduler,
    scope: &Scope,
    now: DateTime<Utc>,
    recent: &[String],
    roll: f32,
) -> Option<&'a Card> {
    pick_where(state, sched, scope, now, recent, roll, |_| true)
}

/// Whether the learner has written working code for this topic at least once.
pub fn coded(card: &Card) -> bool {
    card.history.iter().any(|p| p.form.as_deref() == Some("code") && matches!(p.grade, crate::events::Grade::Pass | crate::events::Grade::Easy))
}

/// Topics in scope, and how many of them have been coded once.
pub fn code_coverage(state: &State, scope: &Scope) -> (usize, usize) {
    let cards = pool(state, scope);
    (cards.iter().filter(|c| coded(c)).count(), cards.len())
}

/// Like [`pick`], over the cards in scope that `keep` accepts.
pub fn pick_where<'a>(
    state: &'a State,
    sched: &Scheduler,
    scope: &Scope,
    now: DateTime<Utc>,
    recent: &[String],
    roll: f32,
    keep: impl Fn(&Card) -> bool,
) -> Option<&'a Card> {
    let graph = Graph::build(state);
    let mut cards = pool(state, scope);
    cards.retain(|c| keep(c));
    // A new topic is not begun before what it comes after is recalled, nor on
    // the day a look-alike was begun.
    cards.retain(|c| graph.wait(state, c, now).is_none());
    if cards.len() > 1 {
        // Never the same card twice in a row.
        if let Some(last) = recent.last() {
            cards.retain(|c| &c.key != last);
            // Nor a look-alike straight after it, while there is anything else.
            if cards.iter().any(|c| !graph.alike(&c.key, last)) {
                cards.retain(|c| !graph.alike(&c.key, last));
            }
        }
    }
    let many = cards.iter().any(|c| c.chapter != cards[0].chapter);
    let weights: Vec<f32> = cards.iter().map(|c| weight(c, sched, now, recent, many, state, &graph)).collect();
    let total: f32 = weights.iter().sum();
    if cards.is_empty() || total <= 0.0 {
        return None;
    }
    let mut target = roll.clamp(0.0, 0.999_999) * total;
    for (card, w) in cards.iter().zip(&weights) {
        if target < *w {
            return Some(card);
        }
        target -= w;
    }
    cards.last().copied()
}

/// Next card for a drill goal: worst first (never asked, then lowest recall)
/// among cards that still need a pass today. `None` once every card is either
/// clean today or mastered, which ends the session.
pub fn pick_for_goal<'a>(
    state: &'a State,
    sched: &Scheduler,
    keys: &[String],
    now: DateTime<Utc>,
    recent: &[String],
) -> Option<&'a Card> {
    let graph = Graph::build(state);
    let mut todo: Vec<&Card> = keys
        .iter()
        .filter_map(|k| state.cards.get(k))
        .filter(|c| !c.retired && !c.clean_today(now))
        .filter(|c| graph.wait(state, c, now).is_none())
        .collect();
    todo.sort_by(|a, b| {
        let ra = sched.recall(a, now).unwrap_or(-1.0);
        let rb = sched.recall(b, now).unwrap_or(-1.0);
        ra.total_cmp(&rb).then_with(|| a.key.cmp(&b.key))
    });
    if todo.len() > 1 {
        if let Some(last) = recent.last() {
            todo.retain(|c| &c.key != last);
        }
    }
    todo.first().copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::events::{Event, Grade, Log, Review};
    use chrono::Duration;

    fn world(cards: &[(&str, &[&str])]) -> (tempfile::TempDir, Log, Scheduler) {
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "t").unwrap();
        for (key, tags) in cards {
            log.append_at(
                Event::CardAdded {
                    key: key.to_string(),
                    kind: "drill".into(),
                    item: format!("q {key}"),
                    tags: tags.iter().map(ToString::to_string).collect(),
                    source: None,
                },
                Utc::now() - Duration::days(60),
            )
            .unwrap();
        }
        (dir, log, Scheduler::new(&Config::default()).unwrap())
    }

    fn review(log: &mut Log, key: &str, grade: Grade, at: DateTime<Utc>) {
        log.append_at(Event::Review(Review { key: key.into(), grade: Some(grade), mode: "drill".into(), ..Default::default() }), at)
            .unwrap();
    }

    #[test]
    fn scopes_select_the_right_pool() {
        let (_d, log, sched) = world(&[("a/D1", &["os"]), ("a/D2", &["os::linux"]), ("b/D1", &["crypto"])]);
        let state = State::replay(&log.events, &sched);
        assert_eq!(pool(&state, &Scope::Chapter("a".into())).len(), 2);
        assert_eq!(pool(&state, &Scope::All).len(), 3);
        assert_eq!(pool(&state, &Scope::Tag("OS".into())).len(), 2);
        assert_eq!(pool(&state, &Scope::Tag("linux".into())).len(), 0);
        assert_eq!(pool(&state, &Scope::Keys(vec!["b/D1".into()])).len(), 1);
    }

    #[test]
    fn forgotten_cards_are_picked_far_more_often_than_fresh_ones() {
        let (_d, mut log, sched) = world(&[("a/D1", &[]), ("a/D2", &[])]);
        let now = Utc::now();
        review(&mut log, "a/D1", Grade::Pass, now - Duration::days(40)); // long overdue
        review(&mut log, "a/D2", Grade::Easy, now - Duration::days(1)); // fresh
        let state = State::replay(&log.events, &sched);
        let mut d1 = 0;
        for i in 0..1000 {
            let c = pick(&state, &sched, &Scope::Chapter("a".into()), now, &[], i as f32 / 1000.0).unwrap();
            d1 += u32::from(c.key == "a/D1");
        }
        assert!(d1 > 700, "overdue card picked {d1}/1000");
        assert!(d1 < 1000, "fresh card must stay reachable");
    }

    #[test]
    fn never_repeats_the_last_card_and_mixes_chapters() {
        let (_d, log, sched) = world(&[("a/D1", &[]), ("a/D2", &[]), ("b/D1", &[])]);
        let state = State::replay(&log.events, &sched);
        let now = Utc::now();
        let recent = vec!["a/D1".to_string()];
        let mut other_chapter = 0;
        for i in 0..1000 {
            let c = pick(&state, &sched, &Scope::All, now, &recent, i as f32 / 1000.0).unwrap();
            assert_ne!(c.key, "a/D1");
            other_chapter += u32::from(c.chapter == "b");
        }
        assert!(other_chapter > 600, "interleaving favoured the other chapter {other_chapter}/1000");
    }

    #[test]
    fn a_missed_card_waits_then_comes_back_first() {
        let (_d, mut log, sched) = world(&[("a/D1", &[]), ("a/D2", &[]), ("a/D3", &[])]);
        let t0 = Utc::now();
        review(&mut log, "a/D1", Grade::Fail, t0);
        let state = State::replay(&log.events, &sched);
        let scope = Scope::Chapter("a".into());
        let recent = vec!["a/D1".to_string(), "a/D2".to_string()];
        let count = |now| {
            (0..1000)
                .filter(|i| pick(&state, &sched, &scope, now, &recent, *i as f32 / 1000.0).unwrap().key == "a/D1")
                .count()
        };
        assert!(count(t0 + Duration::minutes(2)) < 150, "held back during its step");
        assert!(count(t0 + Duration::minutes(11)) > 600, "preferred once the step is up");
    }

    #[test]
    fn goal_pick_is_worst_first_and_ends_when_clean() {
        let (_d, mut log, sched) = world(&[("a/D1", &[]), ("a/D2", &[])]);
        let keys = vec!["a/D1".to_string(), "a/D2".to_string()];
        let now = Utc::now();
        review(&mut log, "a/D2", Grade::Pass, now - Duration::days(20));
        let state = State::replay(&log.events, &sched);
        assert_eq!(pick_for_goal(&state, &sched, &keys, now, &[]).unwrap().key, "a/D1", "never-asked first");
        review(&mut log, "a/D1", Grade::Pass, now);
        review(&mut log, "a/D2", Grade::Pass, now);
        let state = State::replay(&log.events, &sched);
        assert!(pick_for_goal(&state, &sched, &keys, now, &[]).is_none());
    }
}
