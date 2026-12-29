//! Shared app state: one `App` handle of signals, given to every component.

use std::time::Instant;

use chrono::Utc;
use dioxus::core::Task;
use dioxus::prelude::*;
use forge_core::answer::Sheet;
use forge_core::cards;
use forge_core::config::{Config, Local, Workspace};
use forge_core::events::{Event, Grade, Log};
use forge_core::mastery;
use forge_core::state::{MasteryRule, Scheduler, State};
use forge_core::tutor::{GoalProposal, Tutor};

use crate::nvim::NvimClient;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Mastery,
    Answer,
    Tutor,
    Excerpt,
    Cards,
    Goals,
    Today,
    Home,
    Vimrc,
    Todo,
    Confusions,
}

impl Pane {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mastery => "Topics",
            Self::Answer => "Answer",
            Self::Tutor => "Tutor",
            Self::Excerpt => "Excerpt",
            Self::Cards => "Anki",
            Self::Goals => "Goals",
            Self::Today => "Today",
            Self::Home => "Chapters",
            Self::Vimrc => "Vim settings",
            Self::Todo => "To do",
            Self::Confusions => "Confusions",
        }
    }
    pub const fn is_side(self) -> bool {
        matches!(self, Self::Excerpt | Self::Cards | Self::Goals | Self::Today | Self::Home | Self::Vimrc | Self::Todo | Self::Confusions)
    }
    /// Element that takes keyboard focus for this pane.
    pub const fn dom_id(self) -> &'static str {
        match self {
            Self::Mastery => "ed-mastery",
            Self::Answer => "ed-answer",
            Self::Tutor => "prompt",
            Self::Cards => "ed-cards",
            Self::Excerpt => "side-excerpt",
            Self::Goals => "side-goals",
            Self::Home => "side-home",
            Self::Vimrc => "ed-vimrc",
            Self::Todo => "ed-todo",
            Self::Confusions => "ed-confusions",
            Self::Today => "side-today",
        }
    }
}

/// How the window is laid out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// Topics, answer and tutor side by side.
    Study,
    /// Writing topics beside the book: the editor above, the command line below.
    Mastery,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    User,
    Tutor,
    Note,
    Error,
    Question,
    Grade(Grade),
}

/// One block in the tutor log.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub kind: Kind,
    pub label: String,
    pub text: String,
    pub html: String,
    /// Still streaming.
    pub live: bool,
}

/// The question on the sheet.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Question {
    pub key: String,
    pub text: String,
    pub form: String,
    pub mode: String,
    /// A hint or a look at the excerpt came before the answer.
    pub aided: bool,
    /// The learner grades this one (a build task, or no tutor available).
    pub self_graded: bool,
    /// Drawn from several chapters at once: which one is not said until the
    /// answer is in, so telling where it belongs is part of the recall.
    pub mixed: bool,
    pub started: Instant,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pending {
    pub q: Question,
    pub answer: String,
    pub feedback: String,
    pub suggested: Option<Grade>,
    pub follow_up: String,
    pub follow_form: String,
    pub confidence: Option<u8>,
    pub seconds: u32,
    /// This is the follow-up's answer waiting for its grade, not the topic's own.
    pub elaboration: bool,
}

/// Where the session is. Every phase says what the next keystroke means.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Phase {
    Idle,
    /// The tutor is working.
    Busy,
    /// A question is on the sheet, waiting for the written answer.
    Awaiting(Question),
    /// Answer captured; one key for how sure, before any feedback.
    Confidence(Question, Sheet, u32),
    /// Feedback shown; one key for the grade of record.
    Grading(Pending),
    /// Passed; waiting for the learner's elaboration, typed in the prompt.
    Elaborating(Pending),
    /// A closed-book brain dump is on the sheet.
    Dumping { chapter: String, scope: String, started: Instant },
    /// Dump handed in; one key for how much the learner thinks they got.
    DumpPredict { chapter: String, scope: String, dump: String, seconds: u32 },
    /// The next line typed is the API key (masked, never logged).
    AwaitKey,
    /// The tutor proposed cards for a goal; Enter saves it.
    GoalDraft { outcome: String, proposal: GoalProposal },
}

