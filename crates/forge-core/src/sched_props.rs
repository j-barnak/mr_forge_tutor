//! Properties of the schedule that must hold for any review history, and the
//! values that define FSRS itself.
#![cfg(test)]

use chrono::{DateTime, Duration, TimeZone, Utc};
use proptest::prelude::*;

use crate::config::Config;
use crate::events::{Envelope, Event, Grade, Review};
use crate::state::{day_begins, sched_day, Card, Scheduler, State};

const KEYS: [&str; 3] = ["ch/D1", "ch/D2", "other/D1"];

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap()
}

fn env(n: usize, at: DateTime<Utc>, event: Event) -> Envelope {
    Envelope { id: format!("e{n}"), at, device: "t".into(), v: 0, event }
}

fn added(n: usize, key: &str) -> Envelope {
    env(n, t0(), Event::CardAdded { key: key.into(), kind: "drill".into(), item: "q".into(), tags: vec![], source: None })
}

fn review(n: usize, at: DateTime<Utc>, key: &str, grade: Grade) -> Envelope {
    env(n, at, Event::Review(Review { key: key.into(), grade: Some(grade), mode: "drill".into(), ..Default::default() }))
}

fn grade() -> impl Strategy<Value = Grade> {
    prop_oneof![Just(Grade::Fail), Just(Grade::Partial), Just(Grade::Pass), Just(Grade::Easy)]
}

/// A history: which topic, the grade, and how long after the one before (minutes to months).
fn history() -> impl Strategy<Value = Vec<(usize, Grade, i64)>> {
    let gap = prop_oneof![1i64..120, 120i64..3_000, 3_000i64..200_000, 200_000i64..2_000_000];
    proptest::collection::vec((0usize..KEYS.len(), grade(), gap), 0..40)
}

fn build(steps: &[(usize, Grade, i64)]) -> (Vec<Envelope>, DateTime<Utc>) {
    let mut events: Vec<Envelope> = KEYS.iter().enumerate().map(|(i, k)| added(i, k)).collect();
    let mut at = t0();
    for (i, (k, g, gap)) in steps.iter().enumerate() {
        at += Duration::minutes(*gap);
        events.push(review(100 + i, at, KEYS[*k], *g));
    }
    (events, at)
}

fn same(a: &Card, b: &Card) -> bool {
    a.memory == b.memory && a.due == b.due && a.last_review == b.last_review && a.step == b.step && a.history == b.history
}

/// The wait a topic is on, in study days from when it was last answered.
fn wait_days(card: &Card) -> i64 {
    (sched_day(card.due.unwrap()) - sched_day(card.last_review.unwrap())).num_days()
}

/// The step Again sends a topic to: the first learning step, or the relearning step once it has been on a whole-day wait.
fn again_secs(before: &Card) -> i64 {
    if before.memory.is_some() && (!before.step || before.relearning) { 600 } else { 60 }
}

/// A retry after a step of `secs`: that long and up to a quarter more, or the start of the next study day if that comes first.
fn is_retry(card: &Card, at: DateTime<Utc>, secs: i64) -> bool {
    let (due, step) = (card.due.unwrap(), Duration::seconds(secs));
    let tomorrow = day_begins(sched_day(at) + Duration::days(1));
    card.step && if step >= tomorrow - at { due == tomorrow } else { due >= at + step && due <= at + step + step / 4 }
}

fn sched(cfg: &Config) -> Scheduler {
    Scheduler::new(cfg).unwrap()
}

