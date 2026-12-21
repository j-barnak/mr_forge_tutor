//! Books, sections and chapters as one tree.
//!
//! A book is a top level, a section a level under it, and a chapter sits under
//! one of them. All of it comes from the log (`Shelf`, `ShelfMoved`,
//! `ChapterPlaced`, `ChapterRemoved`, `Ordered`), so it replays the same on
//! every computer. The functions here only read the state and return the log
//! entries a change needs, together with the entries that undo it.

use crate::events::Event;
use crate::state::State;

/// A path with its levels trimmed: ` OS ::OSTEP ` is `OS::OSTEP`.
pub fn clean(path: &str) -> String {
    path.split("::").map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("::")
}

/// What two spellings of one path share: `os::ostep`.
pub fn key(path: &str) -> String {
    clean(path).to_lowercase()
}

/// `OS::OSTEP::IO` sits in `OS::OSTEP`; a book sits in nothing.
pub fn parent(path: &str) -> &str {
    path.rsplit_once("::").map_or("", |(p, _)| p)
}

pub fn name(path: &str) -> &str {
    path.rsplit_once("::").map_or(path, |(_, n)| n)
}

pub fn join(parent: &str, name: &str) -> String {
    clean(&format!("{parent}::{name}"))
}

/// Whether `path` is `prefix` or anything inside it.
pub fn under(path: &str, prefix: &str) -> bool {
    let (path, prefix) = (key(path), key(prefix));
    !prefix.is_empty() && (path == prefix || path.starts_with(&format!("{prefix}::")))
}

/// `path` with its leading `from` replaced by `to`; the rest keeps its spelling.
pub fn rebase(path: &str, from: &str, to: &str) -> String {
    let rest: Vec<&str> = path.split("::").skip(clean(from).split("::").count()).collect();
    clean(&format!("{}::{}", clean(to), rest.join("::")))
}

/// A name for a book or section, or why it cannot be one.
pub fn check_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if !name.chars().any(char::is_alphanumeric) {
        return Err("A name needs letters or digits".to_string());
    }
    if name.contains("::") || name.contains(',') || name.contains('#') || name.contains('\n') {
        return Err("A name cannot contain `::`, a comma or `#`".to_string());
    }
    Ok(name.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Book,
    Section,
    Chapter,
    /// The heading over chapters that sit in no book.
    Unfiled,
}

/// One line of the tree, in the order it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: Kind,
    pub depth: usize,
    /// A book or section: its own path. A chapter: the path it sits under.
    pub path: String,
    /// A book or section: its name. A chapter: its title.
    pub name: String,
    /// The chapter, empty for the rest.
    pub slug: String,
}

impl Row {
    /// How the row is named in an order and in a move: `c:<chapter>` or `s:<path>`.
    pub fn item(&self) -> String {
        match self.kind {
            Kind::Chapter => format!("c:{}", self.slug),
            _ => format!("s:{}", self.path),
        }
    }
}

impl State {
    /// Every book and section: the ones made by hand, and each level a chapter sits under.
    pub fn shelf_paths(&self) -> std::collections::BTreeMap<String, String> {
        let mut out = self.shelves.clone();
        for (chapter, path) in &self.place {
            if self.removed.contains_key(chapter) {
                continue;
            }
            let mut at = path.as_str();
            while !at.is_empty() {
                out.entry(key(at)).or_insert_with(|| at.to_string());
                at = parent(at);
            }
        }
        // A section made by hand brings the levels above it.
        for path in self.shelves.values() {
            let mut at = parent(path);
            while !at.is_empty() {
                out.entry(key(at)).or_insert_with(|| at.to_string());
                at = parent(at);
            }
        }
        out
    }

    pub fn has_shelf(&self, path: &str) -> bool {
        self.shelf_paths().contains_key(&key(path))
    }

    /// Where a chapter sits; empty when it is in no book.
    pub fn place_of(&self, chapter: &str) -> &str {
        self.place.get(chapter).map_or("", |p| p.as_str())
    }
}