#[derive(Clone, Copy)]
pub struct App {
    pub ws: Signal<Workspace>,
    pub cfg: Signal<Config>,
    pub log: Signal<Log>,
    pub state: Signal<State>,
    pub chapter: Signal<Option<String>>,
    /// The excerpt pane is in edit mode.
    pub excerpt_edit: Signal<bool>,
    pub ed_excerpt: Signal<Option<NvimClient>>,
    pub side: Signal<Option<Pane>>,
    pub focus: Signal<Pane>,
    pub prev_focus: Signal<Pane>,
    /// The full-window Home page: the chapters list with a small tutor below it,
    /// and no other panes. Set when the Chapters view is shown on its own.
    pub home: Signal<bool>,
    pub zoom: Signal<bool>,
    pub palette: Signal<bool>,
    pub feed: Signal<Vec<Entry>>,
    pub phase: Signal<Phase>,
    /// Keys asked this session, oldest first.
    pub recent: Signal<Vec<String>>,
    /// The command an empty Enter repeats.
    pub last_cmd: Signal<String>,
    pub input: Signal<String>,
    pub message: Signal<String>,
    pub sync_state: Signal<String>,
    pub mode: Signal<String>,
    pub ed_left: Signal<Option<NvimClient>>,
    pub ed_answer: Signal<Option<NvimClient>>,
    pub ed_cards: Signal<Option<NvimClient>>,
    pub cards_text: Signal<String>,
    pub cards_line: Signal<usize>,
    pub api_key: Signal<Option<String>>,
    pub task: Signal<Option<Task>>,
    /// Bumped when files on disk change under a rendered pane.
    pub version: Signal<u64>,
    pub dirty: Signal<u64>,
    pub syncing: Signal<bool>,
    pub layout: Signal<Layout>,
    pub ed_vimrc: Signal<Option<NvimClient>>,
    pub ed_todo: Signal<Option<NvimClient>>,
    /// The to-do list as the editor holds it.
    pub todo_text: Signal<String>,
    /// The open chapter's confusions: their editor, and the text as it holds it.
    pub ed_confusions: Signal<Option<NvimClient>>,
    pub confusions_text: Signal<String>,
    /// A command is writing the confusions and will say what it did: the save itself stays quiet.
    pub confusions_quiet: Signal<bool>,
    /// The chapter and its confusions as last looked through for newly settled ones.
    pub confusions_base: Signal<(String, String)>,
    /// How many confusions each chapter still has open. Chapters with none are not in it.
    pub confused: Signal<std::collections::BTreeMap<String, usize>>,
    /// The chapter open before this one, for the back-and-forth key.
    pub prev_chapter: Signal<Option<String>>,
    /// The leader key was pressed: the which-key strip is up.
    pub leader: Signal<bool>,
    /// A message typed while the tutor was busy; sent when it finishes.
    pub queued: Signal<Option<String>>,
    /// The last grade given in this sitting: its record, and the answer it was for, so it can be taken back.
    pub graded: Signal<Option<(String, Pending)>>,
    /// The answer being graded was graded once already and taken back: its study time is on record.
    pub regrading: Signal<bool>,
    /// The question being chosen comes from a pool of several chapters.
    pub mixed: Signal<bool>,
    /// The learner asked for the next question with an answer in hand: it follows the grade by itself.
    pub then_next: Signal<bool>,
    /// The scope a drill last said was done for today, so that is said once and not at every question.
    pub drill_said: Signal<String>,
    /// A typed command is being carried out; the ones typed meanwhile wait here, in order.
    pub commanding: Signal<bool>,
    pub waiting: Signal<std::collections::VecDeque<String>>,
    /// Pane sizes in percent: left column, side column, tutor dock height.
    pub sizes: Signal<[f32; 3]>,
    /// Row to open in the Goals pane.
    pub goal_open: Signal<Option<String>>,
    /// Cursor line in the Topics editor.
    pub mastery_line: Signal<usize>,
    /// The Anki pane shows the list of cards (else the editor).
    pub cards_list: Signal<bool>,
    pub cards_filter: Signal<String>,
    /// The card selected in the list, by its position in the card file.
    pub cards_pick: Signal<Option<usize>>,
    /// Going through the cards that wait to be vetted, one by one.
    pub vetting: Signal<bool>,
    /// What the tutor suggested for a card, waiting to be taken or dropped.
    pub suggestion: Signal<Option<Suggestion>>,
    /// Links or steps the tutor proposed, until taken or dropped.
    pub proposal: Signal<Option<Proposal>>,
    /// Whether Anki answered the last time it was asked. `None` before the first try.
    pub anki_up: Signal<Option<bool>>,
    /// Log entries that take back the last move, rename or new book in the chapter tree.
    pub undo: Signal<Vec<Event>>,
}