/// What a grade given now would do to one card.
fn after(s: &Scheduler, events: &[Envelope], key: &str, g: Grade, at: DateTime<Utc>) -> Card {
    let mut all = events.to_vec();
    all.push(review(9_000, at, key, g));
    State::replay(&all, s).cards[key].clone()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn the_same_history_gives_the_same_schedule_every_time(steps in history()) {
        let s = sched(&Config::default());
        let (events, _) = build(&steps);
        let (a, b) = (State::replay(&events, &s), State::replay(&events, &s));
        for k in KEYS {
            prop_assert!(same(&a.cards[k], &b.cards[k]));
        }
        // Applied one record at a time, as the app does while you study, it ends the same.
        let mut c = State::default();
        for e in &events {
            c.apply(e, &s);
        }
        for k in KEYS {
            prop_assert!(same(&a.cards[k], &c.cards[k]));
        }
    }

    #[test]
    fn a_better_grade_never_brings_a_topic_back_sooner(steps in history(), k in 0usize..KEYS.len(), wait in 1i64..400_000) {
        let s = sched(&Config::default());
        let (events, last) = build(&steps);
        let now = last + Duration::minutes(wait);
        let due: Vec<DateTime<Utc>> = [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy].iter().map(|g| after(&s, &events, KEYS[k], *g, now).due.unwrap()).collect();
        prop_assert!(due[0] <= due[1] && due[1] <= due[2] && due[2] <= due[3], "again {} hard {} good {} easy {}", due[0], due[1], due[2], due[3]);
    }

    #[test]
    fn every_grade_schedules_the_topic_in_the_future_and_never_past_the_longest_wait(steps in history(), k in 0usize..KEYS.len(), g in grade(), wait in 1i64..400_000, max in 1u32..4000) {
        let cfg = Config { maximum_interval: max, ..Config::default() };
        let s = sched(&cfg);
        let (events, last) = build(&steps);
        let now = last + Duration::minutes(wait);
        let card = after(&s, &events, KEYS[k], g, now);
        let due = card.due.unwrap();
        prop_assert!(due > now, "due {due} is not after {now}");
        prop_assert!(card.step || wait_days(&card) <= i64::from(max), "due {due} is past the longest wait of {max} days");
        let m = card.memory.unwrap();
        prop_assert!(m.stability.is_finite() && m.stability > 0.0 && m.difficulty.is_finite() && (1.0..=10.0).contains(&m.difficulty), "{m:?}");
    }

    #[test]
    fn a_miss_comes_back_in_the_same_sitting_and_never_lengthens_the_wait(steps in history(), k in 0usize..KEYS.len(), wait in 1i64..400_000) {
        let cfg = Config::default();
        let s = sched(&cfg);
        let (events, last) = build(&steps);
        let now = last + Duration::minutes(wait);
        let missed = after(&s, &events, KEYS[k], Grade::Fail, now);
        let before = State::replay(&events, &s).cards[KEYS[k]].clone();
        prop_assert!(is_retry(&missed, now, again_secs(&before)), "missed at {now}, back at {:?}", missed.due);
        if let (Some(was), Some(is)) = (before.memory, missed.memory) {
            prop_assert!(is.stability <= was.stability + 1e-3, "a miss raised stability from {} to {}", was.stability, is.stability);
        }
    }

    #[test]
    fn a_grade_changes_only_the_topic_it_was_given_on(steps in history(), k in 0usize..KEYS.len(), g in grade(), wait in 1i64..400_000) {
        let s = sched(&Config::default());
        let (mut events, last) = build(&steps);
        let before = State::replay(&events, &s);
        events.push(review(9_000, last + Duration::minutes(wait), KEYS[k], g));
        let now = State::replay(&events, &s);
        for (i, key) in KEYS.iter().enumerate() {
            prop_assert_eq!(same(&before.cards[*key], &now.cards[*key]), i != k);
        }
    }

    #[test]
    fn recall_only_falls_as_time_passes_and_stays_a_probability(steps in history(), k in 0usize..KEYS.len(), a in 0i64..500_000, b in 0i64..500_000) {
        let s = sched(&Config::default());
        let (events, last) = build(&steps);
        let state = State::replay(&events, &s);
        let card = &state.cards[KEYS[k]];
        let (soon, later) = (a.min(b), a.max(b));
        if let (Some(x), Some(y)) = (s.recall(card, last + Duration::minutes(soon)), s.recall(card, last + Duration::minutes(later))) {
            prop_assert!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y));
            prop_assert!(y <= x + 1e-6, "recall rose from {x} to {y}");
        }
    }

    /// Taking a grade back leaves the schedule exactly as if it had never been given,
    /// wherever in the history that grade is, and grading again is the same as having
    /// graded that way the first time.
    #[test]
    fn a_grade_taken_back_is_as_if_never_given(steps in history().prop_filter("needs a review", |s| !s.is_empty()), pick in any::<prop::sample::Index>(), again in grade()) {
        let s = sched(&Config::default());
        let (events, last) = build(&steps);
        let reviews: Vec<usize> = events.iter().enumerate().filter(|(_, e)| matches!(e.event, Event::Review(_))).map(|(i, _)| i).collect();
        let at = reviews[pick.index(reviews.len())];
        let Event::Review(taken) = events[at].event.clone() else { unreachable!() };
        let mut without = events.clone();
        without.remove(at);
        let mut undone = events.clone();
        undone.push(env(9_500, last + Duration::seconds(5), Event::Review(Review { key: taken.key.clone(), mode: taken.mode.clone(), amends: Some(events[at].id.clone()), ..Default::default() })));
        let (a, b) = (State::replay(&without, &s), State::replay(&undone, &s));
        for k in KEYS {
            prop_assert!(same(&a.cards[k], &b.cards[k]), "{k} differs after taking a grade back");
        }
        // Graded again, later: the same as that grade in a history that never had the first one.
        let when = last + Duration::minutes(3);
        without.push(review(9_600, when, &taken.key, again));
        undone.push(review(9_600, when, &taken.key, again));
        let (a, b) = (State::replay(&without, &s), State::replay(&undone, &s));
        for k in KEYS {
            prop_assert!(same(&a.cards[k], &b.cards[k]), "{k} differs after grading again");
        }
    }
}

/// The values that define FSRS: the first grade on a new topic sets its stability to the
/// model's own starting value for that grade, and a topic is due when recall has fallen
/// to the retention asked for.
#[test]
fn the_first_grade_sets_stability_to_the_models_starting_values() {
    let cfg = Config::default();
    let s = sched(&cfg);
    let events = vec![added(0, "ch/D1")];
    for (i, g) in [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy].into_iter().enumerate() {
        let card = after(&s, &events, "ch/D1", g, t0());
        let got = card.memory.unwrap().stability;
        assert!((got - cfg.fsrs_parameters[i]).abs() < 1e-4, "{g:?}: stability {got}, the model starts it at {}", cfg.fsrs_parameters[i]);
    }
}

#[test]
fn a_topic_is_due_when_recall_has_fallen_to_the_retention_asked_for() {
    for retention in [0.80f32, 0.90, 0.95] {
        let cfg = Config { desired_retention: retention, maximum_interval: 36_500, spread_intervals: false, ..Config::default() };
        let s = sched(&cfg);
        // Several good answers, so the wait is long enough for rounding to whole days not to matter.
        let mut events = vec![added(0, "ch/D1")];
        let mut at = t0();
        for n in 0..8 {
            events.push(review(10 + n, at, "ch/D1", Grade::Pass));
            let card = State::replay(&events, &s).cards["ch/D1"].clone();
            at += Duration::days(wait_days(&card));
            if wait_days(&card) >= 20 {
                break;
            }
        }
        let card = State::replay(&events, &s).cards["ch/D1"].clone();
        let days = wait_days(&card);
        assert!(days >= 20, "interval {days} days is too short to test at {retention}");
        // The wait is in whole study days: recall is measured that many days on.
        let due = card.last_review.unwrap() + Duration::days(days);
        let at_due = s.recall(&card, due).unwrap();
        let a_day_early = s.recall(&card, due - Duration::days(1)).unwrap();
        let a_day_late = s.recall(&card, due + Duration::days(1)).unwrap();
        assert!(a_day_early >= retention - 0.002 || at_due >= retention - 0.002, "recall is already {a_day_early} a day before it is due (asked for {retention})");
        assert!(a_day_late <= retention + 0.002, "recall is still {a_day_late} a day after it is due (asked for {retention})");
        assert!((at_due - retention).abs() < 0.01, "recall when due is {at_due}, asked for {retention}");
    }
}

