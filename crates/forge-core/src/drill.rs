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
    /// Several of the above together: `/drill book1 book2`.
    Many(Vec<Self>),
}

impl Scope {
    pub fn label(&self) -> String {
        match self {
            Self::Chapter(c) => c.clone(),
            Self::All => "all chapters".to_string(),
            Self::Tag(t) => format!("#{t}"),
            Self::Keys(k) => format!("{} goal cards", k.len()),
            Self::Many(all) => all.iter().map(Self::label).collect::<Vec<_>>().join(" + "),
        }
    }

    /// Whether a topic is in this scope. A tag is also a book or a section: it takes
    /// every chapter that sits under it on the shelves, however that chapter is tagged.
    pub fn holds(&self, state: &State, card: &Card) -> bool {
        match self {
            Self::Chapter(ch) => &card.chapter == ch,
            Self::All => true,
            Self::Tag(t) => tag_matches(&card.tags, t) || crate::tree::under(state.place_of(&card.chapter), t),
            Self::Keys(keys) => keys.contains(&card.key),
            Self::Many(all) => all.iter().any(|s| s.holds(state, card)),
        }
    }
}

/// A chapter named by its own name: its title, or the name of its folder.
fn chapter_named(chapters: &[(String, String)], name: &str) -> Option<String> {
    // However the spaces and capitals were typed.
    let plain = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let low = plain(name);
    let slug = crate::config::slugify(name);
    chapters.iter().find(|(s, t)| *s == low || plain(t) == low || (!slug.is_empty() && *s == slug)).map(|(s, _)| s.clone())
}

/// One thing a drill can be aimed at: `all`, a chapter, a book or section or tag
/// (`#` in front says it is one), or a chapter inside a book (`Book::Chapter`).
/// `loose` also takes an unfinished name when only one chapter has it.
fn target(state: &State, chapters: &[(String, String)], piece: &str, loose: bool) -> Option<Scope> {
    let piece = piece.trim();
    if piece.is_empty() {
        return None;
    }
    if piece.eq_ignore_ascii_case("all") {
        return Some(Scope::All);
    }
    let filed = |path: &str| {
        let path = crate::tree::clean(path);
        !path.is_empty() && (state.live_cards().any(|c| tag_matches(&c.tags, &path)) || chapters.iter().any(|(s, _)| crate::tree::under(state.place_of(s), &path)))
    };
    if let Some(tag) = piece.strip_prefix('#') {
        return filed(tag).then(|| Scope::Tag(crate::tree::clean(tag)));
    }
    if let Some(slug) = chapter_named(chapters, piece) {
        return Some(Scope::Chapter(slug));
    }
    if filed(piece) {
        return Some(Scope::Tag(crate::tree::clean(piece)));
    }
    // `Book::Chapter`: the chapter of that name inside that book.
    // (A title may have `::` in it too, so every place the name could begin is tried.)
    for (at, _) in piece.match_indices("::") {
        let (book, name) = (&piece[..at], &piece[at + 2..]);
        if let Some(slug) = chapter_named(chapters, name).filter(|_| filed(book)) {
            let inside = crate::tree::under(state.place_of(&slug), book) || state.cards.values().any(|c| c.chapter == slug && tag_matches(&c.tags, book));
            if inside {
                return Some(Scope::Chapter(slug));
            }
        }
    }
    if loose {
        let low = piece.to_lowercase();
        let slug = crate::config::slugify(piece);
        let mut fits = chapters.iter().filter(|(s, t)| t.to_lowercase().contains(&low) || (!slug.is_empty() && s.contains(&slug)));
        if let (Some((only, _)), None) = (fits.next(), fits.next()) {
            return Some(Scope::Chapter(only.clone()));
        }
    }
    None
}

/// What `/drill <words>` is aimed at.
///
/// The words are one target, or several side by side (`book1 book2`, or with commas):
/// names may have spaces in them, so the longest run of words that names something is
/// taken each time. `chapters` is every chapter with its title. The error is the words
/// that name nothing.
pub fn resolve(state: &State, chapters: &[(String, String)], words: &str) -> Result<Scope, String> {
    resolve_as(state, chapters, words, true)
}

/// Whether the words name drill targets in full, with no unfinished name among them:
/// what is already settled while the next one is still being typed.
pub fn names_in_full(state: &State, chapters: &[(String, String)], words: &str) -> bool {
    resolve_as(state, chapters, words, false).is_ok()
}