/// What the tutor proposed for a chapter's topics, waiting to be taken or dropped. Nothing of it is written until taken.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Proposal {
    /// Links between topics, each with the line shown for it.
    Links { chapter: String, links: Vec<(forge_core::links::Link, String)> },
    /// Smaller questions leading up to the topic at `place` (1-based, in the order written).
    Steps { chapter: String, topic: String, steps: Vec<String> },
}

/// A tutor's suggestion for one card. Nothing of it is in the card until the learner takes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Suggestion {
    /// Position of the card in the card file.
    pub card: usize,
    pub front: String,
    pub back: String,
    pub quote: String,
}

pub fn render_md(text: &str) -> String {
    cards::render_untrusted(text)
}

/// Shown when the history holds records from a later version of the app.
pub const NEWER: &str = "Some of your history was written by a newer version of Mr. Forge Fire. Update to see it. Nothing is lost.";
const HELD: &str = "Books, sections and moves are held until you update: some of your history was written by a newer version of Mr. Forge Fire, and this copy cannot see all of the arrangement. Studying and saving work as usual. Nothing is lost.";

impl App {
    pub fn new(ws: Workspace) -> Self {
        let confused = ws.confused();
        let device = Local::device_id();
        let cfg = ws.config();
        let log = Log::open(&ws.log_dir(), &device).expect("the log folder must be readable");
        let sched = Scheduler::new(&cfg).or_else(|_| Scheduler::new(&Config::default())).expect("default FSRS parameters are valid");
        let mut state = State::replay(&log.events, &sched);
        state.no_text = ws.without_text();
        let chapter = Local::get("chapter").filter(|c| ws.mastery(c).exists() && !state.removed.contains_key(c)).or_else(|| ws.chapters().into_iter().find(|c| !state.removed.contains_key(c)));
        // Land on the Home page from the first frame when there is more than one
        // chapter, so it never flashes the study view first.
        let many = ws.chapters().len() > 1;
        Self {
            cards_text: Signal::new(std::fs::read_to_string(ws.cards()).unwrap_or_default()),
            ws: Signal::new(ws),
            cfg: Signal::new(cfg),
            log: Signal::new(log),
            state: Signal::new(state),
            chapter: Signal::new(chapter),
            excerpt_edit: Signal::new(false),
            ed_excerpt: Signal::new(None),
            side: Signal::new(None),
            focus: Signal::new(if many { Pane::Home } else { Pane::Tutor }),
            prev_focus: Signal::new(Pane::Answer),
            home: Signal::new(many),
            zoom: Signal::new(false),
            palette: Signal::new(false),
            feed: Signal::new(Vec::new()),
            phase: Signal::new(Phase::Idle),
            recent: Signal::new(Vec::new()),
            last_cmd: Signal::new(String::new()),
            input: Signal::new(String::new()),
            message: Signal::new(String::new()),
            sync_state: Signal::new(String::new()),
            mode: Signal::new("normal".to_string()),
            ed_left: Signal::new(None),
            ed_answer: Signal::new(None),
            ed_cards: Signal::new(None),
            cards_line: Signal::new(1),
            api_key: Signal::new(None),
            task: Signal::new(None),
            version: Signal::new(0),
            dirty: Signal::new(0),
            syncing: Signal::new(false),
            layout: Signal::new(Layout::Study),
            ed_vimrc: Signal::new(None),
            ed_todo: Signal::new(None),
            todo_text: Signal::new(String::new()),
            ed_confusions: Signal::new(None),
            confusions_text: Signal::new(String::new()),
            confusions_quiet: Signal::new(false),
            confusions_base: Signal::new((String::new(), String::new())),
            confused: Signal::new(confused),
            prev_chapter: Signal::new(None),
            leader: Signal::new(false),
            queued: Signal::new(None),
            graded: Signal::new(None),
            regrading: Signal::new(false),
            mixed: Signal::new(false),
            drill_said: Signal::new(String::new()),
            then_next: Signal::new(false),
            commanding: Signal::new(false),
            waiting: Signal::new(std::collections::VecDeque::new()),
            sizes: Signal::new(
                Local::get("sizes")
                    .and_then(|t| {
                        let v: Vec<f32> = t.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                        <[f32; 3]>::try_from(v).ok()
                    })
                    .unwrap_or([42.0, 38.0, 42.0]),
            ),
            goal_open: Signal::new(None),
            mastery_line: Signal::new(1),
            cards_list: Signal::new(true),
            cards_filter: Signal::new(String::new()),
            cards_pick: Signal::new(None),
            vetting: Signal::new(false),
            suggestion: Signal::new(None),
            proposal: Signal::new(None),
            anki_up: Signal::new(None),
            undo: Signal::new(Vec::new()),
        }
    }