/// Stability is the wait after which recall has fallen to 90%. FSRS-6 counts that wait in
/// whole days, so the check is made where the stability is a whole number of days.
#[test]
fn recall_is_ninety_percent_when_a_topics_stability_in_days_has_passed() {
    let mut cfg = Config::default();
    cfg.fsrs_parameters[3] = 8.0;
    let s = sched(&cfg);
    let events = vec![added(0, "ch/D1"), review(1, t0(), "ch/D1", Grade::Easy)];
    let card = State::replay(&events, &s).cards["ch/D1"].clone();
    assert_eq!(card.memory.unwrap().stability, 8.0);
    let r = s.recall(&card, t0() + Duration::days(8)).unwrap();
    assert!((r - 0.9).abs() < 1e-4, "recall after 8 days at stability 8 is {r}; stability is defined as the time for it to reach 0.9");
    assert_eq!(s.recall(&card, t0()).unwrap(), 1.0, "recall straight after an answer is certain");
}

#[test]
fn asking_for_more_retention_brings_topics_back_sooner() {
    let events = vec![added(0, "ch/D1"), review(1, t0(), "ch/D1", Grade::Pass), review(2, t0() + Duration::days(3), "ch/D1", Grade::Pass)];
    let due = |r: f32| State::replay(&events, &sched(&Config { desired_retention: r, ..Config::default() })).cards["ch/D1"].due.unwrap();
    assert!(due(0.95) <= due(0.90) && due(0.90) <= due(0.80));
    assert!(due(0.95) < due(0.80));
}

/// FSRS-6 written out from its published formulas, apart from the library the app uses,
/// so the two can be held against each other. `w` are the 21 parameters.
mod by_the_book {
    pub fn recall(w: &[f32], days: f64, s: f64) -> f64 {
        let decay = -f64::from(w[20]);
        let factor = 0.9f64.powf(1.0 / decay) - 1.0;
        (1.0 + factor * days / s).powf(decay)
    }

    fn first_difficulty(w: &[f32], g: f64) -> f64 {
        f64::from(w[4]) - (f64::from(w[5]) * (g - 1.0)).exp() + 1.0
    }

    /// Stability and difficulty after the first answer.
    pub fn first(w: &[f32], g: usize) -> (f64, f64) {
        (f64::from(w[g - 1]).clamp(0.001, 36_500.0), first_difficulty(w, g as f64).clamp(1.0, 10.0))
    }

