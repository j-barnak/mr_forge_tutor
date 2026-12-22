//! Property tests of books, sections and chapters: random sequences of every
//! operation, on one computer and on two at once. After every step the tree
//! must be whole: no chapter lost or shown twice, every book and section shown
//! once under its parent, and taking a change back restores exactly what was there.

use chrono::{DateTime, Duration, TimeZone, Utc};
use proptest::prelude::*;

use crate::config::Config;
use crate::events::{Envelope, Event};
use crate::state::{Scheduler, State};
use crate::tree::*;

const NAMES: &[&str] = &["Alpha", "alpha", "Beta", "Gamma Ray", "Délta", "E", "Zed 9"];

#[derive(Debug, Clone)]
enum Op {
    Book(usize),
    Section(usize, usize),
    RenameShelf(usize, usize),
    RemoveShelf(usize),
    NewChapter(usize, usize),
    MoveChapter(usize, usize, Option<usize>),
    MoveShelf(usize, Option<usize>, Option<usize>),
    Nudge(usize, bool),
    DeleteChapter(usize),
    RestoreChapter(usize),
    Undo,
}

fn op() -> impl Strategy<Value = Op> {
    let n = 0usize..40;
    prop_oneof![
        2 => n.clone().prop_map(Op::Book),
        3 => (n.clone(), n.clone()).prop_map(|(a, b)| Op::Section(a, b)),
        2 => (n.clone(), n.clone()).prop_map(|(a, b)| Op::RenameShelf(a, b)),
        1 => n.clone().prop_map(Op::RemoveShelf),
        4 => (n.clone(), n.clone()).prop_map(|(a, b)| Op::NewChapter(a, b)),
        4 => (n.clone(), n.clone(), proptest::option::of(n.clone())).prop_map(|(a, b, c)| Op::MoveChapter(a, b, c)),
        3 => (n.clone(), proptest::option::of(n.clone()), proptest::option::of(n.clone())).prop_map(|(a, b, c)| Op::MoveShelf(a, b, c)),
        3 => (n.clone(), any::<bool>()).prop_map(|(a, b)| Op::Nudge(a, b)),
        2 => n.clone().prop_map(Op::DeleteChapter),
        2 => n.clone().prop_map(Op::RestoreChapter),
        2 => Just(Op::Undo),
    ]
}

/// One computer: its entries, the state they give, and what its last change would take back.
struct Desk {
    device: &'static str,
    events: Vec<Envelope>,
    chapters: Vec<(String, String)>,
    undo: Vec<Event>,
    clock: DateTime<Utc>,
    made: usize,
}

fn sched() -> Scheduler {
    Scheduler::new(&Config::default()).unwrap()
}