    pub fn sched(&self) -> Scheduler {
        Scheduler::new(&self.cfg.peek()).or_else(|_| Scheduler::new(&Config::default())).expect("default FSRS parameters are valid")
    }

    pub fn rule(&self) -> MasteryRule {
        MasteryRule::from_config(&self.cfg.peek())
    }

    /// Append to the log and fold into the derived state.
    /// Returns the new record's id, or `None` if nothing was written.
    pub fn record(&self, event: Event) -> Option<String> {
        // The one way into the log: while the arrangement is held, nothing that
        // changes it gets written, whichever path asked.
        if self.tree_held() && matches!(event, Event::Shelf { .. } | Event::ShelfMoved { .. } | Event::ChapterPlaced { .. } | Event::Ordered { .. }) {
            return None;
        }
        let sched = self.sched();
        let (mut log, mut state, mut dirty) = (self.log, self.state, self.dirty);
        let appended = log.write().append(event);
        match appended {
            Ok(env) => {
                state.write().apply(&env, &sched);
                *dirty.write() += 1;
                Some(env.id)
            }
            Err(e) => {
                self.error(&format!("Could not write to the log: {e:#}"));
                None
            }
        }
    }

    /// Work the schedule out again from the whole history (after a review was taken back).
    pub fn replay(&self) {
        let mut state = self.state;
        let mut next = State::replay(&self.log.peek().events, &self.sched());
        next.no_text.clone_from(&state.peek().no_text);
        state.set(next);
    }

    /// Re-read everything from disk (after a sync or an import).
    pub fn reload(&self) {
        let ws = self.ws.peek().clone();
        let (mut cfg, mut log, mut state, mut version) = (self.cfg, self.log, self.state, self.version);
        cfg.set(ws.config());
        let had = { let log = self.log.peek(); (log.newer, log.damaged) };
        match Log::open(&ws.log_dir(), &Local::device_id()) {
            Ok(fresh) => {
                let mut next = State::replay(&fresh.events, &self.sched());
                // The pair is checked again on whatever arrived: topics without their text are not asked.
                next.no_text = ws.without_text();
                state.set(next);
                log.set(fresh);
                self.refresh_confused();
                self.history_notice(had.0, had.1);
            }
            Err(e) => self.error(&format!("Could not read the log: {e:#}")),
        }
        *version.write() += 1;
    }