    /// Stability and difficulty after an answer `days` after the last (none: later the same day).
    pub fn next(w: &[f32], (s, d): (f64, f64), g: usize, days: f64) -> (f64, f64) {
        let par = |i: usize| f64::from(w[i]);
        let kept = recall(w, days, s);
        let stability = if days < 1.0 {
            let grown = (par(17) * (g as f64 - 3.0 + par(18))).exp() * s.powf(-par(19));
            // Only a miss shrinks it the same day (the library Anki uses holds Hard level too).
            s * if g >= 2 { grown.max(1.0) } else { grown }
        } else if g == 1 {
            let forgot = par(11) * d.powf(-par(12)) * ((s + 1.0).powf(par(13)) - 1.0) * ((1.0 - kept) * par(14)).exp();
            forgot.min(s / (par(17) * par(18)).exp())
        } else {
            let hard = if g == 2 { par(15) } else { 1.0 };
            let easy = if g == 4 { par(16) } else { 1.0 };
            s * (par(8).exp() * (11.0 - d) * s.powf(-par(9)) * ((1.0 - kept) * par(10)).exp_m1() * hard).mul_add(easy, 1.0)
        };
        let moved = d + -par(6) * (g as f64 - 3.0) * (10.0 - d) / 9.0;
        let difficulty = (1.0 - par(7)).mul_add(moved, par(7) * first_difficulty(w, 4.0));
        (stability.clamp(0.001, 36_500.0), difficulty.clamp(1.0, 10.0))
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]
    /// For any run of answers a day or more apart, the memory the app holds for a topic is
    /// the one the FSRS-6 formulas give, and so is the chance of recall it shows.
    #[test]
    fn the_schedule_is_fsrs_6_by_its_formulas(steps in proptest::collection::vec((grade(), prop_oneof![3 => 1i64..200, 1 => Just(0i64)]), 1..14), later in 0i64..400) {
        // The exact wait: the few days it is spread by are held to their own rule below.
        let cfg = Config { spread_intervals: false, ..Config::default() };
        let s = sched(&cfg);
        let w = &cfg.fsrs_parameters;
        let number = |g: Grade| match g { Grade::Fail => 1, Grade::Partial => 2, Grade::Pass => 3, Grade::Easy => 4 };
        let mut events = vec![added(0, "ch/D1")];
        let mut at = t0();
        let mut expected: Option<(f64, f64)> = None;
        for (i, (g, days)) in steps.iter().enumerate() {
            expected = Some(expected.map_or_else(
                || by_the_book::first(w, number(*g)),
                |memory| {
                    // No days: answered again a few minutes on, the same study day.
                    let before = at;
                    at += if *days == 0 { Duration::minutes(7) } else { Duration::days(*days) };
                    by_the_book::next(w, memory, number(*g), (sched_day(at) - sched_day(before)).num_days() as f64)
                },
            ));
            events.push(review(10 + i, at, "ch/D1", *g));
            let card = State::replay(&events, &s).cards["ch/D1"].clone();
            let got = card.memory.unwrap();
            let (stability, difficulty) = expected.unwrap();
            prop_assert!((f64::from(got.stability) - stability).abs() <= 0.002f64.mul_add(stability, 0.002), "answer {}: stability {} here, {} by the formulas", i + 1, got.stability, stability);
            prop_assert!((f64::from(got.difficulty) - difficulty).abs() <= 0.01, "answer {}: difficulty {} here, {} by the formulas", i + 1, got.difficulty, difficulty);
            // The formulas' own memory carries on from the app's, so one rounding does not grow into a difference.
            expected = Some((f64::from(got.stability), f64::from(got.difficulty)));
            let shown = f64::from(s.recall(&card, at + Duration::days(later)).unwrap());
            let by_formula = by_the_book::recall(w, later as f64, f64::from(got.stability));
            prop_assert!((shown - by_formula).abs() < 0.002, "recall {} days on: {} here, {} by the formulas", later, shown, by_formula);
            // Due on the day recall reaches what was asked for (whole days, at least one, never past the longest wait).
            // (Where Anki holds a wait up, to keep Hard under Good under Easy or not to shorten the wait it was on, it only falls later.)
            let wait = wait_days(&card);
            if card.step {
                continue;
            }
            let a_day_on = by_the_book::recall(w, wait as f64 + 1.0, f64::from(got.stability));
            prop_assert!(wait >= i64::from(cfg.maximum_interval) || a_day_on < f64::from(cfg.desired_retention) + 1e-4, "answer {}: due after {wait} days ({:?} from {at}), yet recall a day later is still {a_day_on}; stability {}", i + 1, card.due, got.stability);
            let held = i == 0 || *days == 0 || *g != Grade::Pass || {
                let before = State::replay(&events[..events.len() - 1], &s).cards["ch/D1"].clone();
                before.step || wait <= i64::from(before.interval) + 1 || wait <= wait_days(&after(&s, &events[..events.len() - 1], "ch/D1", Grade::Partial, at)) + 1
            };
            if !held && wait >= 2 && wait < i64::from(cfg.maximum_interval) {
                let on_the_day = by_the_book::recall(w, wait as f64, f64::from(got.stability));
                let a_day_on = by_the_book::recall(w, wait as f64 + 1.0, f64::from(got.stability));
                let a_day_before = by_the_book::recall(w, wait as f64 - 1.0, f64::from(got.stability));
                let asked = f64::from(cfg.desired_retention);
                prop_assert!(a_day_before > asked - 1e-4 && a_day_on < asked + 1e-4, "due after {wait} days: recall is {a_day_before} the day before, {on_the_day} on it, {a_day_on} after; asked for {asked}");
            }
        }
    }
}

/// Answers to one topic, all on one day, minutes apart.
fn one_day() -> impl Strategy<Value = Vec<(Grade, i64)>> {
    proptest::collection::vec((grade(), 1i64..20), 1..10)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Anki's rules for the four grades, after any history and through any run of answers on
    /// one day (one learning step and one relearning step, FSRS on):
    /// - Again always comes back within the sitting, after the step;
    /// - Hard on a topic being retried comes back after half as long again, still being retried;
    /// - Good or Easy on a topic being retried ends the retries: a day or more;
    /// - on a topic on a whole-day wait, Hard, Good and Easy each wait at least a day more than the one before,
    ///   and none less than the wait it was on unless the model itself made it shorter;
    /// - every answer moves the memory, counted as zero days on when it is the same study day.
    #[test]
    fn the_four_grades_do_what_ankis_do(steps in history(), today in one_day(), gap_days in 2i64..60, max in prop_oneof![Just(365u32), 2u32..3000]) {
        let cfg = Config { maximum_interval: max, ..Config::default() };
        let s = sched(&cfg);
        let w = &cfg.fsrs_parameters;
        let (mut events, last) = build(&steps);
        // Mid-way through a later study day, so the minutes that follow stay inside it.
        let mut at = day_begins(sched_day(last) + Duration::days(gap_days)) + Duration::hours(8);
        let key = KEYS[0];
        for (i, (g, gap)) in today.iter().enumerate() {
            at += Duration::minutes(*gap);
            let before = State::replay(&events, &s).cards[key].clone();
            let each: Vec<Card> = [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy].iter().map(|g| after(&s, &events, key, *g, at)).collect();
            let learning = before.step || before.memory.is_none();
            prop_assert!(is_retry(&each[0], at, again_secs(&before)), "Again: {:?}", each[0].due);
            if learning {
                // Learning steps of 1 and 10 minutes, one relearning step of 10: where it stands in them.
                let first = before.memory.is_none() || (!before.relearning && before.left >= 2);
                let hard = if before.relearning && before.memory.is_some() { 900 } else if first { 330 } else { 600 };
                prop_assert!(is_retry(&each[1], at, hard) && each[1].relearning == each[0].relearning, "Hard while retrying: {:?}", each[1].due);
                if first {
                    prop_assert!(is_retry(&each[2], at, 600) && each[2].left == 1 && !each[2].relearning, "Good on the first step: {:?}", each[2].due);
                } else {
                    prop_assert!(!each[2].step && wait_days(&each[2]) >= 1, "Good on the last step: {:?}", each[2].due);
                }
                prop_assert!(!each[3].step && wait_days(&each[3]) >= 1);
                // (Anki measures Easy against Good before rounding it, so here they can land on the same day.)
                prop_assert!(each[2].step || wait_days(&each[3]) >= wait_days(&each[2]), "Easy {} Good {}", wait_days(&each[3]), wait_days(&each[2]));
            } else {
                let d: Vec<i64> = each[1..].iter().map(wait_days).collect();
                prop_assert!(each[1..].iter().all(|c| !c.step));
                prop_assert!(d[0] >= 1 && (d[1] > d[0] || d[1] == i64::from(max)) && (d[2] > d[1] || d[2] == i64::from(max)), "Hard {} Good {} Easy {}", d[0], d[1], d[2]);
                for (c, n) in each[1..].iter().zip(&d) {
                    let asked = f64::from(c.memory.unwrap().stability);
                    // The wait the model alone would give is where recall falls to what is asked for.
                    let shrank = by_the_book::recall(w, f64::from(before.interval) - 0.5, asked) < f64::from(cfg.desired_retention) + 1e-4;
                    prop_assert!(*n >= i64::from(before.interval).min(i64::from(max)) || shrank, "was on {} days, now {n}", before.interval);
                }
            }
            for c in &each {
                prop_assert!(c.due.unwrap() > at && wait_days(c) <= i64::from(max));
                prop_assert!(c.step || (c.left == 0 && !c.relearning && c.step_secs == 0));
                prop_assert_eq!(c.reps, before.reps + 1);
            }
            // The answer given: the memory is the model's for zero days on, whatever the minutes.
            events.push(review(5_000 + i, at, key, *g));
            let now = State::replay(&events, &s).cards[key].clone();
            if let (Some(m), true) = (before.memory, i > 0) {
                let number = match g { Grade::Fail => 1, Grade::Partial => 2, Grade::Pass => 3, Grade::Easy => 4 };
                let (stability, difficulty) = by_the_book::next(w, (f64::from(m.stability), f64::from(m.difficulty)), number, 0.0);
                let got = now.memory.unwrap();
                prop_assert!((f64::from(got.stability) - stability).abs() <= 0.002f64.mul_add(stability, 0.002) && (f64::from(got.difficulty) - difficulty).abs() <= 0.01, "{g:?} the same day: {got:?} here, ({stability}, {difficulty}) by the formulas");
            }
        }
    }
}