/// The whole tree. `chapters` is every chapter with its title; removed ones are left out.
pub fn rows(state: &State, chapters: &[(String, String)]) -> Vec<Row> {
    let shelves = state.shelf_paths();
    let live: Vec<&(String, String)> = chapters.iter().filter(|(slug, _)| !state.removed.contains_key(slug)).collect();
    let mut out = Vec::new();
    fill(state, &shelves, &live, "", 0, &mut out);
    let mut loose: Vec<&&(String, String)> = live.iter().filter(|(slug, _)| !shelves.contains_key(&key(state.place_of(slug)))).collect();
    if !loose.is_empty() {
        loose.sort_by_key(|(slug, title)| (title.to_lowercase(), slug.clone()));
        out.push(Row { kind: Kind::Unfiled, depth: 0, path: String::new(), name: "Unfiled".to_string(), slug: String::new() });
        for (slug, title) in loose {
            out.push(Row { kind: Kind::Chapter, depth: 1, path: String::new(), name: title.clone(), slug: slug.clone() });
        }
    }
    out
}

fn fill(state: &State, shelves: &std::collections::BTreeMap<String, String>, chapters: &[&(String, String)], at: &str, depth: usize, out: &mut Vec<Row>) {
    let at_key = key(at);
    let order = state.order.get(&at_key);
    let rank = |item: &str| order.and_then(|o| o.iter().position(|i| i == item)).unwrap_or(usize::MAX);
    // (rank, chapters after sections, name) decides the order; the learner's own order comes first.
    let mut kids: Vec<(usize, bool, String, Row)> = Vec::new();
    for path in shelves.values().filter(|p| key(parent(p)) == at_key) {
        let row = Row { kind: if depth == 0 { Kind::Book } else { Kind::Section }, depth, path: path.clone(), name: name(path).to_string(), slug: String::new() };
        kids.push((rank(&format!("s:{}", key(name(path)))), false, name(path).to_lowercase(), row));
    }
    if depth > 0 {
        for (slug, title) in chapters.iter().filter(|(slug, _)| key(state.place_of(slug)) == at_key) {
            let row = Row { kind: Kind::Chapter, depth, path: at.to_string(), name: title.clone(), slug: slug.clone() };
            kids.push((rank(&format!("c:{slug}")), true, title.to_lowercase(), row));
        }
    }
    kids.sort_by(|a, b| (a.0, a.1, &a.2, &a.3.slug).cmp(&(b.0, b.1, &b.2, &b.3.slug)));
    for (.., row) in kids {
        let inner = (row.kind != Kind::Chapter).then(|| row.path.clone());
        out.push(row);
        if let Some(path) = inner {
            fill(state, shelves, chapters, &path, depth + 1, out);
        }
    }
}

/// What sits directly under a book or section, in shown order, as order entries.
pub fn children(state: &State, chapters: &[(String, String)], parent_path: &str) -> Vec<String> {
    let want = key(parent_path);
    rows(state, chapters)
        .into_iter()
        .filter(|r| match r.kind {
            Kind::Chapter => key(&r.path) == want && (!want.is_empty()),
            Kind::Unfiled => false,
            _ => key(parent(&r.path)) == want,
        })
        .map(|r| order_entry(&r.item()))
        .collect()
}

/// An item as an order keeps it: a section by its own name, so a move of its parent does not lose it.
fn order_entry(item: &str) -> String {
    match item.strip_prefix("s:") {
        Some(path) => format!("s:{}", key(name(path))),
        None => item.to_string(),
    }
}

/// Entries that make every book and section stand on its own, so that one does
/// not vanish when the last chapter in it is moved out or deleted.
pub fn pins(state: &State) -> Vec<Event> {
    state.shelf_paths().into_iter().filter(|(k, _)| !state.shelves.contains_key(k)).map(|(_, path)| Event::Shelf { path, gone: false }).collect()
}

/// A change as log entries, and the entries that take it back.
#[derive(Debug, Default, PartialEq)]
pub struct Change {
    pub apply: Vec<Event>,
    pub undo: Vec<Event>,
}

/// A new book (`parent` empty) or section.
pub fn add_shelf(state: &State, parent_path: &str, new_name: &str) -> Result<Change, String> {
    let new_name = check_name(new_name)?;
    let parent_path = clean(parent_path);
    if !parent_path.is_empty() && !state.has_shelf(&parent_path) {
        return Err(format!("There is no “{}” to put it in", parent_path.replace("::", " › ")));
    }
    let path = join(&parent_path, &new_name);
    if state.has_shelf(&path) {
        return Err(format!("“{new_name}” is already there"));
    }
    Ok(Change { apply: vec![Event::Shelf { path: path.clone(), gone: false }], undo: vec![Event::Shelf { path, gone: true }] })
}