    /// Say what the history holds that this copy cannot use, when that is more
    /// than was already said. History from a later version is not damage.
    pub fn history_notice(&self, said_newer: usize, said_damaged: usize) {
        let (newer, damaged) = { let log = self.log.peek(); (log.newer, log.damaged) };
        if newer > said_newer {
            self.error(NEWER);
        }
        if damaged > said_damaged {
            self.error(&format!(
                "{damaged} {} of study history {} damaged on disk and {} skipped. {} left in place, and everything else is intact; `/verify` shows the counts.",
                if damaged == 1 { "record" } else { "records" },
                if damaged == 1 { "is" } else { "are" },
                if damaged == 1 { "was" } else { "were" },
                if damaged == 1 { "It is" } else { "They are" },
            ));
        }
    }

    /// With history from a later version on disk, this copy does not know the
    /// whole arrangement of books and sections, so it does not change it.
    pub fn tree_held(&self) -> bool {
        self.log.peek().newer > 0
    }

    /// The same, said out loud: for an action the learner asked for.
    pub fn tree_refused(&self) -> bool {
        let held = self.tree_held();
        if held {
            self.error(HELD);
        }
        held
    }

    pub fn push(&self, kind: Kind, label: &str, text: &str) -> usize {
        let mut feed = self.feed;
        let mut feed = feed.write();
        feed.push(Entry { kind, label: label.to_string(), text: text.to_string(), html: render_md(text), live: false });
        feed.len() - 1
    }

    pub fn note(&self, text: &str) {
        self.push(Kind::Note, "", text);
    }

    pub fn error(&self, text: &str) {
        self.push(Kind::Error, "", text);
    }

    /// A short line in the status bar, replaced by the next one.
    pub fn say(&self, text: &str) {
        let mut message = self.message;
        message.set(text.to_string());
    }

    pub fn set_phase(&self, phase: Phase) {
        let mut p = self.phase;
        p.set(phase);
    }

    /// Go to the full Home page: the chapters on top, a small tutor below, and
    /// no other panes (`/home`, Alt+0). `/chapters` instead opens the chapters
    /// as a side pane beside your work.
    pub fn go_home(&self) {
        let (mut home, mut side) = (self.home, self.side);
        if side.peek().is_some() {
            side.set(None);
        }
        if !*home.peek() {
            home.set(true);
        }
        self.focus(Pane::Home);
    }

    /// Leave the full Home page for the working panes, when a command asks for them.
    pub fn leave_home(&self) {
        let mut home = self.home;
        if *home.peek() {
            home.set(false);
        }
    }

    pub fn focus(&self, pane: Pane) {
        // Numbered, so that of two requests made in a row the later one wins however they arrive.
        static ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        // A pane the current mode does not show hands over to the one that stands in for it.
        let pane = match (pane, *self.layout.peek()) {
            (Pane::Mastery, Layout::Study) => Pane::Answer,
            (Pane::Answer, Layout::Mastery) => Pane::Tutor,
            // Editing shows one half at a time: while the chapter text is up, it stands in for the topics.
            (Pane::Mastery, Layout::Mastery) if self.text_half() => Pane::Excerpt,
            _ => pane,
        };
        let (mut focus, mut prev, mut side, mut home) = (self.focus, self.prev_focus, self.side, self.home);
        // The full Home page (chapters above, a small tutor below) is the opening
        // view. Once you have left it, asking for the chapters again (/chapters)
        // shows them as a side pane instead of taking over the window.
        if pane == Pane::Home {
            if !*home.peek() && *side.peek() != Some(Pane::Home) {
                side.set(Some(Pane::Home));
            }
        } else if pane != Pane::Tutor {
            // The tutor belongs to the full Home page too, so moving into it keeps
            // the page; any other pane leaves it.
            if *home.peek() {
                home.set(false);
            }
            if pane.is_side() && *side.peek() != Some(pane) {
                side.set(Some(pane));
            }
        }
        let current = *focus.peek();
        if current != pane {
            prev.set(current);
            focus.set(pane);
        }
        // The element may be mounted by this very change, so retry briefly.
        let id = match pane {
            Pane::Excerpt if *self.excerpt_edit.peek() => "ed-excerpt",
            Pane::Cards if self.suggestion.peek().is_some() => "card-suggestion",
            Pane::Cards if *self.cards_list.peek() => "cards-list",
            _ => pane.dom_id(),
        };
        let n = ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        document::eval(&format!("window.forgeFocus && window.forgeFocus({id:?}, {n})"));
    }