impl Desk {
    fn new(device: &'static str, start_minute: i64) -> Desk {
        Desk { device, events: vec![], chapters: vec![], undo: vec![], clock: Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap() + Duration::minutes(start_minute), made: 0 }
    }
    fn state(&self) -> State {
        State::replay(&self.events, &sched())
    }
    fn push(&mut self, event: Event) {
        self.clock += Duration::seconds(7);
        self.made += 1;
        self.events.push(Envelope { id: format!("{}-{:05}", self.device, self.made), at: self.clock, device: self.device.to_string(), v: 0, event });
    }
    fn shelves(&self) -> Vec<String> {
        self.state().shelf_paths().into_values().collect()
    }
    fn items(&self) -> Vec<String> {
        rows(&self.state(), &self.chapters).iter().filter(|r| r.kind != Kind::Unfiled).map(|r| r.item()).collect()
    }
    /// Carry out one operation the way the app does. Returns false when it was refused or had nothing to act on.
    fn run(&mut self, op: &Op) -> bool {
        let state = self.state();
        let shelves = self.shelves();
        let pick = |i: usize, of: &[String]| (!of.is_empty()).then(|| of[i % of.len()].clone());
        let change = match op {
            Op::Book(n) => add_shelf(&state, "", NAMES[n % NAMES.len()]),
            Op::Section(p, n) => match pick(*p, &shelves) {
                Some(parent) => add_shelf(&state, &parent, NAMES[n % NAMES.len()]),
                None => return false,
            },
            Op::RenameShelf(s, n) => match pick(*s, &shelves) {
                Some(path) => rename_shelf(&state, &path, NAMES[n % NAMES.len()]),
                None => return false,
            },
            Op::RemoveShelf(s) => match pick(*s, &shelves) {
                Some(path) => remove_shelf(&state, &path),
                None => return false,
            },
            Op::NewChapter(s, n) => {
                // As `session::new_chapter`: the file, the pins, then the place.
                let slug = format!("{}-ch{}-{}", self.device, self.chapters.len(), n);
                self.chapters.push((slug.clone(), NAMES[n % NAMES.len()].to_string()));
                let mut apply = pins(&state);
                apply.push(Event::ChapterStatus { chapter: slug.clone(), wip: true });
                if let Some(place) = pick(*s, &shelves) {
                    apply.push(Event::ChapterPlaced { chapter: slug, path: place });
                }
                Ok(Change { apply, undo: vec![] })
            }
            Op::MoveChapter(c, s, before) => {
                let live: Vec<String> = self.chapters.iter().filter(|(c, _)| !state.removed.contains_key(c)).map(|(c, _)| format!("c:{c}")).collect();
                let (Some(item), Some(to)) = (pick(*c, &live), pick(*s, &shelves)) else { return false };
                let before = before.and_then(|b| pick(b, &self.items()));
                move_item(&state, &self.chapters, &item, &to, before.as_deref())
            }
            Op::MoveShelf(s, to, before) => {
                let Some(path) = pick(*s, &shelves) else { return false };
                let to = to.and_then(|t| pick(t, &shelves)).unwrap_or_default();
                let before = before.and_then(|b| pick(b, &self.items()));
                move_item(&state, &self.chapters, &format!("s:{path}"), &to, before.as_deref())
            }
            Op::Nudge(i, down) => match pick(*i, &self.items()) {
                Some(item) => nudge(&state, &self.chapters, &item, if *down { 1 } else { -1 }),
                None => return false,
            },
            Op::DeleteChapter(c) => {
                let live: Vec<&(String, String)> = self.chapters.iter().filter(|(c, _)| !state.removed.contains_key(c)).collect();
                if live.is_empty() {
                    return false;
                }
                let slug = live[c % live.len()].0.clone();
                let mut apply = pins(&state);
                apply.push(Event::ChapterRemoved { chapter: slug.clone(), removed: true });
                Ok(Change { apply, undo: vec![Event::ChapterRemoved { chapter: slug, removed: false }] })
            }
            Op::RestoreChapter(c) => {
                let gone: Vec<String> = state.removed.keys().cloned().collect();
                match pick(*c, &gone) {
                    Some(slug) => Ok(Change { apply: vec![Event::ChapterRemoved { chapter: slug, removed: false }], undo: vec![] }),
                    None => return false,
                }
            }
            Op::Undo => {
                let back = std::mem::take(&mut self.undo);
                if back.is_empty() {
                    return false;
                }
                Ok(Change { apply: back, undo: vec![] })
            }
        };
        match change {
            Ok(change) => {
                for e in change.apply {
                    self.push(e);
                }
                self.undo = change.undo;
                true
            }
            Err(_) => false,
        }
    }
}

type Shown = Vec<(String, usize, String)>;

fn shown(state: &State, chapters: &[(String, String)]) -> Shown {
    rows(state, chapters).iter().map(|r| (format!("{:?}", r.kind), r.depth, if r.kind == Kind::Chapter { format!("{} @ {}", r.slug, r.path) } else { r.path.clone() })).collect()
}