fn resolve_as(state: &State, chapters: &[(String, String)], words: &str, loose: bool) -> Result<Scope, String> {
    let words = words.trim();
    if let Some(one) = target(state, chapters, words, loose) {
        return Ok(one);
    }
    let together = |found: Vec<Scope>| {
        let mut out: Vec<Scope> = Vec::new();
        for s in found {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        if out.contains(&Scope::All) {
            Scope::All
        } else if out.len() == 1 {
            out.remove(0)
        } else {
            Scope::Many(out)
        }
    };
    // Side by side, split wherever the words name something.
    let tokens: Vec<&str> = words.split_whitespace().collect();
    let mut found = Vec::new();
    let mut at = 0;
    let mut stuck = None;
    while at < tokens.len() {
        let hit = (at + 1..=tokens.len()).rev().find_map(|end| {
            let piece = tokens[at..end].join(" ");
            let piece = piece.trim_matches(',').to_string();
            // An unfinished name is taken for a single word only: a run of words has to name something outright.
            target(state, chapters, &piece, loose && end == at + 1).map(|s| (s, end))
        });
        let Some((scope, end)) = hit else {
            stuck = Some(tokens[at].trim_matches(',').to_string());
            break;
        };
        found.push(scope);
        at = end;
    }
    if stuck.is_none() && !found.is_empty() {
        return Ok(together(found));
    }
    // Or with commas between them, for names the words alone do not tell apart.
    if words.contains(',') {
        let mut found = Vec::new();
        for piece in words.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            found.push(target(state, chapters, piece, loose).ok_or_else(|| piece.to_string())?);
        }
        if !found.is_empty() {
            return Ok(together(found));
        }
    }
    Err(stuck.unwrap_or_else(|| words.to_string()))
}

/// Everything a drill can be aimed at, as the prompt offers it: `(what to type, what it is)`.
/// Each of them resolves, alone or beside any other.
pub fn targets(state: &State, chapters: &[(String, String)]) -> Vec<(String, &'static str)> {
    let mut out = vec![("all".to_string(), "every chapter")];
    // Every level of a tag or a book can be drilled: os, os::ostep, os::ostep::io.
    let mut paths = std::collections::BTreeMap::new();
    for card in state.live_cards().filter(|c| c.kind == "drill") {
        for tag in card.tags.iter().filter(|t| !crate::method::is_link(t)) {
            let parts: Vec<&str> = tag.split("::").collect();
            for n in 1..=parts.len() {
                let path = parts[..n].join("::");
                paths.entry(crate::tree::key(&path)).or_insert((path, "tag"));
            }
        }
    }
    for (key, path) in state.shelf_paths() {
        paths.insert(key, (path.clone(), if path.contains("::") { "section" } else { "book" }));
    }
    out.extend(paths.into_values());
    for (slug, title) in chapters {
        out.push((title.clone(), "chapter"));
        let place = state.place_of(slug);
        if !place.is_empty() {
            out.push((format!("{place}::{title}"), "chapter in its book"));
        }
    }
    out
}

/// Recall assumed for a card that has never been asked: surfaced early, not always first.
const NEW_RECALL: f32 = 0.3;

pub fn pool<'a>(state: &'a State, scope: &Scope) -> Vec<&'a Card> {
    state.live_cards().filter(|c| c.kind == "drill" && scope.holds(state, c)).collect()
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

/// The topics in scope that can be asked now: all of them but those still waiting on another.
pub fn askable<'a>(state: &'a State, scope: &Scope, now: DateTime<Utc>) -> Vec<&'a Card> {
    let graph = Graph::build(state);
    let mut cards = pool(state, scope);
    cards.retain(|c| graph.wait(state, c, now).is_none());
    cards
}

/// When `key` is the only topic there is to ask in scope. Asking for another
/// question then has nothing else to give: the caller says so instead of
/// putting the same question up again.
pub fn only_choice(state: &State, scope: &Scope, now: DateTime<Utc>, key: &str) -> bool {
    let cards = askable(state, scope, now);
    cards.len() == 1 && cards[0].key == key
}

/// Where the question in hand stands when the learner asks for another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Asked, not handed in. `written`: there is an answer on the sheet.
    /// `only`: it is the one topic there is to ask in the scope asked for.
    Open { written: bool, only: bool },
    /// Handed in; the learner is being asked how sure they are.
    Sure,
    /// Handed in and read. `suggested`: the tutor has proposed a grade.
    Read { suggested: bool },
    /// No question in hand, or something that is not a question (a brain dump, a goal being written).
    Other,
}

/// What asking for another question does to the one in hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Hand the written answer in: it is graded before anything else is asked.
    HandIn,
    /// Go on to the feedback on the answer already handed in.
    Feedback,
    /// Record the grade the tutor proposed, then ask.
    Accept,
    /// Nobody has proposed a grade: the learner gives one first.
    GradeFirst,
    /// Keep the question open: there is nothing else to ask.
    Stay,
    /// Nothing was written: leave it ungraded and ask.
    SetAside,
}