    /// The keyboard is never left in a pane that is no longer shown: a side pane that
    /// closed, the answer sheet while editing, the topics while studying.
    pub fn lost_focus(&self) -> bool {
        // On the Home page only the chapters and the tutor below hold focus.
        if *self.home.peek() {
            return !matches!(*self.focus.peek(), Pane::Home | Pane::Tutor);
        }
        let (focus, side, layout) = (*self.focus.peek(), *self.side.peek(), *self.layout.peek());
        (focus.is_side() && side != Some(focus))
            || (focus == Pane::Answer && layout == Layout::Mastery)
            || (focus == Pane::Mastery && (layout == Layout::Study || self.text_half()))
    }

    pub fn mend_focus(&self) {
        if self.lost_focus() {
            // The pane you write in stands in for the one that went: the topics while editing, the answer while
            // studying (`focus` picks whichever of the two the mode shows).
            self.focus(Pane::Mastery);
        }
    }

    /// Editing, with the chapter text on top instead of the topics.
    pub fn text_half(&self) -> bool {
        *self.layout.peek() == Layout::Mastery && *self.side.peek() == Some(Pane::Excerpt) && *self.excerpt_edit.peek()
    }

    pub fn close_side(&self) {
        let mut side = self.side;
        let was = side.peek().is_some_and(|p| p == *self.focus.peek());
        side.set(None);
        if was {
            self.focus(Pane::Tutor);
        }
    }

    /// Every editor that is running right now.
    pub fn editors(&self) -> Vec<NvimClient> {
        [self.ed_left, self.ed_answer, self.ed_cards, self.ed_excerpt, self.ed_vimrc, self.ed_todo, self.ed_confusions].iter().filter_map(|e| Self::live(*e)).collect()
    }

    /// The editor of a pane, if it is running. A pane that was closed leaves none: its file is then worked on directly.
    pub fn live(editor: Signal<Option<NvimClient>>) -> Option<NvimClient> {
        editor.peek().clone().filter(super::nvim::NvimClient::alive)
    }

    /// Every version of every text ever saved. It lives in the data folder, so it syncs.
    pub fn history(&self) -> forge_core::safe::History {
        forge_core::safe::History::new(self.ws.peek().root.join("history"), &Local::device_id())
    }

    /// Where the daily backups go: apart from the data folder, so losing one does not lose the other.
    pub fn backup_dir(&self) -> std::path::PathBuf {
        let root = self.ws.peek().root.clone();
        // A data folder named by hand (tests, a second profile) keeps its backups beside it.
        if std::env::var_os("FORGE_DATA").is_some() {
            return root.with_file_name("backups");
        }
        dirs::data_dir().unwrap_or_else(|| root.clone()).join("mr_forge_fire-backups")
    }

    /// Keep the chapter as it is now in the local history: its topics and its
    /// text under one moment, so an earlier version brings both back.
    pub fn keep_history(&self, chapter: &str, note: &str) {
        let (ws, at) = (self.ws.peek().clone(), Utc::now());
        if let Ok(text) = std::fs::read_to_string(ws.mastery(chapter)) {
            let _ = self.history().keep(&topics_name(chapter), &text, note, at);
        }
        if ws.has_text(chapter) {
            if let Ok(text) = std::fs::read_to_string(ws.excerpt(chapter)) {
                let _ = self.history().keep(&text_name(chapter), &text, note, at);
            }
        }
        if let Ok(text) = std::fs::read_to_string(ws.confusions(chapter)) {
            let _ = self.history().keep(&confusions_name(chapter), &text, note, at);
        }
    }

