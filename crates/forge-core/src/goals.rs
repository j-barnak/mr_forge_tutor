//! Drill goals (GOALS.md) and the mastery view over every goal.
//!
//! A drill goal is a free-text outcome plus the cards that prove it. It is
//! mastered only when every card has been passed on two or more different days
//! and is clean today. The learner owns the file; the app appends new goals and
//! never rewrites existing blocks.

use std::fmt::Write as _;
use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate, Utc};
use regex::Regex;

use crate::state::{local_date, Card, Mastery, MasteryRule, Scheduler, State};

static GOAL_HEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^##\s+Goal\s+(\S+)\s*(?:[·:\-—]\s*(.*?))?\s*$").unwrap());
static CARD_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*[-*]\s+([\w.\-]+/[A-Za-z]+\d+)\b").unwrap());

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DrillGoal {
    pub id: String,
    pub title: String,
    pub outcome: String,
    /// Tag or chapter that pools cards without listing them one by one.
    pub scope: Option<String>,
    pub cards: Vec<String>,
    /// 1-based line of the heading.
    pub line: usize,
}

pub fn parse(text: &str) -> Vec<DrillGoal> {
    let mut goals: Vec<DrillGoal> = Vec::new();
    let mut in_comment = false;
    for (i, line) in text.lines().enumerate() {
        if line.contains("<!--") {
            in_comment = true;
        }
        if in_comment {
            if line.contains("-->") {
                in_comment = false;
            }
            continue;
        }
        if let Some(c) = GOAL_HEAD.captures(line) {
            let title = c.get(2).map_or("", |m| m.as_str());
            let title = title.split(" — status").next().unwrap_or(title).trim();
            goals.push(DrillGoal { id: c[1].to_string(), title: title.to_string(), line: i + 1, ..Default::default() });
            continue;
        }
        if line.starts_with("## ") || line.starts_with("# ") {
            // Any other heading ends the goal block.
            if let Some(g) = goals.last_mut() {
                if g.line != 0 && !line.starts_with("## Goal") {
                    goals.push(DrillGoal::default()); // sentinel: lines below belong to no goal
                }
            }
            continue;
        }
        let Some(goal) = goals.last_mut().filter(|g| !g.id.is_empty()) else { continue };
        if let Some(rest) = line.strip_prefix("Outcome:") {
            goal.outcome = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("Scope:").or_else(|| line.strip_prefix("Scope hint:")) {
            let rest = rest.trim();
            goal.scope = (!rest.is_empty()).then(|| rest.to_string());
        } else if let Some(c) = CARD_LINE.captures(line) {
            goal.cards.push(c[1].to_string());
        }
    }
    goals.retain(|g| !g.id.is_empty());
    goals
}

/// Markdown block for a new goal, to append to GOALS.md.
pub fn render_block(id: &str, title: &str, outcome: &str, scope: Option<&str>, cards: &[&Card], today: NaiveDate) -> String {
    let mut s = format!("\n## Goal {id} · {title}\nOutcome: {outcome}\nDeclared: {today}\n");
    if let Some(scope) = scope {
        let _ = writeln!(s, "Scope: {scope}");
    }
    s.push_str("Cards:\n");
    for c in cards {
        let _ = writeln!(s, "- {}  \"{}\"", c.key, c.item.replace('"', "'"));
    }
    s
}

/// GOALS text with one goal's block removed. `None` if there is no such goal.
pub fn remove_block(text: &str, id: &str) -> Option<String> {
    let goal = parse(text).into_iter().find(|g| g.id.eq_ignore_ascii_case(id))?;
    let lines: Vec<&str> = text.lines().collect();
    let start = goal.line - 1;
    let end = lines.iter().enumerate().skip(start + 1).find(|(_, l)| l.starts_with("## ")).map_or(lines.len(), |(i, _)| i);
    let mut out: Vec<&str> = lines[..start].to_vec();
    out.extend(&lines[end..]);
    Some(out.join("\n").trim_end().to_string() + "\n")
}

pub fn next_goal_id(goals: &[DrillGoal]) -> String {
    let max = goals.iter().filter_map(|g| g.id.strip_prefix('g')?.parse::<u32>().ok()).max().unwrap_or(0);
    format!("g{}", max + 1)
}

/// Progress of one card toward a goal.
// Four separate facts about a card, each shown on its own.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq)]
pub struct CardProgress {
    pub key: String,
    pub item: String,
    pub exists: bool,
    pub last_grade: Option<crate::events::Grade>,
    pub pass_days: usize,
    pub clean_today: bool,
    pub recall: Option<f32>,
    pub due: Option<DateTime<Utc>>,
    pub mastery: Mastery,
    pub self_reported: bool,
    /// Passed on two different days (the spaced half of mastery).
    pub spaced: bool,
    /// What still stands between this card and mastery, in plain words.
    pub blocker: Option<String>,
}

pub fn card_progress(card: &Card, sched: &Scheduler, rule: MasteryRule, now: DateTime<Utc>) -> CardProgress {
    let pass_days = card.pass_days();
    let clean = card.clean_today(now);
    let spaced = card.spaced(rule);
    let blocker = if card.is_new() {
        Some("never asked".to_string())
    } else if card.last_grade().is_some_and(|g| !g.is_pass()) {
        Some("last answer missed; needs a pass".to_string())
    } else if pass_days < rule.pass_days {
        let left = rule.pass_days - pass_days;
        Some(format!("needs a pass on {left} more day{}", if left == 1 { "" } else { "s" }))
    } else if card.pass_span_days() < rule.span_days {
        Some(format!("passes must span {} days; {} so far", rule.span_days, card.pass_span_days()))
    } else {
        None
    };
    CardProgress {
        key: card.key.clone(),
        item: card.item.clone(),
        exists: true,
        last_grade: card.last_grade(),
        pass_days,
        clean_today: clean,
        recall: sched.recall(card, now),
        due: card.due,
        mastery: card.mastery(rule),
        self_reported: card.self_reported(),
        spaced,
        blocker,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoalKind {
    /// From GOALS.md: proven by drilling its cards.
    Drill,
    /// A `## Goals` bullet of a chapter: demonstrated by doing, self-reported.
    Outcome { chapter: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct GoalStatus {
    pub id: String,
    pub title: String,
    pub outcome: String,
    pub kind: GoalKind,
    pub cards: Vec<CardProgress>,
    pub mastered: bool,
    pub mastered_on: Option<NaiveDate>,
    /// Every card passed today; what is left is a pass on a later day.
    pub clean_today: bool,
    pub self_reported: bool,
}

impl GoalStatus {
    pub fn spaced_count(&self) -> usize {
        self.cards.iter().filter(|c| c.spaced).count()
    }
    pub fn clean_count(&self) -> usize {
        self.cards.iter().filter(|c| c.clean_today).count()
    }
}

/// Card keys a goal draws on: its listed cards plus everything its scope pools.
pub fn goal_keys(goal: &DrillGoal, state: &State) -> Vec<String> {
    let mut keys = goal.cards.clone();
    if let Some(scope) = &goal.scope {
        // A scope may name several chapters or tags: `ostep-36 + ostep-37`, `os::io, crypto`.
        let parts: Vec<&str> = scope.split(['+', ',']).map(str::trim).filter(|p| !p.is_empty()).collect();
        for c in state.live_cards().filter(|c| c.kind == "drill") {
            let hit = parts.iter().any(|p| c.chapter == *p || crate::state::tag_matches(&c.tags, p));
            if hit && !keys.contains(&c.key) {
                keys.push(c.key.clone());
            }
        }
    }
    keys
}

pub fn drill_goal_status(goal: &DrillGoal, state: &State, sched: &Scheduler, rule: MasteryRule, now: DateTime<Utc>) -> GoalStatus {
    let cards: Vec<CardProgress> = goal_keys(goal, state)
        .iter()
        .map(|key| {
            state.cards.get(key).map_or_else(
                || CardProgress {
                    key: key.clone(),
                    item: "(no such card)".to_string(),
                    exists: false,
                    last_grade: None,
                    pass_days: 0,
                    clean_today: false,
                    recall: None,
                    due: None,
                    mastery: Mastery::New,
                    self_reported: false,
                    spaced: false,
                    blocker: Some("card not found; check the key in GOALS.md".to_string()),
                },
                |card| card_progress(card, sched, rule, now),
            )
        })
        .collect();
    let all_spaced = !cards.is_empty() && cards.iter().all(|c| c.spaced);
    let clean_today = !cards.is_empty() && cards.iter().all(|c| c.clean_today);
    // Once recorded, a goal stays mastered unless a card is missed again.
    let recorded = state.goals_mastered.get(&goal.id).copied();
    let mastered = all_spaced && (clean_today || recorded.is_some());
    GoalStatus {
        id: goal.id.clone(),
        title: if goal.title.is_empty() { goal.outcome.clone() } else { goal.title.clone() },
        outcome: goal.outcome.clone(),
        kind: GoalKind::Drill,
        self_reported: cards.iter().any(|c| c.self_reported),
        mastered,
        mastered_on: if mastered { Some(local_date(recorded.unwrap_or(now))) } else { None },
        clean_today,
        cards,
    }
}

/// Every chapter `## Goals` bullet as a goal: mastered when it has been
/// demonstrated (self-reported pass) on two different days.
pub fn outcome_statuses(state: &State, sched: &Scheduler, rule: MasteryRule, now: DateTime<Utc>) -> Vec<GoalStatus> {
    state
        .live_cards()
        .filter(|c| c.kind == "outcome")
        .map(|card| {
            let p = card_progress(card, sched, rule, now);
            let mastered = p.spaced;
            let mastered_on = mastered
                .then(|| {
                    let mut days: Vec<NaiveDate> =
                        card.history.iter().filter(|h| h.grade.is_pass()).map(|h| local_date(h.at)).collect();
                    days.dedup();
                    days.last().copied()
                })
                .flatten();
            GoalStatus {
                id: card.key.clone(),
                title: card.item.clone(),
                outcome: card.item.clone(),
                kind: GoalKind::Outcome { chapter: card.chapter.clone() },
                mastered,
                mastered_on,
                clean_today: p.clean_today,
                self_reported: true,
                cards: vec![p],
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_one_goal_and_keeps_the_rest() {
        let text = "# Drill goals\n\n## Goal g1 · one\nOutcome: a\nCards:\n- x/D1\n\n## Goal g2 · two\nScope: os\n";
        let left = remove_block(text, "g1").unwrap();
        assert_eq!(parse(&left).iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), vec!["g2"]);
        assert!(!left.contains("x/D1"));
        assert_eq!(remove_block(text, "g9"), None);
        assert_eq!(parse(&remove_block(text, "g2").unwrap()).len(), 1);
    }
    use crate::config::Config;
    use crate::events::{Event, Grade, Log, Review};
    use chrono::Duration;

    const FILE: &str = "# Drill goals\n\n<!-- format:\n## Goal g9 · example\n- x/D1\n-->\n\n## Goal g2 · Block cipher modes — status: active\nOutcome: I can explain every mode from memory\nDeclared: 2026-11-01\nScope hint:\nCards:\n- crypto/D1  \"What is ECB?\"   [pass-days 1]\n- crypto/D2  \"Why is CTR a stream?\"\n\n## Goal g1 · Linux IO\nOutcome: I can trace a read() end to end\nScope: os::io\nCards:\n";

    #[test]
    fn parses_goals_and_skips_the_commented_example() {
        let goals = parse(FILE);
        assert_eq!(goals.len(), 2);
        assert_eq!(goals[0].id, "g2");
        assert_eq!(goals[0].title, "Block cipher modes");
        assert_eq!(goals[0].cards, vec!["crypto/D1", "crypto/D2"]);
        assert_eq!(goals[0].scope, None);
        assert_eq!(goals[1].scope.as_deref(), Some("os::io"));
        assert_eq!(next_goal_id(&goals), "g3");
    }

    #[test]
    fn mastery_needs_two_days_and_a_clean_today() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = Log::open(dir.path(), "t").unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let now = Utc::now();
        for k in ["crypto/D1", "crypto/D2"] {
            log.append_at(
                Event::CardAdded { key: k.into(), kind: "drill".into(), item: k.into(), tags: vec![], source: None },
                now - Duration::days(9),
            )
            .unwrap();
        }
        let pass = |log: &mut Log, k: &str, g: Grade, at| {
            log.append_at(Event::Review(Review { key: k.into(), grade: Some(g), ..Default::default() }), at).unwrap();
        };
        let goal = &parse(FILE)[0];
        let status = |log: &Log| drill_goal_status(goal, &State::replay(&log.events, &sched), &sched, MasteryRule::default(), now);

        pass(&mut log, "crypto/D1", Grade::Pass, now - Duration::days(3));
        pass(&mut log, "crypto/D2", Grade::Pass, now - Duration::days(3));
        let s = status(&log);
        assert!(!s.mastered && !s.clean_today);
        assert_eq!(s.cards[0].blocker.as_deref(), Some("needs a pass on 1 more day"));

        pass(&mut log, "crypto/D1", Grade::Pass, now);
        let s = status(&log);
        assert!(!s.mastered);
        assert_eq!((s.spaced_count(), s.clean_count()), (1, 1));

        pass(&mut log, "crypto/D2", Grade::Easy, now);
        let s = status(&log);
        assert!(s.mastered && s.clean_today);
        assert_eq!(s.mastered_on, Some(local_date(now)));

        // A later miss reopens the goal.
        pass(&mut log, "crypto/D2", Grade::Fail, now + Duration::seconds(5));
        assert!(!status(&log).mastered);
    }
}