/// A study day runs from four in the morning to four the next, as in Anki: a second answer
/// before then is the same day, one after it is a day on, and a wait in days ends when its day begins.
#[test]
fn the_day_turns_over_at_four_in_the_morning() {
    let s = sched(&Config { spread_intervals: false, ..Config::default() });
    let begins = day_begins(sched_day(t0()));
    let first = begins + Duration::hours(10);
    // (Easy, so it is past its learning steps at once.)
    let events = vec![added(0, "ch/D1"), review(1, first, "ch/D1", Grade::Easy)];
    let card = State::replay(&events, &s).cards["ch/D1"].clone();
    assert_eq!(card.due.unwrap(), day_begins(sched_day(first) + Duration::days(wait_days(&card))), "due from the start of its day");
    assert!(card.due.unwrap() - begins >= Duration::hours(23));
    let soon = after(&s, &events, "ch/D1", Grade::Pass, first + Duration::minutes(1));
    let late = after(&s, &events, "ch/D1", Grade::Pass, begins + Duration::hours(23) + Duration::minutes(59));
    let next_day = after(&s, &events, "ch/D1", Grade::Pass, begins + Duration::hours(24) + Duration::minutes(1));
    assert_eq!(soon.memory, late.memory, "one study day, however late");
    assert_ne!(late.memory, next_day.memory, "two minutes later it is the next day");
    // A miss five minutes before the day ends: the retry waits for the next day to begin.
    let missed = after(&s, &events, "ch/D1", Grade::Fail, begins + Duration::hours(23) + Duration::minutes(55));
    assert!(missed.step);
    assert_eq!(missed.due.unwrap(), day_begins(sched_day(first) + Duration::days(1)));
}

/// What the grade keys show for a topic never answered and one on a wait: Anki's with one ten-minute step.
#[test]
fn the_steps_are_ten_minutes_and_fifteen() {
    let s = sched(&Config::default());
    let mut events = vec![added(0, "ch/D1")];
    let at = day_begins(sched_day(t0())) + Duration::hours(8);
    let new = State::replay(&events, &s).cards["ch/D1"].clone();
    let keys = s.preview(&new, at);
    assert_eq!((keys[0].as_str(), keys[1].as_str(), keys[2].as_str()), ("1 min", "5 min", "10 min"));
    assert!(keys[3].contains("day"), "{keys:?}");
    // On the second step: Again goes back to the first, Hard repeats this one, Good ends the steps.
    events.push(review(1, at, "ch/D1", Grade::Pass));
    let second = State::replay(&events, &s).cards["ch/D1"].clone();
    assert!(second.step && second.left == 1);
    let keys = s.preview(&second, at + Duration::minutes(11));
    assert_eq!((keys[0].as_str(), keys[1].as_str()), ("1 min", "10 min"));
    assert!(keys[2].contains("day") && keys[3].contains("day"), "{keys:?}");
    events.push(review(2, at + Duration::minutes(11), "ch/D1", Grade::Pass));
    let known = State::replay(&events, &s).cards["ch/D1"].clone();
    assert!(!known.step);
    let keys = s.preview(&known, at + Duration::days(3));
    assert_eq!(keys[0], "10 min");
    assert!(keys[1..].iter().all(|k| k.contains("day") || k.contains("wk")), "{keys:?}");
    // Missed: one relearning step of ten minutes, where Hard is fifteen.
    events.push(review(3, at + Duration::days(3), "ch/D1", Grade::Fail));
    let missed = State::replay(&events, &s).cards["ch/D1"].clone();
    assert!(missed.step && missed.relearning);
    let keys = s.preview(&missed, at + Duration::days(3) + Duration::minutes(11));
    assert_eq!((keys[0].as_str(), keys[1].as_str()), ("10 min", "15 min"));
    assert!(keys[2].contains("day"), "{keys:?}");
}