    /// Look at the files again: which chapters have confusions still open.
    pub fn refresh_confused(&self) {
        let now = self.ws.peek().confused();
        let mut confused = self.confused;
        if *confused.peek() != now {
            confused.set(now);
        }
    }

    /// How many confusions a chapter still has open.
    pub fn open_confusions(&self, chapter: &str) -> usize {
        self.confused.peek().get(chapter).copied().unwrap_or(0)
    }

    /// Keep only the chapter text, when it alone was saved.
    pub fn keep_text_history(&self, chapter: &str, note: &str) {
        let ws = self.ws.peek().clone();
        if ws.has_text(chapter) {
            if let Ok(text) = std::fs::read_to_string(ws.excerpt(chapter)) {
                let _ = self.history().keep(&text_name(chapter), &text, note, Utc::now());
            }
        }
    }

    /// Look at the files again: which chapters have no text to check their topics against.
    pub fn refresh_text(&self) {
        let now = self.ws.peek().without_text();
        let mut state = self.state;
        if state.peek().no_text != now {
            state.write().no_text = now;
        }
        self.refresh_confused();
    }

    /// Which half of the chapter is missing, if any.
    pub fn needs(&self, chapter: &str) -> Option<&'static str> {
        let ws = self.ws.peek();
        if !ws.has_text(chapter) {
            return Some("needs text");
        }
        let topics = std::fs::read_to_string(ws.mastery(chapter)).map_or(0, |t| forge_core::mastery::parse(&t).topics.len());
        (topics == 0).then_some("needs topics")
    }

    /// Still being written: its topics are not asked.
    pub fn is_wip(&self, chapter: &str) -> bool {
        self.state.peek().wip.contains(chapter)
    }

    /// Switch layout, and remember it for this chapter.
    /// Switch between studying (answer and tutor) and editing (topics beside
    /// the chapter text), and remember it for this chapter.
    pub fn set_layout(&self, to: Layout) {
        self.apply_layout(to);
        if let Some(c) = self.chapter.peek().clone() {
            Local::set(&format!("layout-{c}"), if to == Layout::Mastery { "mastery" } else { "study" });
        }
    }

    /// Editing shows the topics or the chapter text above the tutor; studying
    /// puts both away, so nothing on screen gives the answer.
    pub fn apply_layout(&self, to: Layout) {
        let (mut layout, mut side, mut editing, mut version) = (self.layout, self.side, self.excerpt_edit, self.version);
        let was = *layout.peek();
        if was != to {
            layout.set(to);
        }
        match to {
            // Editing is two panes: what you write on top, the tutor below. The topics come
            // first; `/excerpt` puts the chapter text there instead. Text open for reading closes.
            Layout::Mastery => {
                if *side.peek() == Some(Pane::Excerpt) && !*editing.peek() {
                    side.set(None);
                }
            }
            // Reading the text while studying is the learner's own choice and is left alone.
            Layout::Study if was == Layout::Study => {}
            Layout::Study => {
                if *side.peek() == Some(Pane::Excerpt) {
                    side.set(None);
                }
                if *editing.peek() {
                    editing.set(false);
                    *version.write() += 1;
                }
            }
        }
    }

    /// Grow or shrink one of the three adjustable sizes, within sane limits.
    pub fn resize(&self, which: usize, to: f32) {
        let mut sizes = self.sizes;
        let (lo, hi) = [(18.0, 70.0), (20.0, 60.0), (20.0, 75.0)][which];
        sizes.write()[which] = to.clamp(lo, hi);
        let s = *sizes.peek();
        Local::set("sizes", &format!("{:.1} {:.1} {:.1}", s[0], s[1], s[2]));
    }

    /// A chapter's title as the learner wrote it.
    /// The chapters there are; the Removed list is left out.
    pub fn chapters(&self) -> Vec<String> {
        let state = self.state.peek();
        self.ws.peek().chapters().into_iter().filter(|c| !state.removed.contains_key(c)).collect()
    }

    /// Every chapter with its title, as the tree wants them.
    pub fn titled(&self) -> Vec<(String, String)> {
        self.chapters().into_iter().map(|c| { let title = self.title(&c); (c, title) }).collect()
    }

    pub fn title(&self, chapter: &str) -> String {
        self.ws.peek().chapter_title(chapter)
    }

    pub fn tutor(&self) -> Option<Tutor> {
        self.api_key.peek().as_deref().and_then(|k| Tutor::new(k).ok())
    }

    /// Register the topics and goals the learner wrote for a chapter. Returns a summary if anything changed.
    pub fn sync_mastery(&self, chapter: &str) -> Option<String> {
        // Work in progress stays out of rotation until the learner says it is done.
        if self.is_wip(chapter) {
            return None;
        }
        let text = std::fs::read_to_string(self.ws.peek().mastery(chapter)).ok()?;
        let doc = mastery::parse(&text);
        let events = mastery::sync_events(&self.state.peek(), chapter, &doc);
        if events.is_empty() {
            return None;
        }
        let (mut added, mut edited, mut retired) = (0, 0, 0);
        for event in events {
            match &event {
                Event::CardAdded { .. } => added += 1,
                Event::CardEdited { .. } => edited += 1,
                Event::CardRetired { .. } => retired += 1,
                _ => {}
            }
            self.record(event);
        }
        let mut parts = Vec::new();
        for (n, word) in [(added, "new"), (edited, "updated"), (retired, "removed")] {
            if n > 0 {
                parts.push(format!("{n} {word}"));
            }
        }
        Some(format!("Topics: {}", parts.join(", ")))
    }

    pub fn today_done(&self) -> (usize, usize) {
        let now = Utc::now();
        let today = forge_core::state::local_date(now);
        let state = self.state.read();
        let graph = forge_core::method::Graph::build(&state);
        let due = state.live_cards().filter(|c| c.kind == "drill" && graph.is_due(&state, c, now)).count();
        let done = state
            .cards
            .values()
            .flat_map(|c| c.history.iter())
            .filter(|p| forge_core::state::local_date(p.at) == today)
            .count();
        (due, done)
    }
}