/// Take away a book or section. Only an empty one goes: chapters are never deleted along with it.
pub fn remove_shelf(state: &State, path: &str) -> Result<Change, String> {
    let path = clean(path);
    let shelves = state.shelf_paths();
    let Some(shown) = shelves.get(&key(&path)).cloned() else {
        return Err("That is not a book or a section".to_string());
    };
    let holds_chapter = state.place.iter().any(|(c, p)| !state.removed.contains_key(c) && under(p, &path));
    let holds_section = shelves.values().any(|p| under(p, &path) && key(p) != key(&path));
    if holds_chapter || holds_section {
        return Err(format!("“{}” is not empty. Move or delete what is in it first", name(&shown)));
    }
    Ok(Change { apply: vec![Event::Shelf { path: shown.clone(), gone: true }], undo: vec![Event::Shelf { path: shown, gone: false }] })
}

/// Rename a book or section where it is.
pub fn rename_shelf(state: &State, path: &str, new_name: &str) -> Result<Change, String> {
    let new_name = check_name(new_name)?;
    let path = clean(path);
    let Some(shown) = state.shelf_paths().get(&key(&path)).cloned() else {
        return Err("That is not a book or a section".to_string());
    };
    let to = join(parent(&shown), &new_name);
    if to == shown {
        return Ok(Change::default());
    }
    if key(&to) != key(&shown) && state.has_shelf(&to) {
        return Err(format!("“{new_name}” is already there"));
    }
    Ok(Change { apply: vec![Event::ShelfMoved { from: shown.clone(), to: to.clone() }], undo: vec![Event::ShelfMoved { from: to, to: shown }] })
}

/// Move a chapter (`c:<slug>`) or a book or section (`s:<path>`) under `to_parent`,
/// in front of `before` (an item already there) or at the end.
pub fn move_item(state: &State, chapters: &[(String, String)], item: &str, to_parent: &str, before: Option<&str>) -> Result<Change, String> {
    let to_parent = clean(to_parent);
    let shelves = state.shelf_paths();
    if !to_parent.is_empty() && !shelves.contains_key(&key(&to_parent)) {
        return Err("That is not a book or a section".to_string());
    }
    let to_parent = shelves.get(&key(&to_parent)).cloned().unwrap_or_default();
    let mut change = Change { apply: pins(state), undo: vec![] };
    let entry;
    if let Some(slug) = item.strip_prefix("c:") {
        let Some((_, title)) = chapters.iter().find(|(s, _)| s == slug) else {
            return Err("That chapter is not here".to_string());
        };
        if to_parent.is_empty() {
            return Err("A chapter lives in a book: drop it on one".to_string());
        }
        let old = state.place_of(slug).to_string();
        if key(&old) != key(&to_parent) {
            let clash = chapters.iter().any(|(s, t)| s != slug && !state.removed.contains_key(s) && key(state.place_of(s)) == key(&to_parent) && t.to_lowercase() == title.to_lowercase());
            if clash {
                return Err(format!("“{}” already has a chapter called “{title}”", name(&to_parent)));
            }
            change.apply.push(Event::ChapterPlaced { chapter: slug.to_string(), path: to_parent.clone() });
            change.undo.push(Event::ChapterPlaced { chapter: slug.to_string(), path: old });
        }
        entry = item.to_string();
    } else if let Some(path) = item.strip_prefix("s:") {
        let Some(from) = shelves.get(&key(path)).cloned() else {
            return Err("That is not a book or a section".to_string());
        };
        if under(&to_parent, &from) {
            return Err(format!("“{}” cannot go inside itself", name(&from)));
        }
        let to = join(&to_parent, name(&from));
        if key(&to) != key(&from) {
            if shelves.contains_key(&key(&to)) {
                return Err(format!("“{}” is already there", name(&from)));
            }
            change.apply.push(Event::ShelfMoved { from: from.clone(), to: to.clone() });
            // Moving away takes it out of the order it stood in; taking the move back puts that order back too.
            if key(parent(&from)) != key(&to_parent) {
                if let Some(was) = state.order.get(&key(parent(&from))) {
                    change.undo.push(Event::Ordered { parent: parent(&from).to_string(), items: was.clone() });
                }
            }
            change.undo.push(Event::ShelfMoved { from: to, to: from.clone() });
        }
        entry = order_entry(&format!("s:{from}"));
    } else {
        return Err("Nothing to move".to_string());
    }
    // Its place among what is already there. Dropped into a parent with no order of its own, it sorts by name.
    let had = state.order.get(&key(&to_parent)).cloned();
    if before.is_some() || had.is_some() {
        let mut items: Vec<String> = children(state, chapters, &to_parent).into_iter().filter(|i| *i != entry).collect();
        let at = before.map(order_entry).and_then(|b| items.iter().position(|i| *i == b)).unwrap_or(items.len());
        items.insert(at, entry);
        if had.as_ref() != Some(&items) {
            change.apply.push(Event::Ordered { parent: to_parent.clone(), items });
            change.undo.push(Event::Ordered { parent: to_parent, items: had.unwrap_or_default() });
        }
    }
    // Taking it back goes in the opposite order.
    change.undo.reverse();
    Ok(change)
}