/// Anki's own checks of its learning steps, with its numbers: Again, Hard and Good for a topic with so many steps left.
#[test]
fn the_steps_are_ankis_by_its_own_examples() {
    let delays = |steps: &[f32], left: u32| {
        let s = sched(&Config { learn_steps: steps.to_vec(), spread_intervals: false, ..Config::default() });
        // A topic brought to that step with Good answers.
        let mut events = vec![added(0, "ch/D1")];
        let at = day_begins(sched_day(t0())) + Duration::hours(8);
        for i in 0..steps.len() - left as usize {
            events.push(review(1 + i, at, "ch/D1", Grade::Pass));
        }
        let card = State::replay(&events, &s).cards["ch/D1"].clone();
        [Grade::Fail, Grade::Partial, Grade::Pass].map(|g| {
            let c = after(&s, &events, "ch/D1", g, at);
            c.step.then_some(c.step_secs)
        })
        .to_vec()
        .into_iter()
        .chain([Some(i64::from(card.left))])
        .collect::<Vec<_>>()
    };
    assert_eq!(delays(&[10.0], 1)[..3], [Some(600), Some(900), None]);
    assert_eq!(delays(&[1.0, 10.0], 2)[..3], [Some(60), Some(330), Some(600)]);
    assert_eq!(delays(&[1.0, 10.0], 1)[..3], [Some(60), Some(600), None]);
    assert_eq!(delays(&[1.0, 10.0, 100.0], 3)[..3], [Some(60), Some(330), Some(600)]);
    assert_eq!(delays(&[1.0, 10.0, 100.0], 2)[..3], [Some(60), Some(600), Some(6000)]);
    assert_eq!(delays(&[1.0, 10.0, 100.0], 1)[..3], [Some(60), Some(6000), None]);
}

/// Anki's own checks of its interval fuzz, with its numbers.
#[test]
fn the_spread_is_ankis_by_its_own_examples() {
    use crate::state::fuzz::{minimum_review_interval, with_review_fuzz};
    let three = |interval: f32, min: u32, max: u32| [0.0, 0.5, 0.99].map(|f| with_review_fuzz(Some(f), interval, min, max));
    assert_eq!(three(1.0, 1, 1000), [1, 1, 1]);
    assert_eq!(three(2.49, 1, 1000), [2, 2, 2]);
    assert_eq!(three(2.5, 1, 1000), [2, 3, 4]);
    assert_eq!(three(7.0, 1, 1000), [5, 7, 9]);
    assert_eq!(three(37.0, 1, 1000), [33, 37, 41]);
    assert_eq!(with_review_fuzz(None, 37.4, 1, 1000), 37);
    assert_eq!(with_review_fuzz(None, 2000.0, 1, 1000), 1000);
    assert_eq!(minimum_review_interval(2.726_948_3, 4, 36_500), 4);
    assert_eq!(minimum_review_interval(2.726_948_3, 5, 36_500), 0);
    assert_eq!(minimum_review_interval(4.591_988, 4, 36_500), 5);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]
    /// Spreading the waits never touches the memory, never passes the longest wait, and is
    /// the same on every replay. (The range itself is held to Anki's own examples above.)
    #[test]
    fn a_spread_wait_stays_in_its_range_around_the_exact_one(steps in proptest::collection::vec((grade(), 1i64..120), 1..10), k in 0usize..KEYS.len(), max in 1u32..800) {
        let exact = sched(&Config { spread_intervals: false, maximum_interval: max, ..Config::default() });
        let spread_out = sched(&Config { maximum_interval: max, ..Config::default() });
        let mut events = vec![added(0, KEYS[k])];
        let mut at = t0();
        for (i, (g, days)) in steps.iter().enumerate() {
            at += Duration::days(*days);
            events.push(review(1 + i, at, KEYS[k], *g));
        }
        let a = State::replay(&events, &exact).cards[KEYS[k]].clone();
        let b = State::replay(&events, &spread_out).cards[KEYS[k]].clone();
        prop_assert_eq!(a.memory, b.memory, "spreading the wait must not touch the memory");
        prop_assert_eq!(a.step, b.step);
        let again = State::replay(&events, &spread_out).cards[KEYS[k]].clone();
        prop_assert_eq!(b.due, again.due, "the same history gives the same day, every time");
        if a.step {
            prop_assert!(b.due.unwrap() >= a.due.unwrap() && b.due.unwrap() - a.due.unwrap() <= Duration::minutes(5));
        } else {
            let (wait_a, wait_b) = (wait_days(&a), wait_days(&b));
            prop_assert!(wait_b >= 1 && wait_b <= i64::from(max), "{wait_b} days with a longest wait of {max}");
            prop_assert!(wait_a >= 3 || (wait_a - wait_b).abs() <= 2, "a short wait of {wait_a} became {wait_b}");
        }
    }
}