/// The one rule of asking for the next question: **an answer that was written is
/// never dropped**. It is handed in and graded first, at whatever stage it is.
pub const fn on_next(stage: Stage) -> Step {
    match stage {
        Stage::Open { written: true, .. } => Step::HandIn,
        Stage::Open { written: false, only: true } => Step::Stay,
        Stage::Open { written: false, only: false } | Stage::Other => Step::SetAside,
        Stage::Sure => Step::Feedback,
        Stage::Read { suggested: true } => Step::Accept,
        Stage::Read { suggested: false } => Step::GradeFirst,
    }
}

impl Step {
    /// The answer in hand ends with a grade and not in the bin.
    pub const fn keeps_the_answer(self) -> bool {
        matches!(self, Self::HandIn | Self::Feedback | Self::Accept | Self::GradeFirst)
    }
}

/// Nothing more to gain from asking this topic right now: it was right today,
/// or it was missed and its wait before the next try is not over.
pub fn settled(card: &Card, now: DateTime<Utc>) -> bool {
    if card.step { !card.is_due(now) } else { card.clean_today(now) }
}

/// Topics in scope that can be asked now and are not [`settled`].
pub fn needing(state: &State, scope: &Scope, now: DateTime<Utc>) -> usize {
    askable(state, scope, now).into_iter().filter(|c| !settled(c, now)).count()
}

/// There are topics to ask in scope, and every one of them is [`settled`]:
/// the scope has given what it can for now.
pub fn spent(state: &State, scope: &Scope, now: DateTime<Utc>) -> bool {
    let cards = askable(state, scope, now);
    !cards.is_empty() && cards.iter().all(|c| settled(c, now))
}

/// How today went in a scope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Topics in scope.
    pub total: usize,
    /// Topics answered today.
    pub answered: usize,
    /// Topics whose latest answer today was right.
    pub right: usize,
}

pub fn progress(state: &State, scope: &Scope, now: DateTime<Utc>) -> Progress {
    let today = crate::state::local_date(now);
    let cards = pool(state, scope);
    Progress {
        total: cards.len(),
        answered: cards.iter().filter(|c| c.history.iter().any(|p| crate::state::local_date(p.at) == today)).count(),
        right: cards.iter().filter(|c| c.clean_today(now)).count(),
    }
}

/// Recall answers graded today, and how many of them were right.
pub fn tally(state: &State, now: DateTime<Utc>) -> (usize, usize) {
    let today = crate::state::local_date(now);
    let mut answered = 0;
    let mut right = 0;
    for past in state.cards.values().flat_map(|c| &c.history).filter(|p| crate::state::local_date(p.at) == today) {
        answered += 1;
        right += usize::from(past.grade.is_pass());
    }
    (answered, right)
}

/// Words too common to tell one passage from another.
const COMMON: &[&str] = &[
    "what", "when", "where", "which", "while", "with", "would", "could", "should", "does", "have", "that", "this", "these", "those", "there", "their", "them", "then", "than",
    "from", "into", "about", "between", "your", "they", "were", "been", "being", "will", "each", "some", "such", "only", "also", "more", "most", "many", "much", "very",
    "explain", "describe", "difference", "different", "example", "called", "mean", "means",
];

fn telling_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 4 && !COMMON.contains(&w.as_str()))
        .collect();
    words.sort();
    words.dedup();
    words
}

/// Two words that are the same word in another form (`cipher`, `ciphers`).
fn same_word(a: &str, b: &str) -> bool {
    let shared = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    a == b || shared >= 5 && shared + 3 >= a.chars().count().max(b.chars().count())
}

/// The longest a passage is shown at, in characters.
pub const PASSAGE_MAX: usize = 700;

