//! Properties of the schedule that must hold for any review history, and the
//! values that define FSRS itself.
#![cfg(test)]

use chrono::{DateTime, Duration, TimeZone, Utc};
use proptest::prelude::*;

use crate::config::Config;
use crate::events::{Envelope, Event, Grade, Review};
use crate::state::{Card, Scheduler, State};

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
        prop_assert!(due <= now + Duration::days(i64::from(max)), "due {due} is past the longest wait of {max} days");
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
        prop_assert_eq!(missed.due.unwrap(), now + Duration::minutes(cfg.relearn_minutes));
        prop_assert!(missed.step);
        let before = State::replay(&events, &s).cards[KEYS[k]].clone();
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
        let cfg = Config { desired_retention: retention, maximum_interval: 36_500, ..Config::default() };
        let s = sched(&cfg);
        // Several good answers, so the wait is long enough for rounding to whole days not to matter.
        let mut events = vec![added(0, "ch/D1")];
        let mut at = t0();
        for n in 0..8 {
            events.push(review(10 + n, at, "ch/D1", Grade::Pass));
            let card = State::replay(&events, &s).cards["ch/D1"].clone();
            at = card.due.unwrap();
            if (at - card.last_review.unwrap()).num_days() >= 20 {
                break;
            }
        }
        let card = State::replay(&events, &s).cards["ch/D1"].clone();
        let days = (card.due.unwrap() - card.last_review.unwrap()).num_days();
        assert!(days >= 20, "interval {days} days is too short to test at {retention}");
        let at_due = s.recall(&card, card.due.unwrap()).unwrap();
        let a_day_early = s.recall(&card, card.due.unwrap() - Duration::days(1)).unwrap();
        let a_day_late = s.recall(&card, card.due.unwrap() + Duration::days(1)).unwrap();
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

    /// Stability and difficulty after an answer `days` (one or more) after the last.
    pub fn next(w: &[f32], (s, d): (f64, f64), g: usize, days: f64) -> (f64, f64) {
        let par = |i: usize| f64::from(w[i]);
        let kept = recall(w, days, s);
        let stability = if g == 1 {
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
    fn the_schedule_is_fsrs_6_by_its_formulas(steps in proptest::collection::vec((grade(), 1i64..200), 1..14), later in 0i64..400) {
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
                    at += Duration::days(*days);
                    by_the_book::next(w, memory, number(*g), *days as f64)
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
            let wait = (card.due.unwrap() - at).num_days();
            if wait >= 2 && wait < i64::from(cfg.maximum_interval) {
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
    proptest::collection::vec((grade(), 1i64..20), 1..12)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// One day moves a topic's schedule once. Going round a chapter again and again,
    /// pressing Easy each time, does not push it weeks away; missing it five times in a
    /// row does not bury it deeper than missing it once. After any history, whatever is
    /// then answered on one day:
    /// - once it has been right that day, more right answers change nothing;
    /// - while it is missed, more misses change nothing but the minutes until the retry;
    /// - a miss after it was right is a lapse and brings it back the same sitting;
    /// - the day ends no further away than its best single answer would have put it.
    #[test]
    fn one_day_moves_the_schedule_once(steps in history(), today in one_day(), gap_days in 2i64..60) {
        let s = sched(&Config::default());
        let (mut events, last) = build(&steps);
        // Noon of a later day, so the minutes that follow stay inside one day anywhere on Earth.
        let noon = (last + Duration::days(gap_days)).date_naive().and_hms_opt(12, 0, 0).unwrap().and_utc();
        let key = KEYS[0];
        let mut at = noon;
        let mut before = State::replay(&events, &s).cards[key].clone();
        let mut furthest: Option<DateTime<Utc>> = None;
        for g in [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy] {
            let alone = after(&s, &events, key, g, noon + Duration::minutes(1)).due.unwrap();
            furthest = Some(furthest.map_or(alone, |f| f.max(alone)));
        }
        for (i, (g, gap)) in today.iter().enumerate() {
            at += Duration::minutes(*gap);
            events.push(review(5_000 + i, at, key, *g));
            let now = State::replay(&events, &s).cards[key].clone();
            let right = matches!(g, Grade::Pass | Grade::Easy);
            if i > 0 {
                if !before.step && before.clean_today(at) && *g != Grade::Fail {
                    prop_assert!(now.memory == before.memory && now.due == before.due && !now.step, "right already today, and {g:?} moved it: {:?} -> {:?}", before.due, now.due);
                }
                if before.step && !right {
                    prop_assert!(now.memory == before.memory && now.step, "missed already today, and {g:?} changed what is remembered");
                }
                if !before.step && *g == Grade::Fail {
                    prop_assert!(now.step, "a miss after it was right must come back the same sitting");
                }
            }
            if now.step {
                prop_assert!(now.due.unwrap() - at <= Duration::minutes(30), "a retry is minutes away");
            } else {
                prop_assert!(now.due.unwrap() >= noon + Duration::hours(23), "anything else waits till another day");
            }
            let m = now.memory.unwrap();
            prop_assert!(m.stability.is_finite() && m.stability > 0.0 && (1.0..=10.0).contains(&m.difficulty), "{m:?}");
            before = now;
        }
        // However the day went, it ends no further out than one best answer would have put it (a day's grace for the hour).
        prop_assert!(before.due.unwrap() <= furthest.unwrap() + Duration::days(1), "the day pushed it to {:?}, past {:?}", before.due, furthest);
    }
}

#[test]
fn easy_again_and_again_on_one_day_is_one_easy() {
    let s = sched(&Config::default());
    let mut events = vec![added(0, "ch/D1")];
    events.push(review(10, t0(), "ch/D1", Grade::Easy));
    let once = State::replay(&events, &s).cards["ch/D1"].clone();
    for i in 1..8 {
        events.push(review(10 + i, t0() + Duration::minutes(3 * i as i64), "ch/D1", Grade::Easy));
    }
    let many = State::replay(&events, &s).cards["ch/D1"].clone();
    assert_eq!((many.memory, many.due), (once.memory, once.due));
    assert_eq!(many.history.len(), 8, "every answer is still on record");
}

#[test]
fn missing_it_again_and_again_on_one_day_is_one_miss() {
    let s = sched(&Config::default());
    let mut events = vec![added(0, "ch/D1"), review(1, t0() - Duration::days(9), "ch/D1", Grade::Pass)];
    events.push(review(10, t0(), "ch/D1", Grade::Fail));
    let once = State::replay(&events, &s).cards["ch/D1"].clone();
    for i in 1..6 {
        events.push(review(10 + i, t0() + Duration::minutes(11 * i as i64), "ch/D1", Grade::Fail));
    }
    let many = State::replay(&events, &s).cards["ch/D1"].clone();
    assert_eq!(many.memory, once.memory, "the same forgetting, not five of them");
    assert!(many.step && many.due.unwrap() > once.due.unwrap(), "the retry is counted from the last miss");
    // Got at last: it leaves the retries and waits till tomorrow.
    events.push(review(99, t0() + Duration::minutes(80), "ch/D1", Grade::Pass));
    let got = State::replay(&events, &s).cards["ch/D1"].clone();
    assert!(!got.step && got.due.unwrap() - t0() >= Duration::hours(23));
    assert!(got.memory.unwrap().stability >= once.memory.unwrap().stability);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]
    /// Longer waits are spread a few days either way, by the range Anki uses, around the exact
    /// FSRS wait: never outside it, never past the longest wait, never touching the memory,
    /// and the same on every replay. Waits under two and a half days are exact.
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
        let (wait_a, wait_b) = ((a.due.unwrap() - at).num_days(), (b.due.unwrap() - at).num_days());
        if a.step {
            prop_assert_eq!(a.due, b.due);
        } else if wait_a < 3 || i64::from(max) < 3 {
            prop_assert!((wait_a - wait_b).abs() <= 1 && wait_b >= 1, "a short wait of {wait_a} became {wait_b}");
        } else {
            // Anki's range for a wait of this length, a day of slack for the rounding of the exact wait.
            let d = wait_a as f64;
            let delta = 0.05f64.mul_add((d - 20.0).max(0.0), 0.1f64.mul_add((d.min(20.0) - 7.0).max(0.0), 0.15f64.mul_add((d.min(7.0) - 2.5).max(0.0), 1.0)));
            prop_assert!((wait_b as f64 - d).abs() <= delta + 1.0, "exact {wait_a} days, spread to {wait_b}, allowed ±{delta:.1}");
            prop_assert!(wait_b >= 2 && wait_b <= i64::from(max), "{wait_b} days with a longest wait of {max}");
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
        keys.iter().map(|k| (state.cards[k].due.unwrap() - second).num_days()).collect()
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
        assert_eq!(crate::state::span_words(after.due.unwrap() - pressed), promised[i], "{g:?}");
    }
}