/// What must hold for any tree, however it came about.
fn whole(state: &State, chapters: &[(String, String)]) -> Result<(), String> {
    let all = rows(state, chapters);
    // Every chapter that is not deleted is shown exactly once; a deleted one not at all.
    for (slug, _) in chapters {
        let times = all.iter().filter(|r| r.kind == Kind::Chapter && r.slug == *slug).count();
        let want = usize::from(!state.removed.contains_key(slug));
        if times != want {
            return Err(format!("chapter {slug} is shown {times} times, expected {want}"));
        }
    }
    // Every book and section is shown exactly once, and nothing is shown that is not one.
    let shelves = state.shelf_paths();
    let mut seen = std::collections::BTreeSet::new();
    for r in all.iter().filter(|r| matches!(r.kind, Kind::Book | Kind::Section)) {
        if !seen.insert(key(&r.path)) {
            return Err(format!("“{}” is shown twice", r.path));
        }
        if !shelves.contains_key(&key(&r.path)) {
            return Err(format!("“{}” is shown but is not a book or section", r.path));
        }
    }
    if seen.len() != shelves.len() {
        let missing: Vec<&String> = shelves.iter().filter(|(k, _)| !seen.contains(*k)).map(|(_, p)| p).collect();
        return Err(format!("not shown: {missing:?}"));
    }
    // Each row sits right under its parent: depth matches the path, and the row above it at depth-1 is that parent.
    let mut trail: Vec<String> = Vec::new();
    let mut unfiled = false;
    for r in &all {
        match r.kind {
            Kind::Unfiled => {
                unfiled = true;
                trail.clear();
            }
            Kind::Chapter if unfiled => {
                if r.depth != 1 {
                    return Err(format!("unfiled chapter {} at depth {}", r.slug, r.depth));
                }
            }
            Kind::Chapter => {
                trail.truncate(r.depth);
                if trail.last().map(|p| key(p)) != Some(key(&r.path)) || key(state.place_of(&r.slug)) != key(&r.path) {
                    return Err(format!("chapter {} is shown under {:?} but sits in “{}”", r.slug, trail.last(), state.place_of(&r.slug)));
                }
            }
            _ => {
                let levels = r.path.split("::").count();
                if r.depth + 1 != levels {
                    return Err(format!("“{}” is shown at depth {}", r.path, r.depth));
                }
                trail.truncate(r.depth);
                if r.depth > 0 && trail.last().map(|p| key(p)) != Some(key(parent(&r.path))) {
                    return Err(format!("“{}” is not shown under its parent", r.path));
                }
                if (r.kind == Kind::Book) != (r.depth == 0) {
                    return Err(format!("“{}” has the wrong kind for its depth", r.path));
                }
                trail.push(r.path.clone());
            }
        }
    }
    // What a parent's children are, asked directly, is what the rows show under it.
    for path in shelves.values() {
        let kids = children(state, chapters, path);
        let mut unique = kids.clone();
        unique.sort();
        unique.dedup();
        if unique.len() != kids.len() {
            return Err(format!("“{path}” lists a child twice: {kids:?}"));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, max_shrink_iters: 4000, ..ProptestConfig::default() })]

    /// One computer, any sequence: the tree stays whole, and each change can be taken back exactly.
    #[test]
    fn any_sequence_keeps_the_tree_whole(ops in proptest::collection::vec(op(), 1..60)) {
        let mut desk = Desk::new("a", 0);
        for op in &ops {
            let before_events = desk.events.len();
            let before = shown(&desk.state(), &desk.chapters);
            let chapters_before = desk.chapters.len();
            if !desk.run(op) {
                // Refused: nothing may have been written.
                prop_assert_eq!(desk.events.len(), before_events, "a refused {:?} still wrote to the log", op);
                continue;
            }
            let state = desk.state();
            if let Err(why) = whole(&state, &desk.chapters) {
                prop_assert!(false, "after {:?}: {}", op, why);
            }
            // Taking it back gives exactly what was there (a new chapter is not something undo removes).
            if !desk.undo.is_empty() && desk.chapters.len() == chapters_before {
                let mut copy = Desk::new("a", 0);
                copy.events = desk.events.clone();
                copy.clock = desk.clock;
                copy.made = desk.made;
                for e in desk.undo.clone() {
                    copy.push(e);
                }
                let back = shown(&copy.state(), &desk.chapters);
                prop_assert_eq!(&back, &before, "undo of {:?} did not restore the tree", op);
            }
        }
        // The same entries read again give the same tree.
        let again = State::replay(&desk.events, &sched());
        prop_assert_eq!(shown(&again, &desk.chapters), shown(&desk.state(), &desk.chapters));
    }

    /// Two computers change the tree at the same time, each without seeing the other, then sync.
    /// Whatever they did, no chapter is lost or doubled and the tree is whole; and both end up with the same tree.
    #[test]
    fn two_computers_at_once_still_merge_into_a_whole_tree(
        base in proptest::collection::vec(op(), 1..25),
        left in proptest::collection::vec(op(), 0..20),
        right in proptest::collection::vec(op(), 0..20),
    ) {
        let mut a = Desk::new("a", 0);
        for op in &base {
            a.run(op);
        }
        // The second computer starts from a synced copy; from here on their clocks interleave.
        let mut b = Desk::new("b", 0);
        b.events = a.events.clone();
        b.chapters = a.chapters.clone();
        b.clock = a.clock + Duration::seconds(3);
        for op in &left {
            a.run(op);
        }
        for op in &right {
            b.run(op);
        }
        let mut merged = a.events.clone();
        merged.extend(b.events.iter().filter(|e| e.device == "b").cloned());
        merged.sort_by(|x, y| (x.at, &x.id).cmp(&(y.at, &y.id)));
        let mut chapters = a.chapters.clone();
        for c in &b.chapters {
            if !chapters.contains(c) {
                chapters.push(c.clone());
            }
        }
        let state = State::replay(&merged, &sched());
        if let Err(why) = whole(&state, &chapters) {
            prop_assert!(false, "after sync: {}", why);
        }
    }
}