/// Fifty topics first answered at the same moment do not all come back on one day, and their
/// waits average what FSRS asked for.
#[test]
fn topics_learned_together_are_spread_apart_and_keep_the_wait_on_average() {
    let exact = sched(&Config { spread_intervals: false, ..Config::default() });
    let spread_out = sched(&Config::default());
    let keys: Vec<String> = (0..50).map(|i| format!("ch/D{i}")).collect();
    let mut events: Vec<Envelope> = keys.iter().enumerate().map(|(i, k)| added(i, k)).collect();
    let (first, second) = (t0(), t0() + Duration::days(4));
    for (i, k) in keys.iter().enumerate() {
        events.push(review(1000 + i, first, k, Grade::Easy));
        events.push(review(2000 + i, second, k, Grade::Pass));
    }
    let wait = |s: &Scheduler| -> Vec<i64> {
        let state = State::replay(&events, s);
        keys.iter().map(|k| wait_days(&state.cards[k])).collect()
    };
    let (a, b) = (wait(&exact), wait(&spread_out));
    assert!(a.iter().all(|d| *d == a[0]) && a[0] >= 6, "the exact wait is the same for all: {a:?}");
    let days: std::collections::BTreeSet<i64> = b.iter().copied().collect();
    assert!(days.len() >= 3, "spread over too few days: {days:?}");
    let mean = b.iter().sum::<i64>() as f64 / b.len() as f64;
    assert!((mean - a[0] as f64).abs() <= 1.0, "the average wait moved from {} to {mean:.2}", a[0]);
    let busiest = days.iter().map(|d| b.iter().filter(|x| *x == d).count()).max().unwrap();
    assert!(busiest <= 30, "{busiest} of 50 on one day: {b:?}");
}

/// The grade keys show the wait each grade would give: answering on the same day gives exactly that.
#[test]
fn what_the_grade_keys_promise_is_what_the_grade_gives() {
    let s = sched(&Config::default());
    let mut events = vec![added(0, "ch/D1"), review(1, t0(), "ch/D1", Grade::Easy)];
    let shown_at = t0() + Duration::days(5) + Duration::minutes(3);
    let card = State::replay(&events, &s).cards["ch/D1"].clone();
    let promised = s.preview(&card, shown_at);
    for (i, g) in [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy].into_iter().enumerate() {
        // Pressed two minutes after the keys were drawn.
        let pressed = shown_at + Duration::minutes(2);
        events.push(review(2, pressed, "ch/D1", g));
        let after = State::replay(&events, &s).cards["ch/D1"].clone();
        events.pop();
        let given = if after.step { Duration::seconds(after.step_secs) } else { Duration::days(wait_days(&after)) };
        assert!(!after.step || is_retry(&after, pressed, given.num_seconds()));
        assert_eq!(crate::state::span_words(given), promised[i], "{g:?}");
    }
}

/// A follow-up is graded and kept with its topic. Missed, it is a miss on the topic, which
/// comes back as after any miss; any other grade leaves the topic's schedule alone, so a
/// follow-up never pushes a topic further out or carries it past a learning step.
#[test]
fn a_follow_up_moves_the_schedule_only_when_it_is_missed() {
    let s = sched(&Config::default());
    let at = day_begins(sched_day(t0())) + Duration::hours(8);
    let follow = |n: usize, at: DateTime<Utc>, g: Grade| env(n, at, Event::Review(Review { key: "ch/D1".into(), grade: Some(g), mode: "drill".into(), elaboration: true, ..Default::default() }));
    // On its second learning step, and later on a whole-day wait.
    let learning = vec![added(0, "ch/D1"), review(1, at, "ch/D1", Grade::Pass)];
    let mut known = learning.clone();
    known.push(review(2, at + Duration::minutes(11), "ch/D1", Grade::Pass));
    for events in [learning, known] {
        let before = State::replay(&events, &s).cards["ch/D1"].clone();
        let when = at + Duration::minutes(15);
        for g in [Grade::Partial, Grade::Pass, Grade::Easy] {
            let mut with = events.clone();
            with.push(follow(9, when, g));
            let after = State::replay(&with, &s).cards["ch/D1"].clone();
            assert_eq!((after.memory, after.due, after.step, after.left, after.reps), (before.memory, before.due, before.step, before.left, before.reps), "{g:?}");
            assert_eq!((after.history.len(), after.elaborations.len()), (before.history.len(), 1), "kept with the topic, apart from its own answers");
        }
        let mut with = events;
        with.push(follow(9, when, Grade::Fail));
        let after = State::replay(&with, &s).cards["ch/D1"].clone();
        assert!(after.step && is_retry(&after, when, again_secs(&before)), "a missed follow-up brings the topic back: {:?}", after.due);
        assert!(after.memory.unwrap().stability <= before.memory.unwrap().stability);
        assert_eq!((after.history.len(), after.elaborations.len()), (before.history.len(), 1));
    }
}