/// Move an item one place up (`-1`) or down (`1`) among what sits beside it.
pub fn nudge(state: &State, chapters: &[(String, String)], item: &str, by: i32) -> Result<Change, String> {
    let shelves = state.shelf_paths();
    let parent_path = match (item.strip_prefix("c:"), item.strip_prefix("s:")) {
        (Some(slug), _) => state.place_of(slug).to_string(),
        (_, Some(path)) => parent(shelves.get(&key(path)).ok_or("That is not a book or a section")?).to_string(),
        _ => return Err("Nothing to move".to_string()),
    };
    let items = children(state, chapters, &parent_path);
    let entry = order_entry(item);
    let Some(at) = items.iter().position(|i| *i == entry) else {
        return Err("Chapters in no book have no order: put it in a book first".to_string());
    };
    let to = at as i32 + by;
    if to < 0 || to >= items.len() as i32 {
        return Ok(Change::default());
    }
    let mut next = items.clone();
    next.swap(at, to as usize);
    let had = state.order.get(&key(&parent_path)).cloned().unwrap_or_default();
    Ok(Change { apply: vec![Event::Ordered { parent: parent_path.clone(), items: next }], undo: vec![Event::Ordered { parent: parent_path, items: had }] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::events::{Grade, Log, Review};
    use crate::state::Scheduler;

    struct World {
        _dir: tempfile::TempDir,
        log: Log,
        sched: Scheduler,
        chapters: Vec<(String, String)>,
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let log = Log::open(dir.path(), "t").unwrap();
            World { _dir: dir, log, sched: Scheduler::new(&Config::default()).unwrap(), chapters: vec![] }
        }
        fn state(&self) -> State {
            State::replay(&self.log.events, &self.sched)
        }
        fn run(&mut self, change: Change) -> Vec<Event> {
            for e in change.apply {
                self.log.append(e).unwrap();
            }
            change.undo
        }
        fn chapter(&mut self, slug: &str, path: &str) {
            self.chapters.push((slug.to_string(), slug.to_uppercase()));
            self.log.append(Event::ChapterPlaced { chapter: slug.to_string(), path: path.to_string() }).unwrap();
        }
        fn shown(&self) -> Vec<String> {
            rows(&self.state(), &self.chapters).iter().map(|r| format!("{}{}", "  ".repeat(r.depth), r.name)).collect()
        }
    }

    #[test]
    fn old_tags_become_books_and_sections() {
        let mut w = World::new();
        w.chapter("io", "OS::OSTEP");
        w.chapter("vm", "os::ostep");
        w.chapter("rsa", "Crypto");
        w.chapters.push(("loose".into(), "Loose".into()));
        assert_eq!(w.shown(), ["Crypto", "  RSA", "OS", "  OSTEP", "    IO", "    VM", "Unfiled", "  Loose"]);
    }

    #[test]
    fn a_book_exists_before_its_first_chapter_and_goes_only_when_empty() {
        let mut w = World::new();
        let made = add_shelf(&w.state(), "", "OSTEP").unwrap();
        w.run(made);
        let made = add_shelf(&w.state(), "ostep", "Virtualization").unwrap();
        w.run(made);
        assert_eq!(w.shown(), ["OSTEP", "  Virtualization"]);
        assert!(add_shelf(&w.state(), "", "ostep").is_err(), "same name, other case");
        assert!(add_shelf(&w.state(), "", "  ").is_err());
        assert!(add_shelf(&w.state(), "", "a::b").is_err());
        assert!(add_shelf(&w.state(), "Nowhere", "x").is_err());
        assert!(remove_shelf(&w.state(), "OSTEP").is_err(), "holds a section");
        w.chapter("vm", "OSTEP::Virtualization");
        assert!(remove_shelf(&w.state(), "OSTEP::Virtualization").is_err(), "holds a chapter");
        w.log.append(Event::ChapterRemoved { chapter: "vm".into(), removed: true }).unwrap();
        let gone = remove_shelf(&w.state(), "OSTEP::Virtualization").unwrap();
        w.run(gone);
        let gone = remove_shelf(&w.state(), "OSTEP").unwrap();
        w.run(gone);
        assert!(w.shown().is_empty());
        // The removed chapter comes back with the place it had.
        w.log.append(Event::ChapterRemoved { chapter: "vm".into(), removed: false }).unwrap();
        assert_eq!(w.shown(), ["OSTEP", "  Virtualization", "    VM"]);
    }

    #[test]
    fn renaming_a_book_takes_everything_in_it_along_and_undo_puts_it_back() {
        let mut w = World::new();
        w.chapter("io", "OS::OSTEP::Persistence");
        w.chapter("vm", "OS::OSTEP");
        let undo = w.run(rename_shelf(&w.state(), "os::ostep", "Three Easy Pieces").unwrap());
        assert_eq!(w.shown(), ["OS", "  Three Easy Pieces", "    Persistence", "      IO", "    VM"]);
        assert_eq!(w.state().place_of("io"), "OS::Three Easy Pieces::Persistence");
        w.chapter("crypto", "Crypto");
        assert!(rename_shelf(&w.state(), "OS", "crypto").is_err(), "name taken");
        for e in undo {
            w.log.append(e).unwrap();
        }
        assert_eq!(w.state().place_of("io"), "OS::OSTEP::Persistence");
        assert_eq!(w.state().place_of("vm"), "OS::OSTEP");
    }

    #[test]
    fn moving_and_ordering() {
        let mut w = World::new();
        w.chapter("a", "Book");
        w.chapter("b", "Book");
        w.chapter("c", "Book");
        w.chapter("x", "Other::Part");
        // Order inside a book is the learner's.
        w.run(move_item(&w.state(), &w.chapters, "c:c", "Book", Some("c:a")).unwrap());
        assert_eq!(w.shown()[..4], ["Book", "  C", "  A", "  B"]);
        w.run(nudge(&w.state(), &w.chapters, "c:c", 1).unwrap());
        assert_eq!(w.shown()[..4], ["Book", "  A", "  C", "  B"]);
        assert_eq!(nudge(&w.state(), &w.chapters, "c:a", -1).unwrap(), Change::default(), "already first");
        // A chapter moves to another book; its place in the order it left is forgotten harmlessly.
        let undo = w.run(move_item(&w.state(), &w.chapters, "c:a", "other::part", None).unwrap());
        assert_eq!(w.state().place_of("a"), "Other::Part");
        assert_eq!(w.shown(), ["Book", "  C", "  B", "Other", "  Part", "    A", "    X"]);
        for e in undo {
            w.log.append(e).unwrap();
        }
        assert_eq!(w.shown()[..4], ["Book", "  A", "  C", "  B"]);
        // A section moves with what is in it; never into itself, never onto a taken name.
        assert!(move_item(&w.state(), &w.chapters, "s:Other", "Other::Part", None).is_err());
        w.run(add_shelf(&w.state(), "Book", "part").unwrap());
        assert!(move_item(&w.state(), &w.chapters, "s:Other::Part", "Book", None).is_err());
        w.run(remove_shelf(&w.state(), "Book::part").unwrap());
        w.run(move_item(&w.state(), &w.chapters, "s:Other::Part", "Book", Some("c:a")).unwrap());
        assert_eq!(w.state().place_of("x"), "Book::Part");
        assert_eq!(w.shown(), ["Book", "  Part", "    X", "  A", "  C", "  B", "Other"]);
        // A chapter cannot sit beside the books, and a section becomes a book at the top.
        assert!(move_item(&w.state(), &w.chapters, "c:a", "", None).is_err());
        w.run(move_item(&w.state(), &w.chapters, "s:Book::Part", "", None).unwrap());
        assert_eq!(w.shown(), ["Book", "  A", "  C", "  B", "Other", "Part", "  X"]);
    }

    #[test]
    fn a_removed_chapter_is_not_asked_and_comes_back_whole() {
        let mut w = World::new();
        w.chapter("io", "OS");
        w.log.append(Event::CardAdded { key: "io/D1".into(), kind: "drill".into(), item: "What is a bus?".into(), tags: vec!["os".into()], source: None }).unwrap();
        w.log.append(Event::Review(Review { key: "io/D1".into(), grade: Some(Grade::Pass), mode: "drill".into(), ..Default::default() })).unwrap();
        let before = w.state();
        let (due, history) = (before.cards["io/D1"].due, before.cards["io/D1"].history.len());
        assert_eq!(before.live_cards().count(), 1);
        w.log.append(Event::ChapterRemoved { chapter: "io".into(), removed: true }).unwrap();
        let gone = w.state();
        assert_eq!(gone.live_cards().count(), 0);
        assert!(w.shown().is_empty());
        assert!(gone.removed.contains_key("io"));
        w.log.append(Event::ChapterRemoved { chapter: "io".into(), removed: false }).unwrap();
        let back = w.state();
        assert_eq!(back.live_cards().count(), 1);
        assert_eq!((back.cards["io/D1"].due, back.cards["io/D1"].history.len()), (due, history));
        assert_eq!(w.shown(), ["OS", "  IO"]);
    }

    #[test]
    fn an_edit_made_elsewhere_after_a_delete_brings_the_chapter_back() {
        use chrono::{Duration, Utc};
        let dir = tempfile::tempdir().unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let t0 = Utc::now() - Duration::hours(3);
        let mut a = Log::open(dir.path(), "a").unwrap();
        a.append_at(Event::CardAdded { key: "io/D1".into(), kind: "drill".into(), item: "q?".into(), tags: vec![], source: None }, t0).unwrap();
        // This computer deletes; the other, not knowing, edits a topic an hour later.
        a.append_at(Event::ChapterRemoved { chapter: "io".into(), removed: true }, t0 + Duration::hours(1)).unwrap();
        let mut b = Log::open(dir.path(), "b").unwrap();
        b.append_at(Event::CardEdited { key: "io/D1".into(), item: "q, reworded?".into(), tags: vec![] }, t0 + Duration::hours(2)).unwrap();
        let merged = State::replay(&Log::open(dir.path(), "a").unwrap().events, &sched);
        assert!(merged.removed.is_empty(), "the later edit wins");
        assert_eq!(merged.live_cards().count(), 1);
        // An edit from before the delete does not undo it.
        let dir = tempfile::tempdir().unwrap();
        let mut a = Log::open(dir.path(), "a").unwrap();
        a.append_at(Event::CardAdded { key: "io/D1".into(), kind: "drill".into(), item: "q?".into(), tags: vec![], source: None }, t0).unwrap();
        a.append_at(Event::ChapterRemoved { chapter: "io".into(), removed: true }, t0 + Duration::hours(2)).unwrap();
        let mut b = Log::open(dir.path(), "b").unwrap();
        b.append_at(Event::CardEdited { key: "io/D1".into(), item: "q, reworded?".into(), tags: vec![] }, t0 + Duration::hours(1)).unwrap();
        let merged = State::replay(&Log::open(dir.path(), "a").unwrap().events, &sched);
        assert!(merged.removed.contains_key("io"));
    }

    #[test]
    fn two_computers_rename_the_same_book_and_the_later_one_wins() {
        use chrono::{Duration, Utc};
        let dir = tempfile::tempdir().unwrap();
        let sched = Scheduler::new(&Config::default()).unwrap();
        let t0 = Utc::now() - Duration::hours(3);
        let mut a = Log::open(dir.path(), "a").unwrap();
        a.append_at(Event::ChapterPlaced { chapter: "io".into(), path: "OS".into() }, t0).unwrap();
        a.append_at(Event::ShelfMoved { from: "OS".into(), to: "Operating Systems".into() }, t0 + Duration::hours(1)).unwrap();
        let mut b = Log::open(dir.path(), "b").unwrap();
        b.append_at(Event::ShelfMoved { from: "OS".into(), to: "Systems".into() }, t0 + Duration::hours(2)).unwrap();
        let merged = State::replay(&Log::open(dir.path(), "b").unwrap().events, &sched);
        // The later rename is of the same book under its newer name: one book, nothing left behind.
        assert_eq!(merged.place_of("io"), "Systems");
        assert_eq!(merged.shelf_paths().len(), 1);
        let shown = rows(&merged, &[("io".to_string(), "IO".to_string())]);
        assert_eq!(shown.iter().filter(|r| r.kind == Kind::Chapter).count(), 1);
        // Both computers reach the same tree from the same log.
        let again = State::replay(&Log::open(dir.path(), "a").unwrap().events, &sched);
        assert_eq!(rows(&again, &[("io".to_string(), "IO".to_string())]), shown);
    }
}
