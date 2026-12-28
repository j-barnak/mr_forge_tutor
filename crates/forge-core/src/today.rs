//! The daily tracker: what is due, and the numbers that say whether study is
//! working. Everything is computed from the raw event log.
//!
//! Deliberately absent: total cards, total reviews, points, longest streak.
//! None predicts retention, and each rewards volume over recall.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};

use crate::events::{Envelope, Event, Review};
use crate::state::{local_date, MasteryRule, Scheduler, State};

#[derive(Clone, Debug, PartialEq)]
pub struct DueItem {
    pub key: String,
    pub chapter: String,
    pub item: String,
    pub recall: Option<f32>,
    /// Whole days past due; 0 for due today.
    pub overdue_days: i64,
    /// Missed earlier this session and back on its short step.
    pub relearning: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tracker {
    /// Due now, most forgotten first.
    pub due: Vec<DueItem>,
    /// Topics never asked yet.
    pub new_cards: usize,
    pub overdue_week: usize,
    pub est_minutes: u32,
    /// Graded recall attempts today.
    pub recalls_today: usize,
    pub passes_today: usize,
    pub elaborations_today: usize,
    pub minutes_today: u32,
    /// Pass rate on first-of-day unaided reviews after a gap of a day or more,
    /// last 30 days, with the number of such reviews. Shown beside the target.
    pub true_retention: Option<f32>,
    pub retention_sample: usize,
    pub desired_retention: f32,
    /// Share of passed recalls in the last 7 days that got an elaboration answer.
    pub elaboration_rate: Option<f32>,
    /// Elaborations in the last 7 days by form (why, example, contrast, predict).
    pub elaboration_forms: BTreeMap<String, usize>,
    /// Mean stated confidence minus actual pass rate, in points, over the last
    /// 50 rated answers. Positive means overconfident.
    pub calibration_gap: Option<f32>,
    /// Misses this week given with confidence of 75 or more.
    pub confident_errors: usize,
    /// Share of consecutive questions in the last 7 days that changed chapter.
    pub interleave_mix: Option<f32>,
    pub unaided_share: Option<f32>,
    pub days_this_week: u32,
    pub week_target: u32,
    /// Recall attempts per day for the last 12 weeks, oldest first.
    pub grid: Vec<(NaiveDate, u32)>,
    /// Topics with 0, 1, 2, and 3 or more unaided pass-days.
    pub pass_day_spread: [usize; 4],
    pub mastered: usize,
    pub topics: usize,
    /// Topics missed 4 or more times: rewrite or split them.
    pub leeches: Vec<(String, String, usize)>,
    /// Passes graded by the learner in the last 30 days (coding), shown apart.
    pub self_reported_passes: usize,
}

fn median(mut v: Vec<u32>) -> Option<u32> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(v[v.len() / 2])
}