/// The paragraph of the chapter's text that bears most on a question.
///
/// It is for the learner to check an answer against once it is handed in. Nothing
/// when the text is empty or no paragraph shares a telling word with the question.
pub fn passage(text: &str, question: &str) -> Option<String> {
    let asked = telling_words(question);
    if asked.is_empty() {
        return None;
    }
    let mut best: Option<(usize, &str)> = None;
    for para in text.split("\n\n").map(str::trim) {
        // A heading alone is not a passage.
        if para.is_empty() || para.lines().all(|l| l.trim_start().starts_with('#')) {
            continue;
        }
        let here = telling_words(para);
        let score = asked.iter().filter(|w| here.iter().any(|h| same_word(w, h))).count();
        if score > 0 && best.is_none_or(|(top, _)| score > top) {
            best = Some((score, para));
        }
    }
    let (_, para) = best?;
    if para.chars().count() <= PASSAGE_MAX {
        return Some(para.to_string());
    }
    let cut: String = para.chars().take(PASSAGE_MAX).collect();
    // Back to the end of a word, so nothing is cut in half.
    let end = cut.rfind(char::is_whitespace).unwrap_or(cut.len());
    Some(format!("{}…", cut[..end].trim_end()))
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
        assert!(count(t0 + Duration::seconds(20)) < 150, "held back during its step");
        assert!(count(t0 + Duration::minutes(2)) > 600, "preferred once the step is up");
    }

    /// A small library: two books, one with a section, a chapter in no book, a label.
    fn library() -> (tempfile::TempDir, State, Vec<(String, String)>) {
        let (dir, mut log, sched) = world(&[
            ("block-ciphers/D1", &["crypto::serious"]),
            ("block-ciphers/D2", &["crypto::serious", "exam"]),
            ("stream-ciphers/D1", &["crypto::serious"]),
            ("port-io/D1", &["firmware::intel"]),
            ("mmio/D1", &["firmware::intel"]),
            ("moved-here/D1", &[]),
            ("loose-notes/D1", &["exam"]),
        ]);
        // Put on a shelf by hand, with no tag saying so.
        log.append_at(Event::ChapterPlaced { chapter: "moved-here".into(), path: "Firmware::Arm".into() }, Utc::now()).unwrap();
        log.append_at(Event::ChapterPlaced { chapter: "block-ciphers".into(), path: "Crypto::Serious".into() }, Utc::now()).unwrap();
        let state = State::replay(&log.events, &sched);
        let chapters = [("block-ciphers", "Block Ciphers"), ("stream-ciphers", "Stream Ciphers"), ("port-io", "03 Input Output: port IO"), ("mmio", "Memory mapped IO"), ("moved-here", "Moved Here"), ("loose-notes", "Loose notes")];
        (dir, state, chapters.iter().map(|(s, t)| (s.to_string(), t.to_string())).collect())
    }

    fn keys(state: &State, scope: &Scope) -> Vec<String> {
        let mut out: Vec<String> = pool(state, scope).iter().map(|c| c.key.clone()).collect();
        out.sort();
        out
    }

    #[test]
    fn a_drill_is_aimed_at_a_book_a_section_a_chapter_a_label_or_several() {
        let (_d, state, chapters) = library();
        let aim = |words: &str| resolve(&state, &chapters, words).map(|s| keys(&state, &s));
        let crypto = vec!["block-ciphers/D1", "block-ciphers/D2", "stream-ciphers/D1"];
        let firmware = vec!["mmio/D1", "moved-here/D1", "port-io/D1"];
        // A book, however it is spelled; a section of it; with the # that says "tag".
        for words in ["crypto", "Crypto", "#crypto", "crypto::serious", "Crypto::Serious"] {
            assert_eq!(aim(words).unwrap(), crypto, "{words}");
        }
        // A chapter put in a book by hand, with no tag, is in that book.
        assert_eq!(aim("firmware").unwrap(), firmware);
        assert_eq!(aim("Firmware::Arm").unwrap(), vec!["moved-here/D1"]);
        // A chapter by its title, by its folder name, by an unfinished name that is only its.
        for words in ["Block Ciphers", "block ciphers", "block-ciphers", "block"] {
            assert_eq!(aim(words).unwrap(), vec!["block-ciphers/D1", "block-ciphers/D2"], "{words}");
        }
        assert_eq!(aim("03 Input Output: port IO").unwrap(), vec!["port-io/D1"]);
        // A chapter inside its book.
        assert_eq!(aim("Crypto::Stream Ciphers").unwrap(), vec!["stream-ciphers/D1"]);
        assert_eq!(aim("crypto::serious::block-ciphers").unwrap(), vec!["block-ciphers/D1", "block-ciphers/D2"]);
        assert_eq!(aim("Firmware::Arm::Moved Here").unwrap(), vec!["moved-here/D1"]);
        assert!(aim("Firmware::Block Ciphers").is_err(), "that chapter is not in that book");
        // A label across books.
        assert_eq!(aim("exam").unwrap(), vec!["block-ciphers/D2", "loose-notes/D1"]);
        // Several side by side: books, a book and a chapter, names with spaces in them, commas.
        let both: Vec<&str> = { let mut v = crypto.clone(); v.extend(&firmware); v.sort_unstable(); v };
        for words in ["crypto firmware", "firmware crypto", "crypto, firmware", "Crypto Firmware::Intel Moved Here", "#crypto #firmware"] {
            assert_eq!(aim(words).unwrap(), both, "{words}");
        }
        assert_eq!(aim("Stream Ciphers Memory mapped IO").unwrap(), vec!["mmio/D1", "stream-ciphers/D1"]);
        assert_eq!(aim("crypto Loose notes").unwrap(), vec!["block-ciphers/D1", "block-ciphers/D2", "loose-notes/D1", "stream-ciphers/D1"]);
        assert_eq!(aim("crypto crypto").unwrap(), crypto, "the same thing twice is that thing");
        assert_eq!(resolve(&state, &chapters, "crypto all"), Ok(Scope::All));
        assert_eq!(resolve(&state, &chapters, "ALL"), Ok(Scope::All));
        // What names nothing is said, by name.
        assert_eq!(aim("nosuchthing"), Err("nosuchthing".into()));
        assert_eq!(aim("crypto nosuchthing"), Err("nosuchthing".into()));
        assert_eq!(aim("#nosuchtag"), Err("#nosuchtag".into()));
        assert!(aim("ciphers").is_err(), "two chapters have it: not guessed");
        assert_eq!(resolve(&state, &chapters, "crypto firmware").unwrap().label(), "#crypto + #firmware");
    }

    #[test]
    fn everything_the_prompt_offers_for_a_drill_resolves_alone_and_beside_any_other() {
        let (_d, state, chapters) = library();
        let offered = targets(&state, &chapters);
        let words: Vec<&str> = offered.iter().map(|(w, _)| w.as_str()).collect();
        for want in ["all", "crypto", "crypto::serious", "Firmware", "Firmware::Arm", "exam", "Block Ciphers", "Crypto::Serious::Block Ciphers", "Firmware::Arm::Moved Here"] {
            assert!(words.iter().any(|w| w.eq_ignore_ascii_case(want)), "{want} is not offered: {words:?}");
        }
        for (a, _) in &offered {
            let one = resolve(&state, &chapters, a).unwrap_or_else(|e| panic!("{a:?} is offered and names nothing ({e})"));
            assert!(!pool(&state, &one).is_empty(), "{a:?} is offered and has nothing in it");
            for (b, _) in &offered {
                let two = resolve(&state, &chapters, &format!("{a} {b}")).unwrap_or_else(|e| panic!("{a:?} beside {b:?} names nothing ({e})"));
                let other = resolve(&state, &chapters, b).unwrap();
                let mut union = keys(&state, &one);
                union.extend(keys(&state, &other));
                union.sort();
                union.dedup();
                assert_eq!(keys(&state, &two), union, "{a:?} beside {b:?}");
            }
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(150))]

        /// Any library (chapters with any titles, filed anywhere or nowhere, labelled or not):
        /// whatever the prompt offers for a drill names something with topics in it; any two
        /// of them side by side, in either order, are the two together and nothing else; and
        /// what the drill then picks is always one of those topics.
        #[test]
        fn any_library_can_be_aimed_at_by_what_is_offered(
            shelves in proptest::collection::vec((0usize..4, 0usize..3, proptest::bool::ANY, proptest::bool::ANY, 1usize..4), 1..7),
            titles in proptest::collection::vec("[A-Za-z][A-Za-z0-9: ]{0,14}[A-Za-z0-9]", 7),
            pick_a in proptest::prelude::any::<proptest::sample::Index>(),
            pick_b in proptest::prelude::any::<proptest::sample::Index>(),
            roll in 0.0f32..1.0,
        ) {
            const BOOKS: [&str; 4] = ["Crypto", "Firmware", "Speech", ""];
            const SECTIONS: [&str; 3] = ["", "Basics", "Deep Dive"];
            let mut cards: Vec<(String, Vec<String>)> = Vec::new();
            let mut placed = Vec::new();
            let mut chapters = Vec::new();
            for (i, (book, section, by_tag, label, n)) in shelves.iter().enumerate() {
                let slug = format!("ch{i}");
                let path = crate::tree::clean(&format!("{}::{}", BOOKS[*book], if BOOKS[*book].is_empty() { "" } else { SECTIONS[*section] }));
                let mut tags = Vec::new();
                if !path.is_empty() {
                    if *by_tag { tags.push(path.to_lowercase()); } else { placed.push((slug.clone(), path)); }
                }
                if *label { tags.push("exam".to_string()); }
                for d in 1..=*n { cards.push((format!("{slug}/D{d}"), tags.clone())); }
                // A title of its own, whatever was drawn: two chapters never share one.
                chapters.push((slug, format!("{} {i}x", titles[i].trim())));
            }
            let refs: Vec<(&str, Vec<&str>)> = cards.iter().map(|(k, t)| (k.as_str(), t.iter().map(String::as_str).collect())).collect();
            let refs: Vec<(&str, &[&str])> = refs.iter().map(|(k, t)| (*k, t.as_slice())).collect();
            let (_d, mut log, sched) = world(&refs);
            for (chapter, path) in placed {
                log.append_at(Event::ChapterPlaced { chapter, path }, Utc::now()).unwrap();
            }
            let state = State::replay(&log.events, &sched);
            let offered = targets(&state, &chapters);
            for (word, _) in &offered {
                let scope = resolve(&state, &chapters, word);
                proptest::prop_assert!(scope.is_ok(), "{word:?} is offered and names nothing");
                proptest::prop_assert!(!pool(&state, &scope.unwrap()).is_empty(), "{word:?} is offered and is empty");
            }
            let (a, b) = (&pick_a.get(&offered).0, &pick_b.get(&offered).0);
            let (sa, sb) = (resolve(&state, &chapters, a).unwrap(), resolve(&state, &chapters, b).unwrap());
            let mut union = keys(&state, &sa);
            union.extend(keys(&state, &sb));
            union.sort();
            union.dedup();
            for words in [format!("{a} {b}"), format!("{b} {a}"), format!("{a}, {b}")] {
                let both = resolve(&state, &chapters, &words);
                proptest::prop_assert!(both.is_ok(), "{words:?} names nothing: {both:?}");
                let both = both.unwrap();
                proptest::prop_assert_eq!(keys(&state, &both), union.clone(), "{:?}", words);
                let picked = pick(&state, &sched, &both, Utc::now(), &[], roll);
                proptest::prop_assert!(picked.is_some_and(|c| union.contains(&c.key)));
            }
        }
    }

    #[test]
    fn asking_for_the_next_question_never_drops_a_written_answer() {
        for only in [false, true] {
            assert_eq!(on_next(Stage::Open { written: true, only }), Step::HandIn);
        }
        assert_eq!(on_next(Stage::Open { written: false, only: true }), Step::Stay, "nothing written, nothing else to ask: it stays");
        assert_eq!(on_next(Stage::Open { written: false, only: false }), Step::SetAside);
        assert_eq!(on_next(Stage::Sure), Step::Feedback);
        assert_eq!(on_next(Stage::Read { suggested: true }), Step::Accept);
        assert_eq!(on_next(Stage::Read { suggested: false }), Step::GradeFirst);
        assert_eq!(on_next(Stage::Other), Step::SetAside);
    }

    /// One question from asking to its grade, as the learner can drive it.
    #[derive(Clone, Copy, Debug)]
    enum Act {
        Write,
        AskNext,
        HandIn,
        Sure,
        Grade,
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(2000))]

        /// Whatever the learner does with a question, in any order and any number of times,
        /// with a tutor or without, alone in its chapter or not: once an answer is written
        /// it is never left ungraded by asking for the next question, and every further
        /// asking moves it nearer its grade or holds it where the learner must give one.
        #[test]
        fn any_way_of_asking_for_the_next_question_keeps_a_written_answer(
            acts in proptest::collection::vec(proptest::sample::select(vec![Act::Write, Act::AskNext, Act::HandIn, Act::Sure, Act::Grade]), 1..30),
            tutor in proptest::bool::ANY,
            only in proptest::bool::ANY,
        ) {
            let mut stage = Stage::Open { written: false, only };
            let mut written = false;
            let mut graded = false;
            for act in acts {
                let before = stage;
                match (act, stage) {
                    (Act::Write, Stage::Open { only, .. }) => { written = true; stage = Stage::Open { written: true, only }; }
                    (Act::HandIn, Stage::Open { written: true, .. }) => stage = Stage::Sure,
                    (Act::Sure, Stage::Sure) => stage = Stage::Read { suggested: tutor },
                    (Act::Grade, Stage::Read { .. }) => { graded = true; stage = Stage::Other; }
                    (Act::AskNext, _) => {
                        let step = on_next(stage);
                        if written && !graded {
                            proptest::prop_assert!(step.keeps_the_answer(), "{before:?} → {step:?} drops a written answer");
                        }
                        stage = match step {
                            Step::HandIn => Stage::Sure,
                            Step::Feedback => Stage::Read { suggested: tutor },
                            Step::Accept => { graded = true; Stage::Other }
                            Step::GradeFirst | Step::Stay => stage,
                            Step::SetAside => Stage::Other,
                        };
                        // Held, it is held where it was; moved, it is nearer its grade.
                        if matches!(step, Step::GradeFirst | Step::Stay) { proptest::prop_assert_eq!(stage, before); }
                    }
                    _ => {}
                }
                // A written answer is in hand or graded: there is no third place for it.
                if written && !graded {
                    proptest::prop_assert!(!matches!(stage, Stage::Other), "a written answer went nowhere after {act:?} at {before:?}");
                }
            }
        }
    }

    #[test]
    fn a_lone_topic_is_known_to_be_the_only_choice() {
        let (_d, log, sched) = world(&[("a/D1", &[]), ("b/D1", &[]), ("b/D2", &[])]);
        let state = State::replay(&log.events, &sched);
        let now = Utc::now();
        assert!(only_choice(&state, &Scope::Chapter("a".into()), now, "a/D1"));
        assert!(!only_choice(&state, &Scope::Chapter("b".into()), now, "b/D1"), "another topic is there to ask");
        assert!(!only_choice(&state, &Scope::All, now, "a/D1"), "across chapters there is more");
        assert!(!only_choice(&state, &Scope::Chapter("a".into()), now, "b/D1"), "not the one in scope");
        assert!(!only_choice(&state, &Scope::Chapter("none".into()), now, "a/D1"));
    }

    #[test]
    fn a_scope_is_spent_when_every_topic_is_right_today_or_waiting_out_a_miss() {
        let (_d, mut log, sched) = world(&[("a/D1", &[]), ("a/D2", &[]), ("b/D1", &[])]);
        // In the middle of a study day, whatever the clock says: a day that turns over
        // between the answers is a new day, and a test of its own.
        let now = crate::state::day_begins(crate::state::sched_day(Utc::now())) + Duration::hours(8);
        let a = Scope::Chapter("a".into());
        let at = |log: &Log| State::replay(&log.events, &sched);
        assert!(!spent(&at(&log), &a, now), "new topics need asking");
        assert_eq!(needing(&at(&log), &a, now), 2);
        // Right twice: through both learning steps, and so done for today.
        review(&mut log, "a/D1", Grade::Pass, now - Duration::minutes(11));
        review(&mut log, "a/D1", Grade::Pass, now);
        assert!(!spent(&at(&log), &a, now), "one is still new");
        review(&mut log, "a/D2", Grade::Fail, now);
        let state = at(&log);
        assert!(spent(&state, &a, now), "one right, one waiting out its miss");
        assert!(!spent(&state, &Scope::All, now), "the other chapter has a new topic");
        assert_eq!(needing(&state, &Scope::All, now), 1);
        assert_eq!(progress(&state, &a, now), Progress { total: 2, answered: 2, right: 1 });
        // Once the wait is over the missed topic needs asking again.
        let later = now + Duration::minutes(13);
        assert!(!spent(&state, &a, later));
        assert!(!settled(&state.cards["a/D2"], later) && settled(&state.cards["a/D1"], later));
        assert!(!spent(&state, &Scope::Chapter("none".into()), now), "nothing to ask is not the same as spent");
        // Only what needs asking: the pick skips the settled ones.
        for i in 0..50 {
            let c = pick_where(&state, &sched, &Scope::All, now, &[], i as f32 / 50.0, |c| !settled(c, now)).unwrap();
            assert_eq!(c.key, "b/D1");
        }
    }

    #[test]
    fn the_tally_counts_todays_answers_and_takes_a_grade_back() {
        let (_d, mut log, sched) = world(&[("a/D1", &[]), ("a/D2", &[]), ("b/D1", &[])]);
        let now = Utc::now();
        review(&mut log, "a/D1", Grade::Pass, now - Duration::days(3));
        assert_eq!(tally(&State::replay(&log.events, &sched), now), (0, 0), "an earlier day is not today");
        review(&mut log, "a/D1", Grade::Pass, now - Duration::seconds(3));
        review(&mut log, "a/D2", Grade::Fail, now - Duration::seconds(2));
        review(&mut log, "b/D1", Grade::Easy, now - Duration::seconds(1));
        assert_eq!(tally(&State::replay(&log.events, &sched), now), (3, 2));
        // A grade taken back is not an answer any more.
        let last = log.events.last().unwrap().id.clone();
        log.append_at(Event::Review(Review { key: "b/D1".into(), mode: "drill".into(), amends: Some(last), ..Default::default() }), now).unwrap();
        assert_eq!(tally(&State::replay(&log.events, &sched), now), (2, 1));
    }

    #[test]
    fn the_passage_is_the_paragraph_that_bears_on_the_question() {
        let text = "# Sounds\n\nA phoneme is the smallest unit of sound that tells one word from another.\n\nA morpheme is the smallest unit that carries meaning.\n\n## Stress\n\nStress falls on one syllable of a word.";
        assert_eq!(passage(text, "What is a phoneme?").as_deref(), Some("A phoneme is the smallest unit of sound that tells one word from another."));
        assert_eq!(passage(text, "Where do morphemes carry meaning?").as_deref(), Some("A morpheme is the smallest unit that carries meaning."), "another form of the word still finds it");
        assert_eq!(passage(text, "What is a quark?"), None, "nothing in the text bears on it");
        assert_eq!(passage("", "What is a phoneme?"), None);
        assert_eq!(passage(text, "What is it?"), None, "no telling word in the question");
        assert_eq!(passage("# Phoneme", "What is a phoneme?"), None, "a heading alone is not a passage");
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(400))]

        /// Whatever the text and the question (any letters, any symbols, any length): the
        /// passage is taken from the text and from nowhere else, it is never longer than
        /// its limit, it shares a word with the question, and nothing panics.
        #[test]
        fn any_passage_comes_from_the_text_and_fits(
            paras in proptest::collection::vec("[a-zA-Zé日 #.,?\n]{0,400}", 0..8),
            question in "[a-zA-Zé日 ?]{0,80}",
        ) {
            let text = paras.join("\n\n");
            if let Some(found) = passage(&text, &question) {
                let body = found.trim_end_matches('…');
                proptest::prop_assert!(text.contains(body), "{found:?} is not in the text");
                proptest::prop_assert!(found.chars().count() <= PASSAGE_MAX + 1);
                proptest::prop_assert!(!found.trim().is_empty());
                let asked = telling_words(&question);
                let here = telling_words(text.split("\n\n").map(str::trim).find(|p| p.starts_with(body)).unwrap_or(body));
                proptest::prop_assert!(asked.iter().any(|w| here.iter().any(|h| same_word(w, h))));
            }
        }

        /// Any set of topics over any chapters, any of them answered today in any way:
        /// the pick is always one that can be asked, never the one just asked while there
        /// is another, a lone topic is the only choice exactly when one topic is there,
        /// and the tally is the answers of today.
        #[test]
        fn any_pool_picks_what_can_be_asked_and_never_the_last_while_there_is_another(
            sizes in proptest::collection::vec(1usize..5, 1..5),
            grades in proptest::collection::vec(proptest::option::of(0u8..4), 0..20),
            last in 0usize..20,
            roll in 0.0f32..1.0,
        ) {
            let keys: Vec<String> = sizes.iter().enumerate().flat_map(|(c, n)| (1..=*n).map(move |i| format!("c{c}/D{i}"))).collect();
            let refs: Vec<(&str, &[&str])> = keys.iter().map(|k| (k.as_str(), &[][..])).collect();
            let (_d, mut log, sched) = world(&refs);
            let now = Utc::now();
            let mut answered = 0;
            let mut right = 0;
            for (key, grade) in keys.iter().zip(&grades) {
                if let Some(g) = grade {
                    let g = [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy][*g as usize];
                    review(&mut log, key, g, now);
                    answered += 1;
                    right += usize::from(g.is_pass());
                }
            }
            let state = State::replay(&log.events, &sched);
            proptest::prop_assert_eq!(tally(&state, now), (answered, right));
            let last = keys[last % keys.len()].clone();
            for scope in [Scope::All, Scope::Chapter("c0".into())] {
                let can = askable(&state, &scope, now);
                let picked = pick(&state, &sched, &scope, now, std::slice::from_ref(&last), roll);
                match picked {
                    Some(card) => {
                        proptest::prop_assert!(can.iter().any(|c| c.key == card.key));
                        if can.len() > 1 { proptest::prop_assert_ne!(&card.key, &last); }
                    }
                    None => proptest::prop_assert!(can.is_empty()),
                }
                proptest::prop_assert_eq!(only_choice(&state, &scope, now, &last), can.len() == 1 && can[0].key == last);
                // What still needs asking and what is settled add up to what can be asked;
                // a scope is spent exactly when it has topics and none of them needs asking.
                let need = needing(&state, &scope, now);
                proptest::prop_assert_eq!(need + can.iter().filter(|c| settled(c, now)).count(), can.len());
                proptest::prop_assert_eq!(spent(&state, &scope, now), !can.is_empty() && need == 0);
                let p = progress(&state, &scope, now);
                proptest::prop_assert!(p.right <= p.answered && p.answered <= p.total);
                // Asked only for what needs it, the pick is never a settled topic.
                if let Some(card) = pick_where(&state, &sched, &scope, now, std::slice::from_ref(&last), roll, |c| !settled(c, now)) {
                    proptest::prop_assert!(!settled(card, now));
                }
            }
        }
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