/// By hand only (`FORGE_ANKI_SAYS=<file> cargo test -p forge-core anki_itself -- --ignored`):
/// the scheduler held against Anki's own, answer by answer. The file is written by
/// `tools/anki_says.py`, which asks the `anki` library (Anki's scheduler, in a scratch
/// collection) what each of the four grades would do over random histories.
#[test]
#[ignore = "needs a file written by Anki's own library"]
fn the_schedule_is_ankis_by_anki_itself() {
    let Ok(path) = std::env::var("FORGE_ANKI_SAYS") else { panic!("FORGE_ANKI_SAYS is not set") };
    let said: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let grade = |g: u64| [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy][g as usize - 1];
    let (mut answers, mut wrong) = (0, Vec::new());
    for cfg in said["configs"].as_array().unwrap() {
        let config = Config {
            desired_retention: cfg["retention"].as_f64().unwrap() as f32,
            maximum_interval: cfg["maximum"].as_u64().unwrap() as u32,
            spread_intervals: false,
            ..Config::default()
        };
        let s = sched(&config);
        for (c, case) in cfg["cases"].as_array().unwrap().iter().enumerate() {
            let mut events = vec![added(0, "ch/D1")];
            let mut at = day_begins(sched_day(t0())) + Duration::hours(8);
            // Where Anki has the card: the whole-day wait it is on, and whether it is on a step.
            let (mut on_days, mut on_step) = (0u32, true);
            let max = config.maximum_interval;
            for (i, step) in case.as_array().unwrap().iter().enumerate() {
                let days = |g: u64| step["states"][g.to_string()]["days"].as_u64().unwrap_or(0) as u32;
                for g in 1..=4u64 {
                    answers += 1;
                    let anki = &step["states"][g.to_string()];
                    let ours = after(&s, &events, "ch/D1", grade(g), at);
                    let memory = ours.memory.unwrap();
                    let near = |a: f32, b: f64| (f64::from(a) - b).abs() <= 0.01 * b.max(1.0);
                    let mut bad = Vec::new();
                    if !near(memory.stability, anki["s"].as_f64().unwrap()) || !near(memory.difficulty, anki["d"].as_f64().unwrap()) {
                        bad.push(format!("memory {:.4}/{:.4}", memory.stability, memory.difficulty));
                    }
                    let kind = anki["kind"].as_str().unwrap();
                    // Anki's wait carries its own draw inside the range its rules allow, so what is
                    // held to account is the range: worked out here from the model's plain wait, the
                    // wait the card was on, and the waits Anki gave the grades below this one.
                    let plain = s.plain_interval(anki["s"].as_f64().unwrap() as f32);
                    let range = |interval: f32, least: u32| {
                        let (a, b) = (crate::state::fuzz::constrained_bounds(interval * 0.99, least, max), crate::state::fuzz::constrained_bounds(interval * 1.01, least, max));
                        (a.0.min(b.0), a.1.max(b.1))
                    };
                    let least = |interval: f32| crate::state::fuzz::minimum_review_interval(interval, on_days, max);
                    let allowed = match (on_step, g) {
                        (false, 2) => range(plain, least(plain).max(1)),
                        (false, 3) => range(plain, least(plain).max(days(2) + 1)),
                        (false, _) => range(plain, least(plain).max(days(3) + 1)),
                        // Leaving the steps: Easy stands a day past what Good would have got.
                        (true, 4) => {
                            let good = range(s.plain_interval(step["states"]["3"]["s"].as_f64().unwrap() as f32), 1);
                            (range(plain.round().max(1.0), good.0 + 1).0, range(plain.round().max(1.0), good.1 + 1).1)
                        }
                        (true, _) => range(plain.round().max(1.0), 1),
                    };
                    let inside = |d: u64| (u64::from(allowed.0)..=u64::from(allowed.1)).contains(&d);
                    if kind == "review" {
                        if ours.step {
                            bad.push(format!("on a step of {} s", ours.step_secs));
                        } else if !inside(anki["days"].as_u64().unwrap()) {
                            bad.push(format!("Anki's days outside the rule's {allowed:?} (plain {plain:.2}, was on {on_days})"));
                        } else if (g == 2 || (on_step && g < 4)) && !(allowed.0..=allowed.1).contains(&ours.interval) && on_days == State::replay(&events, &s).cards["ch/D1"].interval {
                            // Ours, where it stands on the same footing: the same wait before, and no
                            // grade below it whose draw in Anki it would have to share.
                            bad.push(format!("our {} days outside the rule's {allowed:?}", ours.interval));
                        }
                    } else {
                        if !ours.step || ours.relearning != (kind == "relearning") {
                            bad.push(format!("step {} relearning {} interval {}", ours.step, ours.relearning, ours.interval));
                        } else if ours.step_secs != anki["secs"].as_i64().unwrap() || u64::from(ours.left) != anki["left"].as_u64().unwrap() {
                            bad.push(format!("step of {} s, {} left", ours.step_secs, ours.left));
                        }
                        // The whole-day wait kept for after relearning: the model's own on a miss, untouched otherwise.
                        if kind == "relearning" && g == 1 {
                            let kept = anki["days"].as_u64().unwrap();
                            if (u64::from(ours.interval)).abs_diff(kept) > u64::from((plain * 0.99).round() as u32 != (plain * 1.01).round() as u32) {
                                bad.push(format!("{} days kept for after relearning", ours.interval));
                            }
                        } else if kind == "relearning" && anki["days"].as_u64().unwrap() != u64::from(on_days) {
                            bad.push(format!("Anki moved the kept wait from {on_days}"));
                        }
                    }
                    if !bad.is_empty() && wrong.len() < 25 {
                        wrong.push(format!("retention {} case {c} answer {i} grade {g}: {} · Anki {anki}", cfg["retention"], bad.join(", ")));
                    } else if !bad.is_empty() {
                        wrong.push(String::new());
                    }
                }
                let chosen = &step["states"][step["grade"].to_string()];
                on_step = chosen["kind"] != "review";
                if let Some(d) = chosen["days"].as_u64() {
                    on_days = d as u32;
                }
                events.push(review(i + 1, at, "ch/D1", grade(step["grade"].as_u64().unwrap())));
                let gap = step["gap"].as_i64().unwrap();
                at += if gap == 0 { Duration::seconds(1) } else { Duration::days(gap) };
            }
        }
    }
    assert!(answers > 1000, "too little to go on: {answers}");
    assert!(wrong.is_empty(), "{} of {answers} differ from Anki:\n{}", wrong.len(), wrong.iter().filter(|w| !w.is_empty()).cloned().collect::<Vec<_>>().join("\n"));
}