pub fn compute(events: &[Envelope], state: &State, sched: &Scheduler, rule: MasteryRule, now: DateTime<Utc>) -> Tracker {
    let today = local_date(now);
    let mut t = Tracker { desired_retention: sched.retention, week_target: 5, ..Default::default() };

    // What is due, counting credit from linked topics.
    let graph = crate::method::Graph::build(state);
    for card in state.live_cards().filter(|c| c.kind == "drill") {
        t.topics += 1;
        if card.is_new() {
            t.new_cards += 1;
        }
        let bucket = card.pass_days().min(3);
        t.pass_day_spread[bucket] += 1;
        if card.spaced(rule) {
            t.mastered += 1;
        }
        if card.lapses() >= 4 {
            t.leeches.push((card.key.clone(), card.item.clone(), card.lapses()));
        }
        if graph.is_due(state, card, now) {
            let overdue = card.due.map_or(0, |d| (today - local_date(d)).num_days().max(0));
            if overdue > 7 {
                t.overdue_week += 1;
            }
            t.due.push(DueItem {
                key: card.key.clone(),
                chapter: card.chapter.clone(),
                item: card.item.clone(),
                recall: sched.recall(card, now),
                overdue_days: overdue,
                relearning: card.step,
            });
        }
    }
    t.due.sort_by(|a, b| {
        b.relearning.cmp(&a.relearning).then(a.recall.unwrap_or(0.0).total_cmp(&b.recall.unwrap_or(0.0)))
    });
    t.leeches.sort_by_key(|l| std::cmp::Reverse(l.2));

    // Walk the log once.
    // A grade that was taken back is not a review that happened.
    let taken_back = crate::events::taken_back(events);
    let reviews: Vec<(&Envelope, &Review)> = events
        .iter()
        .filter(|e| !taken_back.contains(e.id.as_str()))
        .filter_map(|e| match &e.event {
            Event::Review(r) if r.grade.is_some() => Some((e, r)),
            _ => None,
        })
        .collect();
    let since = |days: i64| today - Duration::days(days);
    let mut per_day: BTreeMap<NaiveDate, u32> = BTreeMap::new();
    let mut last_on_card: BTreeMap<&str, NaiveDate> = BTreeMap::new();
    let mut seen_today: BTreeSet<(&str, NaiveDate)> = BTreeSet::new();
    let (mut ret_n, mut ret_pass) = (0usize, 0usize);
    let (mut passed_7d, mut elaborated_7d) = (0usize, 0usize);
    let (mut pairs, mut switches) = (0usize, 0usize);
    let (mut passes_30d, mut unaided_30d) = (0usize, 0usize);
    let mut prev_chapter: Option<&str> = None;
    let mut rated: Vec<(u8, bool)> = Vec::new();
    let mut seconds: Vec<u32> = Vec::new();

    for (env, r) in &reviews {
        let day = local_date(env.at);
        let grade = r.grade.expect("filtered");
        let key = r.key.as_str();
        if r.elaboration {
            if day == today {
                t.elaborations_today += 1;
            }
            if day > since(7) {
                elaborated_7d += 1;
                *t.elaboration_forms.entry(r.form.clone().unwrap_or_else(|| "other".into())).or_default() += 1;
            }
            continue;
        }
        *per_day.entry(day).or_default() += 1;
        if day == today {
            t.recalls_today += 1;
            t.passes_today += usize::from(grade.is_pass());
        }
        // True retention: the first answer of the day on a card last seen on an earlier day.
        let first_today = seen_today.insert((key, day));
        if let Some(prev) = last_on_card.get(key) {
            if first_today && *prev < day && day > since(30) && !r.aided && !r.self_reported && !r.imported {
                ret_n += 1;
                ret_pass += usize::from(grade.is_pass());
            }
        }
        last_on_card.insert(key, day);
        if day > since(7) && !r.imported {
            passed_7d += usize::from(grade.is_pass());
            let chapter = crate::state::split_key(key).0;
            if let Some(prev) = prev_chapter {
                pairs += 1;
                switches += usize::from(prev != chapter);
            }
            prev_chapter = Some(chapter);
            if grade == crate::events::Grade::Fail && r.confidence.is_some_and(|c| c >= 75) {
                t.confident_errors += 1;
            }
        }
        if day > since(30) && grade.is_pass() && !r.imported {
            passes_30d += 1;
            unaided_30d += usize::from(!r.aided);
            t.self_reported_passes += usize::from(r.self_reported);
        }
        if let Some(c) = r.confidence {
            rated.push((c, grade.is_pass()));
        }
        if let Some(s) = r.seconds.filter(|s| (5..3600).contains(s)) {
            seconds.push(s);
        }
    }

    // Wait for a meaningful sample before showing a rate.
    t.retention_sample = ret_n;
    t.true_retention = (ret_n >= 30).then_some(ret_pass as f32 / ret_n as f32);
    t.elaboration_rate = (passed_7d > 0).then(|| (elaborated_7d as f32 / passed_7d as f32).min(1.0));
    t.interleave_mix = (pairs >= 5).then_some(switches as f32 / pairs as f32);
    t.unaided_share = (passes_30d > 0).then_some(unaided_30d as f32 / passes_30d as f32);
    let recent: Vec<&(u8, bool)> = rated.iter().rev().take(50).collect();
    if recent.len() >= 10 {
        let conf = recent.iter().map(|(c, _)| f32::from(*c)).sum::<f32>() / recent.len() as f32;
        let acc = recent.iter().filter(|(_, p)| *p).count() as f32 / recent.len() as f32 * 100.0;
        t.calibration_gap = Some(conf - acc);
    }

    let per_answer = median(seconds.into_iter().rev().take(100).collect()).unwrap_or(150);
    t.est_minutes = ((t.due.len() as u32 * per_answer) as f32 / 60.0).ceil() as u32;
    t.minutes_today = events
        .iter()
        .filter(|e| local_date(e.at) == today)
        .filter_map(|e| match &e.event {
            Event::Time { seconds, .. } => Some(*seconds),
            _ => None,
        })
        .sum::<u32>()
        / 60;

    // Regularity: days with at least one graded recall. No streak, so no "streak lost".
    let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    t.days_this_week = per_day.range(monday..=today).count() as u32;
    let grid_start = monday - Duration::weeks(11);
    let mut day = grid_start;
    while day <= today {
        t.grid.push((day, per_day.get(&day).copied().unwrap_or(0)));
        day += Duration::days(1);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::events::{Grade, Log};

    #[test]
    fn computes_due_retention_elaboration_and_regularity() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let now = Utc::now();
        for i in 1..=40 {
            let chapter = if i % 2 == 0 { "a" } else { "b" };
            log.append_at(
                Event::CardAdded { key: format!("{chapter}/D{i}"), kind: "drill".into(), item: format!("q{i}"), tags: vec![], source: None },
                now - Duration::days(60),
            )
            .unwrap();
        }
        let mut add = |key: &str, grade: Grade, at: DateTime<Utc>, f: &dyn Fn(&mut Review)| {
            let mut r = Review { key: key.into(), grade: Some(grade), mode: "drill".into(), ..Default::default() };
            f(&mut r);
            log.append_at(Event::Review(r), at).unwrap();
        };
        // Day -10: every card passed once. Day -2: seen again, 4 of 5 pass (32 of 40).
        for i in 1..=40 {
            let key = format!("{}/D{i}", if i % 2 == 0 { "a" } else { "b" });
            add(&key, Grade::Pass, now - Duration::days(10), &|_| {});
            let g = if i % 5 == 0 { Grade::Fail } else { Grade::Pass };
            add(&key, g, now - Duration::days(2) + Duration::seconds(i), &|r| {
                r.confidence = Some(80);
                r.seconds = Some(60);
            });
        }
        // Today: one recall and its elaboration.
        add("a/D2", Grade::Pass, now, &|_| {});
        add("a/D2", Grade::Pass, now, &|r| {
            r.elaboration = true;
            r.form = Some("why".into());
        });

        let state = State::replay(&log.events, &sched);
        let t = compute(&log.events, &state, &sched, MasteryRule::default(), now);
        assert_eq!(t.topics, 40);
        assert_eq!(t.new_cards, 0);
        assert_eq!((t.recalls_today, t.passes_today, t.elaborations_today), (1, 1, 1));
        // 40 spaced reviews two days ago plus one today: 33 of 41 passed.
        assert_eq!(t.retention_sample, 41);
        assert!((t.true_retention.unwrap() - 33.0 / 41.0).abs() < 0.001);
        assert_eq!(t.elaboration_forms.get("why"), Some(&1));
        assert!(t.elaboration_rate.unwrap() > 0.0);
        // Chapters alternate a/b on every question.
        assert!(t.interleave_mix.unwrap() > 0.9);
        // Confidence 80 against 80% accuracy: well calibrated.
        assert!(t.calibration_gap.unwrap().abs() < 1.0);
        assert_eq!(t.confident_errors, 8);
        // The 8 missed cards are past their 10-minute step, so they are due.
        assert!(t.due.len() >= 8 && t.due[0].relearning);
        assert_eq!(t.est_minutes as usize, t.due.len());
        assert_eq!(t.pass_day_spread[2] + t.pass_day_spread[3], 32);
        assert_eq!(t.mastered, 32);
        assert_eq!(t.grid.len() % 7, (now.with_timezone(&chrono::Local).weekday().num_days_from_monday() as usize + 1) % 7);
        assert!(t.days_this_week >= 1);
        assert_eq!(t.grid.last().unwrap().1, 1);
    }

    #[test]
    fn a_grade_taken_back_is_not_counted_as_a_review() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let now = Utc::now();
        log.append_at(Event::CardAdded { key: "a/D1".into(), kind: "drill".into(), item: "q".into(), tags: vec![], source: None }, now - Duration::days(9)).unwrap();
        let review = |grade| Event::Review(Review { key: "a/D1".into(), grade: Some(grade), mode: "drill".into(), ..Default::default() });
        // A slip of the finger: a miss, taken back, then the grade that was meant.
        let slip = log.append_at(review(Grade::Fail), now - Duration::seconds(30)).unwrap().id;
        log.append_at(Event::Review(Review { key: "a/D1".into(), mode: "drill".into(), amends: Some(slip), ..Default::default() }), now - Duration::seconds(20)).unwrap();
        log.append_at(review(Grade::Pass), now - Duration::seconds(10)).unwrap();
        let state = State::replay(&log.events, &sched);
        let t = compute(&log.events, &state, &sched, MasteryRule::default(), now);
        assert_eq!((t.recalls_today, t.passes_today), (1, 1), "one answer, graded once in the end");
        assert_eq!(state.cards["a/D1"].history.len(), 1);
        assert!(t.due.is_empty(), "a good answer is not due again today");
        assert_eq!(t.leeches.len(), 0);
    }

    #[test]
    fn small_samples_show_no_rate() {
        let sched = Scheduler::new(&Config::default()).unwrap();
        let t = compute(&[], &State::default(), &sched, MasteryRule::default(), Utc::now());
        assert_eq!(t.true_retention, None);
        assert_eq!(t.calibration_gap, None);
        assert_eq!(t.interleave_mix, None);
        assert_eq!(t.due.len(), 0);
    }
}