/// History name of a chapter's topics.
pub fn text_name(chapter: &str) -> String {
    format!("chapters/{chapter}/EXCERPT.md")
}

pub fn confusions_name(chapter: &str) -> String {
    format!("chapters/{chapter}/{}", forge_core::confusions::NAME)
}

pub fn topics_name(chapter: &str) -> String {
    format!("chapters/{chapter}/MASTERY.md")
}

/// Tests name a keyring entry of their own, so they never see the real key.
fn keyring_service() -> String {
    std::env::var("FORGE_KEYRING_SERVICE").unwrap_or_else(|_| "mr_forge_fire".to_string())
}
const KEYRING_USER: &str = "anthropic_api_key";

/// The API key: the environment wins, then the OS keyring. Never the data folder.
pub fn load_key() -> Option<String> {
    if let Ok(key) = std::env::var("ANTHROPIC_API_KEY") {
        if !key.trim().is_empty() {
            return Some(key.trim().to_string());
        }
    }
    keyring::Entry::new(&keyring_service(), KEYRING_USER).ok()?.get_password().ok().filter(|k| !k.is_empty())
}

pub fn store_key(key: &str) -> anyhow::Result<()> {
    let entry = keyring::Entry::new(&keyring_service(), KEYRING_USER)?;
    if key.is_empty() {
        let _ = entry.delete_credential();
    } else {
        entry.set_password(key)?;
    }
    Ok(())
}

pub fn host_name() -> String {
    std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(Local::device_id)
}
