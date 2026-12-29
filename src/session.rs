//! The study loop: slash commands, asking, grading, elaboration, cards, sync.

use std::fmt::Write as _;
use std::future::Future;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Utc;
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use forge_core::anki::Anki;
use forge_core::config::{excerpt_is_blank, slugify, Local};
use forge_core::drill::{self, Scope};
use forge_core::events::{Event, Grade, Review};
use forge_core::state::{local_date, Card};
use forge_core::tutor::Context;
use forge_core::cards::CardState;
use forge_core::{answer, cards, goals, import, mastery, sync, tree};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use crate::app::{host_name, store_key, topics_name, App, Kind, Layout, Pane, Pending, Phase, Question, Suggestion};
use forge_core::safe::write_atomic;

/// name, arguments, what it does. Shown by /help, the palette and the slash menu.
pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("/next", "[chapter]", "The next question: of the drill under way, or else this chapter's next topic in your order, asked a new way"),
    ("/drill", "[all | tag | chapter]", "A weighted-random topic: the more forgotten, the likelier"),
    ("/drill-code", "[all | tag | chapter]", "A drill with a small program to write and run yourself; topics not coded yet come first"),
    ("/drill goals", "[id]", "List goals, or drill one worst-first"),
    ("/goal", "<outcome> [= chapters or tags]", "Declare a goal: the tutor picks the cards, or `=` pools whole chapters or tags"),
    ("/goal delete", "<id>", "Remove a goal (its topics and history stay)"),
    ("/review", "", "What is due today across every chapter, interleaved"),
    ("/submit", "", "Hand in what is on the answer sheet"),
    ("/hint", "", "One nudge; the attempt then counts as aided"),
    ("/skip", "", "Drop the open question or follow-up without a grade"),
    ("/undo", "", "Take back the last thing done: a grade (you grade the answer again), or a move, rename or delete"),
    ("/dump", "[scope]", "Closed-book brain dump of a section, checked against the excerpt"),
    ("/card", "[words]", "Start an Anki card from the topic under the cursor, the open question, or the topic containing the words"),
    ("/card suggest", "", "The tutor suggests a Front and a Back from the chapter text; nothing changes until you take it (`/card front`, `/card back` for one side)"),
    ("/vet", "", "Go through the cards waiting to be read and approved; Alt+v vets the card you are on"),
    ("/send", "[all]", "Send the vetted card you are on to Anki; `all` sends every vetted card"),
    ("/anki", "[status | drill | sync]", "Your Anki cards: to vet, drafts, vetted, sent. `status` checks the connection and lists cards that keep lapsing in Anki; `drill` asks the topics those cards came from; `sync` has Anki sync with AnkiWeb"),
    ("/mastery", "[title]", "Editing: your topics beside the chapter text, commands below. A title starts or opens that chapter (`/edit` is the same)"),
    ("/text", "[title]", "Editing, with the cursor in the chapter text: paste or type what the topics are checked against"),
    ("/study", "", "Studying: just the answer sheet and the tutor"),
    ("/focus", "", "The pane you are in fills the window; again to return"),
    ("/wip", "", "Save this chapter as work in progress: its topics are not asked yet"),
    ("/done", "", "Save this chapter as finished: its topics go into rotation"),
    ("/history", "[number]", "Every saved version of this chapter, topics and text; a number brings that one back"),
    ("/verify", "", "Check that nothing is lost: every chapter, every kept version against its checksum, backups, sync"),
    ("/vimrc", "", "Edit your Vim settings; saving applies them to every editor"),
    ("/todo", "[something to do]", "Your to-do list in a pane; with words, adds them as an item (Alt+9)"),
    ("/confusions", "[what confuses you]", "What confuses you about this chapter, in a pane; with words, writes one down (Alt+8)"),
    ("/resolve", "<number> <what settles it>", "Settle a confusion in your own words; it comes back later as a topic"),
    ("/park", "<number>", "Set a confusion aside on purpose: it stays listed but no longer counts as open"),
    ("/reopen", "<number>", "A confusion that was settled or parked is open again"),
    ("/home", "", "The Home page: all chapters on top, the tutor below"),
    ("/open", "[chapter]", "Switch chapter (no name: pick from the list)"),
    ("/new", "<title>", "Create a chapter"),
    ("/chapters", "", "Open the chapters as a side pane beside your work"),
    ("/continue", "", "Pick up the chapter you were in: its next topic, or its editing if it is not finished"),
    ("/book", "<name>", "Make a book: chapters and sections go under it, and `/drill <name>` quizzes all of it"),
    ("/section", "<book>::<name>", "Make a section inside a book or another section; a bare name goes beside this chapter"),
    ("/move", "<book>[::<section>]", "File this chapter under a book or section"),
    ("/rename", "<title>", "Give this chapter another title; its topics and history stay"),
    ("/delete", "", "Take this chapter out: not asked, not listed, kept whole in `/removed`; `/undo` takes it straight back"),
    ("/removed", "[number]", "Deleted chapters; a number brings that one back with its history and schedule"),
    ("/export", "", "Everything you made in one archive, in your Downloads folder"),
    ("/paste", "[replace|add]", "Put the clipboard in as this chapter's text"),
    ("/excerpt", "[edit]", "Show the chapter text answers are checked against, or edit it"),
    ("/goals", "", "Goals and what is mastered"),
    ("/today", "", "Daily tracker"),
    ("/tag", "<tags | +label | -label>", "/tag +exam adds a label to this chapter (then /drill exam), /tag -exam takes it off. /tag OS::OSTEP::IO files the chapter there"),
    ("/tags", "", "Tags in use, with topic counts"),
    ("/sync", "", "Commit, pull and push progress now"),
    ("/reset", "", "Every pane back to normal, showing what is saved; nothing you typed is thrown away"),
    ("/remote", "<git url>", "Set where progress syncs to; on a new computer this brings your progress in"),
    ("/key", "[clear]", "Set the Anthropic API key (stored in the OS keyring), or remove it"),
    ("/import", "", "Bring over chapters, cards and history from BookDojo (opens a folder chooser)"),
    ("/set", "[name value]", "Settings: retention, pass-days, span-days, partial-is-lapse, model, deck, theme, auto-sync, auto-update"),
    ("/links", "[take|drop]", "The tutor suggests which topics build on which and which are easily confused; nothing is written until `/links take`"),
    ("/steps", "[words|take|drop]", "The tutor breaks the topic you just missed into smaller questions (questions only); `/steps take` adds them in front of it"),
    ("/fit", "[check|standard]", "Fit the schedule to your own history, kept only if it predicts you better; `check` shows how well it predicts now"),
    ("/stop", "", "Done with a drill, a goal or a review: it ends and says how today went; a written answer is graded first (also /exit, Alt+.)"),
    ("/clear", "", "Clear the tutor pane; the question in hand stays, and nothing recorded is touched"),
    ("/here", "", "What you can do right now, from where you are (Alt+?)"),
    ("/update", "", "Look for a newer version of the app and install it"),
    ("/help", "", "This list and the keys"),
];

const KEYS_HELP: &str = "**Keys** (Alt layer; everything else goes to Vim)\n\n\
`Alt+1` topics · `Alt+2` answer · `Alt+3` tutor prompt · `Alt+4` excerpt · `Alt+5` cards · `Alt+6` goals · `Alt+7` today · `Alt+8` confusions · `Alt+9` to do\n\n\
`Ctrl+h` `Ctrl+j` `Ctrl+k` `Ctrl+l` move between panes (from Vim normal mode and from lists; `Alt+` the same letters works everywhere) · `Alt+o` previous pane · `Alt+q` close side pane · `Alt+z` focus one pane\n\n\
`Alt+0` chapters · `Alt+b` previous chapter · `Alt+m` write topics beside the book / back · `Alt+w` save as work in progress · `Alt+f` finish the chapter\n\n\
`Alt+Enter` submit the answer (in Cards: send the card) · `Alt+n` /next · `Alt+d` /drill · `Alt+x` /drill-code · `Alt+r` /review · `Alt+c` /card · `Alt+t` /today\n\n\
`Alt+g` then `1`-`4` grade from anywhere · `Alt+.` stop the tutor · `Alt+e` next card problem · `Alt+p` palette · `Alt+/` slash command\n\n\
In the prompt: `Enter` sends, `Shift+Enter` newline, empty `Enter` repeats the last drill command, `1`-`4` answer a grade or confidence bar.\n\n\
In Vim: `:Forge <command>` runs any command, so your vimrc can map keys to them.";

/// One key of the leader layer: the key, what it does, and the command it runs.
pub type LeaderKey = (&'static str, &'static str, &'static str);

/// Run a future that outlives the component that started it.
/// The leader layer (`Alt+;`): groups of one-key actions, shown by which-key.
pub const LEADER: &[(&str, &[LeaderKey])] = &[
    ("Study", &[("n", "next", "/next"), ("d", "drill", "/drill"), ("D", "drill a tag or chapter", "/drill "), ("x", "coded drill", "/drill-code"), ("g", "goals drill", "/drill goals"), ("r", "review due", "/review"), ("u", "brain dump", "/dump"), ("h", "hint", "/hint"), ("s", "skip", "/skip"), ("S", "submit", "/submit")]),
    ("Chapters", &[("w", "choose chapter", "/home"), ("L", "tag this chapter", "/tag "), ("m", "write topics", "/mastery"), ("M", "write topics for…", "/mastery "), ("H", "earlier versions", "/history"), ("B", "previous chapter", "back"), ("N", "new chapter", "/new "), ("e", "excerpt", "/excerpt"), ("E", "edit excerpt", "/excerpt edit"), ("G", "declare goal", "/goal "), ("l", "tags", "/tags"), ("i", "import", "/import")]),
    ("Cards", &[("c", "card from this topic", "/card"), ("b", "tutor suggests", "/card suggest"), ("j", "vet this card", "/vet this"), ("J", "vet the waiting cards", "/vet"), ("a", "send to Anki", "/send"), ("A", "send all vetted", "/send all"), ("k", "Anki status", "/anki status")]),
    ("Panes", &[("o", "goals", "/goals"), ("t", "today", "/today"), ("C", "Anki cards", "/anki"), ("z", "zoom", "zoom"), ("q", "close side", "close")]),
    ("App", &[("p", "all commands", "palette"), ("y", "sync", "/sync"), ("R", "sync remote", "/remote "), ("K", "API key", "/key"), ("v", "settings", "/set"), ("V", "Vim settings", "/vimrc"), ("T", "light / dark", "theme"), ("X", "stop tutor", "/stop"), ("?", "help", "/help")]),
];

/// What Tab offers for the text typed at the prompt: `(completed text, shown as, what it is)`.
/// Command names first; after a command, what that command takes (chapters, tags, its own words).
pub fn complete(app: App, typed: &str) -> Vec<(String, String, String)> {
    let Some(rest) = typed.strip_prefix('/') else { return Vec::new() };
    let lower = typed.to_lowercase();
    let mut out: Vec<(String, String, String)> = Vec::new();
    // Still on the command itself (two-word commands such as `/drill goals` included).
    for (name, args, what) in COMMANDS {
        if name.starts_with(lower.trim_end()) && !(lower.ends_with(' ') && *name == lower.trim_end()) {
            out.push((format!("{name} "), format!("{name} {args}").trim_end().to_string(), what.to_string()));
        }
    }
    let Some((cmd, arg)) = rest.split_once(' ') else { return out };
    let typed_arg = arg.trim_start();
    let (cmd, arg) = (cmd.to_lowercase(), arg.trim_start().to_lowercase());
    // Closest first: a name that starts with what was typed, then one with a word that
    // starts with it, then one that has it anywhere, then one that has every typed word.
    let mut ranked: Vec<(u8, (String, String, String))> = Vec::new();
    // `done` is what is already settled before the word being typed (`/drill crypto fir`: `crypto`).
    let mut offer_after = |done: &str, arg: &str, word: &str, what: &str| {
        let low = word.to_lowercase();
        if low == arg {
            return;
        }
        let rank = if low.starts_with(arg) {
            0
        } else if low.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && w.starts_with(arg)) {
            1
        } else if low.contains(arg) {
            2
        } else if arg.split_whitespace().count() > 1 && arg.split_whitespace().all(|w| low.contains(w)) {
            3
        } else {
            return;
        };
        let text = if done.is_empty() { format!("/{cmd} {word}") } else { format!("/{cmd} {done} {word}") };
        if !ranked.iter().any(|(_, (t, ..)): &(u8, (String, String, String))| *t == text) {
            ranked.push((rank, (text, word.to_string(), what.to_string())));
        }
    };
    let mut offer = |word: &str, what: &str| offer_after("", &arg, word, what);
    let chapters = |offer: &mut dyn FnMut(&str, &str)| {
        for slug in app.chapters() {
            offer(&app.title(&slug), "chapter");
        }
    };
    let tags = |offer: &mut dyn FnMut(&str, &str)| {
        let state = app.state.peek();
        let mut seen = std::collections::BTreeSet::new();
        for c in state.live_cards().filter(|c| c.kind == "drill") {
            for t in c.tags.iter().filter(|t| !forge_core::method::is_link(t)) {
                // Every level of a tag can be drilled: os, os::ostep, os::ostep::io.
                let parts: Vec<&str> = t.split("::").collect();
                for n in 1..=parts.len() {
                    seen.insert(parts[..n].join("::"));
                }
            }
        }
        for t in seen {
            offer(&t, "tag");
        }
    };
    match cmd.as_str() {
        "open" | "mastery" => chapters(&mut offer),
        "drill" | "drill-code" => {
            // Books, sections, tags, chapters, a chapter inside its book: alone, or one after another.
            let state = app.state.peek();
            let titled = app.titled();
            let all = drill::targets(&state, &titled);
            for (word, what) in &all {
                offer(word, what);
            }
            drop(offer);
            // With something already named in full, the offers are for the word after it.
            let tokens: Vec<&str> = typed_arg.split_whitespace().collect();
            let open_end = typed_arg.ends_with(' ');
            let settled = (1..=tokens.len()).rev().filter(|n| *n < tokens.len() || open_end).find(|n| drill::names_in_full(&state, &titled, &tokens[..*n].join(" ")));
            if let Some(n) = settled {
                let done = tokens[..n].join(" ");
                let rest = tokens[n..].join(" ").to_lowercase();
                for (word, what) in all.iter().filter(|(w, _)| !w.eq_ignore_ascii_case(&done) && w != "all") {
                    offer_after(&done, &rest, word, what);
                }
            }
        }
        "dump" => {
            offer("all", "every chapter");
            tags(&mut offer);
            chapters(&mut offer);
        }
        "tag" => tags(&mut offer),
        "card" => [("suggest", "the tutor suggests a Front and a Back"), ("front", "the tutor suggests a Front"), ("back", "the tutor suggests a Back"), ("review", "the tutor says what is good and weak about the card as it stands")].iter().for_each(|(w, d)| offer(w, d)),
        "send" => offer("all", "every vetted card"),
        "anki" => [("status", "connection and cards that keep lapsing"), ("drill", "ask the topics whose cards keep lapsing in Anki"), ("sync", "have Anki sync with AnkiWeb")].iter().for_each(|(w, d)| offer(w, d)),
        "excerpt" => offer("edit", "change the chapter text"),
        "paste" => [("replace", "put the clipboard in place of the text that is there"), ("add", "put the clipboard after the text that is there")].iter().for_each(|(w, d)| offer(w, d)),
        "key" => offer("clear", "remove the stored key"),
        "links" | "steps" => [("take", "write what the tutor suggested into the topics"), ("drop", "forget what the tutor suggested")].iter().for_each(|(w, d)| offer(w, d)),
        "fit" => [("check", "how well the schedule predicts you now"), ("standard", "go back to the standard schedule")].iter().for_each(|(w, d)| offer(w, d)),
        "set" => ["retention", "pass-days", "span-days", "partial-is-lapse", "spread", "learn-steps", "relearn-steps", "model", "deck", "theme", "auto-sync", "auto-update"].iter().for_each(|w| offer(w, "setting")),
        _ => {}
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    out.extend(ranked.into_iter().map(|(_, o)| o));
    out.truncate(40);
    out
}

/// Names `run` also answers to, beside the ones in `COMMANDS`.
const ALIASES: &[&str] = &["/retrieval-practice", "/go", "/close", "/edit", "/chapter", "/discard", "/cards", "/exit", "/stuck", "/confused", "/settle"];

/// What Enter does with a line typed at the prompt.
#[derive(Debug, PartialEq, Eq)]
pub enum Settled {
    /// Run this (the line as typed, or the one command it can only be).
    Run(String),
    /// The one command it can be needs a word after it: put this in the prompt and wait.
    Fill(String),
    /// It could be several commands: these.
    Unsure(Vec<String>),
}

/// An unfinished command name that can only be one command is that command:
/// `/cha` is `/chapters`. One that could be several is not guessed.
pub fn enter(typed: &str) -> Settled {
    let line = typed.trim();
    let as_typed = || Settled::Run(typed.to_string());
    if !line.starts_with('/') || line.len() < 2 || line.contains(char::is_whitespace) {
        return as_typed();
    }
    let low = line.to_lowercase();
    if let Some((name, args, _)) = COMMANDS.iter().find(|(name, ..)| *name == low) {
        // A command that needs a word waits for it once; Enter again runs it as it is.
        return if args.starts_with('<') && !typed.ends_with(' ') { Settled::Fill(format!("{name} ")) } else { as_typed() };
    }
    if ALIASES.contains(&low.as_str()) {
        return as_typed();
    }
    // Two-word commands (`/drill goals`) are reached through their first word.
    let mut fits: Vec<(&str, &str)> = COMMANDS.iter().filter(|(name, ..)| !name.contains(' ') && name.starts_with(&low)).map(|(name, args, _)| (*name, *args)).collect();
    fits.dedup();
    match fits.as_slice() {
        [] => as_typed(),
        [(name, args)] if args.starts_with('<') => Settled::Fill(format!("{name} ")),
        [(name, _)] => Settled::Run(name.to_string()),
        many => Settled::Unsure(many.iter().map(|(name, _)| name.to_string()).collect()),
    }
}

/// As far as every offer agrees beyond what is typed: `/ch` with `/chapters` alone
/// gives `/chapters`, `/dr` with `/drill` and `/drill-code` gives `/drill`.
pub fn common(typed: &str, offers: &[(String, String, String)]) -> Option<String> {
    let first = offers.first()?.0.trim_end().to_string();
    let mut end = first.len();
    for (text, ..) in offers {
        let text = text.trim_end();
        end = end.min(first.char_indices().zip(text.chars()).take_while(|((_, a), b)| a.eq_ignore_ascii_case(b)).last().map_or(0, |((i, a), _)| i + a.len_utf8()));
    }
    let shared = first[..end].trim_end();
    (shared.len() > typed.len() && shared.to_lowercase().starts_with(&typed.to_lowercase())).then(|| shared.to_string())
}

pub fn go(app: App, fut: impl Future<Output = ()> + 'static) {
    let t = spawn_forever(fut);
    // While the tutor is streaming, that stream stays the one Alt+. stops.
    if *app.phase.peek() != Phase::Busy {
        let mut task = app.task;
        task.set(Some(t));
    }
}

/// Leave the question in hand, whatever stage it is at, so something else can start.
/// An answer the tutor has already read gets the grade it suggested (`/undo` takes it
/// back); anything earlier is set aside without a grade, and what was written is shown
/// once more so it is not gone.
async fn set_aside(app: App) {
    let phase = app.phase.peek().clone();
    match phase {
        Phase::Idle | Phase::Busy | Phase::AwaitKey => return,
        Phase::Grading(p) => match p.suggested {
            Some(g) => {
                // Something else was asked for: no follow-up to this answer is put in its way.
                let mut plain = p;
                plain.follow_up.clear();
                app.set_phase(Phase::Grading(plain));
                apply_grade(app, g);
                app.note(&format!("The answer in hand was graded **{}**, as the tutor suggested. `/undo` takes that back.", g.word()));
                return;
            }
            None => app.note("The answer in hand was left without a grade: it had none suggested."),
        },
        Phase::Awaiting(_) | Phase::Confidence(..) | Phase::Dumping { .. } | Phase::DumpPredict { .. } => {
            let written = read_sheet(app).await;
            let written = written.trim();
            if written.is_empty() {
                app.note("The open question was set aside without a grade. It comes round again.");
            } else {
                app.note(&format!("The open question was set aside without a grade. It comes round again. What you had written:\n\n{}", written.lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n")));
            }
        }
        Phase::Elaborating(_) | Phase::GoalDraft { .. } => {}
    }
    app.set_phase(Phase::Idle);
}

pub fn stop(app: App) {
    let mut task = app.task;
    if let Some(t) = task.write().take() {
        t.cancel();
    }
    let mut feed = app.feed;
    for e in feed.write().iter_mut() {
        e.live = false;
    }
    let mut syncing = app.syncing;
    syncing.set(false);
    if *app.phase.peek() == Phase::Busy {
        app.set_phase(Phase::Idle);
        app.say("stopped");
    }
}

/// Run a tutor call, streaming its text into one log entry.
async fn stream<T>(app: App, kind: Kind, label: &str, fut: impl Future<Output = Result<T>>, mut rx: UnboundedReceiver<String>) -> Result<T> {
    let idx = app.push(kind, label, "");
    let mut feed = app.feed;
    feed.write()[idx].live = true;
    let mut text = String::new();
    tokio::pin!(fut);
    let result = loop {
        tokio::select! {
            r = &mut fut => break r,
            Some(delta) = rx.recv() => {
                text.push_str(&delta);
                while let Ok(more) = rx.try_recv() {
                    text.push_str(&more);
                }
                let mut feed = feed.write();
                if let Some(e) = feed.get_mut(idx) {
                    e.text.clone_from(&text);
                    e.html = crate::app::render_md(&text);
                }
            }
        }
    };
    while let Ok(more) = rx.try_recv() {
        text.push_str(&more);
    }
    let mut feed = feed.write();
    if let Some(e) = feed.get_mut(idx) {
        e.live = false;
        e.text.clone_from(&text);
        e.html = crate::app::render_md(&text);
        if result.is_err() && text.is_empty() {
            feed.remove(idx);
        }
    }
    result
}

fn explain(e: &anyhow::Error) -> String {
    let text = format!("{e:#}");
    let lower = text.to_lowercase();
    let hint = if lower.contains("401") || lower.contains("authentication") || lower.contains("api key") {
        " The API key was rejected: set it again with `/key`."
    } else if lower.contains("429") || lower.contains("rate") {
        " Rate limited: wait a little and repeat the command."
    } else if lower.contains("connect") || lower.contains("dns") || lower.contains("network") || lower.contains("timed out") {
        " No connection to the API. Your answer is still on the sheet; you can grade it yourself with `1`-`4`."
    } else {
        ""
    };
    format!("Tutor error: {text}.{hint}")
}

fn context(app: App, card: &Card) -> Context {
    let ws = app.ws.peek().clone();
    let mut excerpt = std::fs::read_to_string(ws.excerpt(&card.chapter)).unwrap_or_default();
    if excerpt_is_blank(&excerpt) {
        excerpt.clear();
    }
    let history = card
        .history
        .iter()
        .rev()
        .take(5)
        .rev()
        .map(|p| format!("{}: {} ({})", local_date(p.at), p.grade.label(), p.form.as_deref().unwrap_or(&p.mode)))
        .collect();
    Context {
        model: app.cfg.peek().model.clone(),
        excerpt,
        chapter_title: ws.chapter_title(&card.chapter),
        topic: card.item.clone(),
        history,
        form: String::new(),
        // What the learner says still confuses them here: the tutor aims at it and points to the text.
        open_confusions: std::fs::read_to_string(ws.confusions(&card.chapter)).map_or_else(|_| Vec::new(), |t| forge_core::confusions::open(&t)),
    }
}

async fn write_sheet(app: App, text: &str) {
    let path = app.ws.peek().answer();
    let client = App::live(app.ed_answer);
    match client {
        Some(c) => {
            let _ = c.command("stopinsert").await;
            if c.set_text(text).await.is_err() {
                if let Err(e) = write_atomic(&path, text) {
                    app.error(&format!("Could not prepare the answer sheet: {e:#}"));
                }
                let _ = c.reload().await;
            }
            let _ = c.command("normal! gg").await;
        }
        None => {
            if let Err(e) = write_atomic(&path, text) {
                app.error(&format!("Could not prepare the answer sheet: {e:#}"));
            }
        }
    }
}

async fn read_sheet(app: App) -> String {
    let client = App::live(app.ed_answer);
    if let Some(c) = client {
        if let Ok(text) = c.text().await {
            let _ = c.save().await;
            return text;
        }
    }
    std::fs::read_to_string(app.ws.peek().answer()).unwrap_or_default()
}

const BUILD_NOTE: &str = "This one is done, not recalled, so **you grade it**. Start from a blank file, closed-book. Before running anything, write down what you expect to happen. Then on the sheet note: blank start? closed-book? prediction matched? tests passing (n of m)? anything looked up? Submit when done.";

/// Put one card's question on the sheet.
async fn ask_card(app: App, key: String, mode: &str, form: &str) {
    let Some(card) = app.state.peek().cards.get(&key).cloned() else {
        app.error(&format!("No card `{key}`."));
        app.set_phase(Phase::Idle);
        return;
    };
    // A question is answered from memory: editing, with its topics and text on screen, gives way to studying.
    if *app.layout.peek() == Layout::Mastery {
        if let Some(c) = App::live(app.ed_left) {
            let _ = c.command("stopinsert").await;
        }
        app.set_layout(Layout::Study);
    }
    // The excerpt stays shut while a question is open.
    if *app.side.peek() == Some(Pane::Excerpt) {
        app.close_side();
    }
    // A new question owes nothing to how the last one was handed in.
    let mut then_next = app.then_next;
    then_next.set(false);
    let code = form == "code";
    // In a coded drill the writing of code is the point, so the tutor still asks and reviews in words.
    let build = !code && (card.kind == "outcome" || mastery::is_build(&card.item));
    // Asked from a mix of chapters, the question does not say which one it is from.
    let mut mixed_now = app.mixed;
    let mixed = std::mem::take(&mut *mixed_now.write());
    let label = if mixed { format!("mixed · {mode}") } else { format!("{} · {mode}", app.title(&card.chapter)) };
    let mut self_graded = build;
    let form = form.to_string();
    let text = if let Some(tutor) = app.tutor().filter(|_| !build) {
        app.set_phase(Phase::Busy);
        let ctx = context(app, &card);
        let (tx, rx) = unbounded_channel();
        match stream(app, Kind::Question, &label, tutor.ask(&ctx, &form, &tx), rx).await {
            Ok(q) => q,
            Err(e) => {
                app.error(&explain(&e));
                app.push(Kind::Question, &label, &card.item);
                if code {
                    app.note(CODE_NOTE);
                }
                self_graded = true;
                card.item.clone()
            }
        }
    } else {
        app.push(Kind::Question, &label, &card.item);
        if build {
            app.note(BUILD_NOTE);
        }
        if code {
            app.note(CODE_NOTE);
        }
        self_graded = true;
        card.item.clone()
    };
    // A bullet asked as written is a plain recall, whatever form was intended.
    let form = if self_graded && !code { "recall".to_string() } else { form };
    write_sheet(app, "").await;
    let mut recent = app.recent;
    recent.write().push(key.clone());
    app.set_phase(Phase::Awaiting(Question {
        key,
        text,
        form,
        mode: mode.to_string(),
        mixed,
        aided: false,
        self_graded,
        started: Instant::now(),
    }));
    app.focus(Pane::Answer);
    app.say("");
}

/// Hand in the sheet.
pub async fn submit(app: App) {
    let phase = app.phase.peek().clone();
    match phase {
        Phase::Awaiting(q) => {
            let sheet = answer::parse(&read_sheet(app).await);
            let seconds = q.started.elapsed().as_secs().min(3600) as u32;
            app.focus(Pane::Tutor);
            if sheet.answer.is_empty() {
                app.note("The answer is empty. Keep writing and submit again, or press `1` to record a miss.");
                app.set_phase(Phase::Grading(Pending {
                    q,
                    answer: String::new(),
                    feedback: String::new(),
                    suggested: Some(Grade::Fail),
                    follow_up: String::new(),
                    follow_form: String::new(),
                    confidence: None,
                    seconds,
                    elaboration: false,
                }));
                return;
            }
            app.set_phase(Phase::Confidence(q, sheet, seconds));
            app.say("Handed in · how sure are you? 1-4, or Enter goes straight to the feedback");
        }
        Phase::Dumping { chapter, scope, started } => {
            let sheet = answer::parse(&read_sheet(app).await);
            app.focus(Pane::Tutor);
            let dump = sheet.answer;
            if dump.is_empty() {
                app.say("Nothing written yet");
                return;
            }
            app.set_phase(Phase::DumpPredict { chapter, scope, dump, seconds: started.elapsed().as_secs().min(3600) as u32 });
        }
        _ => app.say("Nothing to submit"),
    }
}

/// Prediction given (or skipped): check the dump against the excerpt.
async fn check_dump(app: App, predicted: Option<u8>) {
    let Phase::DumpPredict { chapter, scope, dump, seconds } = app.phase.peek().clone() else { return };
    let Some(tutor) = app.tutor() else {
        app.record(Event::Dump { chapter, scope, predicted, stuck: 0, missing: 0, wrong: 0 });
        app.record(Event::Time { mode: "dump".into(), seconds });
        app.set_phase(Phase::Idle);
        app.note("Without the tutor the dump is not checked. Open the excerpt (`Alt+4`) and mark what you missed yourself.");
        return;
    };
    app.set_phase(Phase::Busy);
    let ctx = Context {
        model: app.cfg.peek().model.clone(),
        excerpt: std::fs::read_to_string(app.ws.peek().excerpt(&chapter)).unwrap_or_default(),
        chapter_title: app.title(&chapter),
        ..Default::default()
    };
    let (tx, rx) = unbounded_channel();
    match stream(app, Kind::Tutor, "", tutor.check_dump(&ctx, &scope, &dump, &tx), rx).await {
        Ok((_, rec)) => {
            app.record(Event::Dump { chapter, scope, predicted, stuck: rec.stuck, missing: rec.missing, wrong: rec.wrong });
            app.record(Event::Time { mode: "dump".into(), seconds });
            let total = (rec.stuck + rec.missing + rec.wrong).max(1);
            let gap = predicted.map_or(String::new(), |p| format!(" You predicted {p}%."));
            app.note(&format!("Recalled {} of {total} idea units ({}%).{gap}", rec.stuck, rec.stuck * 100 / total));
            app.set_phase(Phase::Idle);
        }
        Err(e) => {
            app.error(&explain(&e));
            app.set_phase(Phase::DumpPredict { chapter, scope, dump, seconds });
        }
    }
}

/// An answer handed in by asking for the next question is graded at once: the app does not
/// stop to ask how sure the learner was, which looked as if nothing was happening.
async fn straight_to_feedback(app: App) {
    let phase = app.phase.peek().clone();
    match phase {
        Phase::Confidence(..) => confidence(app, None).await,
        Phase::DumpPredict { .. } => check_dump(app, None).await,
        _ => {}
    }
}

/// Confidence given (or skipped): now the feedback.
pub async fn confidence(app: App, value: Option<u8>) {
    let Phase::Confidence(q, sheet, seconds) = app.phase.peek().clone() else { return };
    let mut pending = Pending {
        q: q.clone(),
        answer: sheet.answer.clone(),
        feedback: String::new(),
        suggested: None,
        follow_up: String::new(),
        follow_form: String::new(),
        confidence: value,
        seconds,
        elaboration: false,
    };
    let card = app.state.peek().cards.get(&q.key).cloned();
    if let (Some(tutor), Some(card)) = (app.tutor(), card) {
        app.set_phase(Phase::Busy);
        let mut ctx = context(app, &card);
        ctx.form = q.form.clone();
        let (tx, rx) = unbounded_channel();
        match stream(app, Kind::Tutor, "", tutor.grade(&ctx, &q.text, &sheet.answer, &sheet.confusions, &tx), rx).await {
            Ok((feedback, rec)) => {
                pending.feedback = feedback;
                pending.follow_up = rec.elaboration_question.trim().to_string();
                pending.follow_form = rec.elaboration_form.trim().to_string();
                // A lookup is not retrieval, whatever the answer says.
                pending.suggested = if q.self_graded { None } else { Some(if q.aided && rec.grade.is_pass() { Grade::Partial } else { rec.grade }) };
                if !rec.worth_carding.trim().is_empty() {
                    app.note(&format!("Worth a card: *{}*. `/card` starts one.", rec.worth_carding.trim()));
                }
            }
            Err(e) => app.error(&explain(&e)),
        }
    }
    // Known is not yet fluent: a correct answer that took far longer than the
    // learner's usual is suggested as Hard. The learner still decides.
    let slow = forge_core::method::usual_seconds(&app.state.peek()).filter(|usual| forge_core::method::slow(pending.seconds, *usual));
    if let (Some(usual), Some(Grade::Pass | Grade::Easy)) = (slow, pending.suggested) {
        pending.suggested = Some(Grade::Partial);
        app.note(&format!("Right, but it took {} against your usual {}: Hard is suggested, so it comes back sooner. Your call.", clock(pending.seconds), clock(usual)));
    }
    if pending.feedback.is_empty() && !pending.answer.is_empty() {
        check_note(app, &q);
    }
    if let Some(g) = pending.suggested {
        // How it went, in one line that cannot be missed, under the feedback it sums up.
        let how = match g {
            Grade::Fail => "it missed the mark",
            Grade::Partial => "partly there",
            Grade::Pass => "right",
            Grade::Easy => "right, and with ease",
        };
        app.note(&format!("**The tutor's verdict: {}** · {how}. Enter accepts it; `1`-`4` gives your own.", g.word()));
        app.say(&format!("The tutor's verdict: {} · Enter accepts it · 1-4 gives your own", g.word()));
    }
    if pending.suggested.is_none() {
        app.say(&match slow {
            Some(usual) => format!("Your call: 1 Again · 2 Hard · 3 Good · 4 Easy · {} against your usual {}, so Hard if it was right", clock(pending.seconds), clock(usual)),
            None => "Your call: 1 Again · 2 Hard · 3 Good · 4 Easy".to_string(),
        });
    }
    app.set_phase(Phase::Grading(pending));
}

/// No tutor checked the answer: put the part of the chapter's own text that
/// bears on the question beside it, so the learner can see how it went.
fn check_note(app: App, q: &Question) {
    let Some(card) = app.state.peek().cards.get(&q.key).cloned() else { return };
    if q.form == "code" || card.kind != "drill" || mastery::is_build(&card.item) {
        return;
    }
    let text = std::fs::read_to_string(app.ws.peek().excerpt(&card.chapter)).unwrap_or_default();
    match drill::passage(&text, &card.item) {
        Some(found) => app.note(&format!(
            "No tutor checked this one, so check it yourself. From your text:\n\n{}\n\nDid your answer say that? Then grade it: `1` missed it · `2` partly · `3` got it · `4` easily.",
            found.lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n")
        )),
        None => app.note("No tutor checked this one, so check it yourself: `Alt+4` opens the chapter's text. Then grade it: `1` missed it · `2` partly · `3` got it · `4` easily."),
    }
}

fn due_text(card: &Card) -> String {
    let now = Utc::now();
    match card.due {
        // A retry: the minutes its grade key showed (it comes back a little after, as in Anki), counting down from there.
        Some(due) if card.step && (due - now).num_seconds() <= card.step_secs * 5 / 4 => {
            format!("back in {} min", ((due - now).num_seconds() + 59).div_euclid(60).clamp(1, (card.step_secs / 60).max(1)))
        }
        Some(due) => {
            let days = (local_date(due) - local_date(now)).num_days();
            match days {
                d if d <= 0 => "due again today".to_string(),
                1 => "next tomorrow".to_string(),
                d => format!("next in {d} days"),
            }
        }
        None => String::new(),
    }
}

/// The next question follows by itself when the learner had asked for it with an answer still in hand.
fn go_on(app: App) {
    let mut then_next = app.then_next;
    if !std::mem::take(&mut *then_next.write()) {
        return;
    }
    let last = app.last_cmd.peek().clone();
    if !last.is_empty() {
        run_quiet(app, last);
    }
}

/// The run of questions is over: Enter no longer goes on with it, and how today went is said.
fn end_run(app: App) {
    let mut last = app.last_cmd;
    last.set(String::new());
    let mut then_next = app.then_next;
    then_next.set(false);
    let mut said = app.drill_said;
    said.set(String::new());
    let (answered, right) = drill::tally(&app.state.peek(), Utc::now());
    if answered > 0 {
        app.note(&format!("**Stopped.** Today: {right} of {answered} answer{} right.{}", if answered == 1 { "" } else { "s" }, retention_line(app)));
    }
}

/// Measured retention beside its target, once there is enough to measure.
fn retention_line(app: App) -> String {
    let t = {
        let log = app.log.peek();
        let state = app.state.peek();
        forge_core::today::compute(&log.events, &state, &app.sched(), app.rule(), Utc::now())
    };
    t.true_retention.map_or_else(
        || format!(" Retention target {:.0}%.", t.desired_retention * 100.0),
        |r| format!(" Retention measured over the last 30 days: {:.0}% against a target of {:.0}%.", r * 100.0, t.desired_retention * 100.0),
    )
}

/// The learner's key is the grade of record.
pub fn apply_grade(app: App, grade: Grade) {
    let Phase::Grading(p) = app.phase.peek().clone() else { return };
    if p.elaboration {
        return apply_follow_up_grade(app, &p, grade);
    }
    // What the schedule expected of this answer, when it has come back after a day or more.
    let expected = {
        let state = app.state.peek();
        let now = Utc::now();
        state.cards.get(&p.q.key).filter(|c| !c.step && c.last_review.is_some_and(|at| local_date(at) < local_date(now))).and_then(|c| app.sched().recall(c, now))
    };
    let self_reported = p.q.self_graded || p.suggested.is_none();
    let id = app.record(Event::Review(Review {
        key: p.q.key.clone(),
        grade: Some(grade),
        mode: p.q.mode.clone(),
        form: Some(p.q.form.clone()),
        elaboration: false,
        self_reported,
        aided: p.q.aided,
        confidence: p.confidence,
        seconds: Some(p.seconds),
        question: p.q.text.clone(),
        answer: p.answer.clone(),
        feedback: p.feedback.clone(),
        imported: false,
        amends: None,
    }));
    let mut graded = app.graded;
    let counted = id.is_some();
    graded.set(id.map(|id| (id, p.clone())));
    if counted {
        // One thing can be taken back, the last one: now that is this grade.
        let mut undo = app.undo;
        undo.set(Vec::new());
    }
    // The time it took is recorded once, however often the grade is changed.
    let mut regrading = app.regrading;
    if !*regrading.peek() {
        app.record(Event::Time { mode: p.q.mode.clone(), seconds: p.seconds });
    }
    regrading.set(false);
    let state = app.state.peek();
    let card = state.cards.get(&p.q.key);
    let mut line = format!("**{}** · {}", grade.word(), card.map_or_default(due_text));
    if let Some(card) = card {
        let rule = app.rule();
        let days = card.pass_days();
        if card.spaced(rule) {
            line.push_str(" · proven on spaced days");
        } else if grade.is_pass() && !p.q.aided {
            let _ = write!(line, " · pass-day {days} of {}", rule.pass_days);
        }
    }
    if p.q.aided {
        line.push_str(" · aided, so it does not count toward mastery");
    }
    if p.suggested.is_some_and(|s| s != grade) {
        let _ = write!(line, " · tutor suggested {}", p.suggested.map_or_default(Grade::label));
    }
    if let Some(r) = expected {
        let _ = write!(line, " · recall was forecast at {:.0}%", r * 100.0);
    }
    let (answered, right) = drill::tally(&state, Utc::now());
    if answered > 0 {
        let _ = write!(line, " · today {right} of {answered} right");
    }
    drop(state);
    app.push(Kind::Grade(grade), "", &line);
    if grade.is_pass() && !p.follow_up.is_empty() {
        let form = if p.follow_form.is_empty() { "elaborate".to_string() } else { p.follow_form.clone() };
        app.push(Kind::Question, &format!("elaborate · {form}"), &p.follow_up);
        app.say("Answer the follow-up in the prompt, or /skip");
        app.set_phase(Phase::Elaborating(p));
    } else {
        app.set_phase(Phase::Idle);
        // A miss is where smaller questions help; said only when there is a tutor to ask.
        app.say(if grade == Grade::Fail && app.api_key.peek().is_some() { "Enter: next question · /steps breaks this one into smaller questions · /undo takes the grade back" } else { "Enter: next question · /undo takes the grade back" });
    }
    app.focus(Pane::Tutor);
    if matches!(&*app.phase.peek(), Phase::Idle) {
        go_on(app);
    }
}

/// Take back the grade just given, as if the answer had not been graded yet:
/// the schedule goes back to what it was and the grade buttons are up again.
/// The history keeps both the grade and the taking back.
pub fn undo_grade(app: App) {
    let Some((id, p)) = app.graded.peek().clone() else {
        return app.say("No grade to take back · it is the last grade of this sitting that can be");
    };
    if !matches!(&*app.phase.peek(), Phase::Idle | Phase::Elaborating(_)) {
        return app.say("Finish the open question first, or /skip it; then /undo takes the last grade back");
    }
    let written = app.record(Event::Review(Review { key: p.q.key.clone(), mode: p.q.mode.clone(), amends: Some(id), ..Default::default() }));
    if written.is_none() {
        return;
    }
    let mut graded = app.graded;
    graded.set(None);
    let mut regrading = app.regrading;
    regrading.set(true);
    app.replay();
    app.push(Kind::Note, "", "Grade taken back. The schedule is as it was before it; grade the answer again.");
    app.set_phase(Phase::Grading(p));
    app.say("Grade taken back · 1 Again · 2 Hard · 3 Good · 4 Easy");
    app.focus(Pane::Tutor);
}

async fn elaborate(app: App, text: String) {
    let Phase::Elaborating(p) = app.phase.peek().clone() else { return };
    let card = app.state.peek().cards.get(&p.q.key).cloned();
    let mut genuine = None;
    let mut feedback = String::new();
    if let (Some(tutor), Some(card)) = (app.tutor(), card) {
        app.set_phase(Phase::Busy);
        let ctx = context(app, &card);
        let (tx, rx) = unbounded_channel();
        match stream(app, Kind::Tutor, "", tutor.grade_elaboration(&ctx, &p.q.text, &p.answer, &p.follow_up, &text, &tx), rx).await {
            Ok((fb, rec)) => {
                genuine = Some(rec.genuine);
                feedback = fb;
            }
            Err(e) => app.error(&explain(&e)),
        }
    }
    // A follow-up is graded like any answer: the tutor's verdict is a suggestion, the grade is the learner's.
    let suggested = genuine.map(|g| if g { Grade::Pass } else { Grade::Partial });
    match suggested {
        Some(g) => app.note(&format!("**The tutor's verdict on the follow-up: {}**. Enter accepts it; `1`-`4` gives your own.", g.word())),
        None => app.note("No tutor checked the follow-up, so grade it yourself: `1` missed it · `2` partly · `3` got it · `4` easily."),
    }
    app.set_phase(Phase::Grading(Pending { answer: text, feedback, suggested, elaboration: true, ..p }));
    app.say("Grade the follow-up: 1 Again · 2 Hard · 3 Good · 4 Easy");
    app.focus(Pane::Tutor);
}

/// The grade of a follow-up. It is kept with the topic. A follow-up that was missed is a
/// miss on the topic, which comes back as after any miss; any other grade leaves the
/// topic's schedule as its own answer set it.
fn apply_follow_up_grade(app: App, p: &Pending, grade: Grade) {
    let id = app.record(Event::Review(Review {
        key: p.q.key.clone(),
        grade: Some(grade),
        mode: p.q.mode.clone(),
        form: Some(if p.follow_form.is_empty() { "why".into() } else { p.follow_form.clone() }),
        elaboration: true,
        self_reported: p.suggested.is_none(),
        question: p.follow_up.clone(),
        answer: p.answer.clone(),
        feedback: p.feedback.clone(),
        ..Default::default()
    }));
    let mut graded = app.graded;
    let counted = id.is_some();
    graded.set(id.map(|id| (id, p.clone())));
    if counted {
        let mut undo = app.undo;
        undo.set(Vec::new());
    }
    let mut regrading = app.regrading;
    regrading.set(false);
    let how = if grade == Grade::Fail {
        let state = app.state.peek();
        format!("a missed follow-up is a miss on the topic: {}", state.cards.get(&p.q.key).map_or_default(due_text))
    } else {
        "kept with the topic, whose schedule stays as your answer set it".to_string()
    };
    let mut line = format!("**Follow-up: {}** · {how}", grade.word());
    if p.suggested.is_some_and(|s| s != grade) {
        let _ = write!(line, " · tutor suggested {}", p.suggested.map_or_default(Grade::label));
    }
    app.push(Kind::Grade(grade), "", &line);
    app.set_phase(Phase::Idle);
    app.say("Enter: next question · /undo takes the grade back");
    app.focus(Pane::Tutor);
    go_on(app);
}

fn chapter_or_none(app: App) -> bool {
    app.chapter.peek().is_some()
}

fn chapter_or_note(app: App) -> Option<String> {
    let chapter = app.chapter.peek().clone();
    if chapter.is_none() {
        app.note("No chapter is open. `/new <title>` creates one; `/open <chapter>` switches; `/import <folder>` brings over BookDojo.");
    }
    chapter
}

/// Topics of a chapter in the order the learner wrote them.
fn ordered_topics(app: App, chapter: &str) -> Vec<Card> {
    let text = std::fs::read_to_string(app.ws.peek().mastery(chapter)).unwrap_or_default();
    let doc = mastery::parse(&text);
    let state = app.state.peek();
    let mut cards: Vec<Card> = state.live_cards().filter(|c| c.chapter == chapter && c.kind == "drill").cloned().collect();
    let pos = |c: &Card| doc.topics.iter().position(|t| t.text == c.item).unwrap_or(usize::MAX);
    cards.sort_by_key(|c| (pos(c), c.id.len(), c.id.clone()));
    cards
}

const FORMS: &[&str] = &["why", "scenario", "contrast", "predict", "example", "connect"];

async fn cmd_next(app: App) {
    let Some(chapter) = chapter_or_note(app) else { return };
    let now = Utc::now();
    let topics = ordered_topics(app, &chapter);
    if topics.is_empty() {
        app.note("This chapter has no topics yet. Write your questions as bullets in the Topics pane (`Alt+1`) and save with `:w`.");
        return;
    }
    let last = app.recent.peek().last().cloned();
    let pick = topics
        .iter()
        .find(|c| c.is_new())
        .or_else(|| topics.iter().find(|c| !c.clean_today(now) && Some(&c.key) != last.as_ref()))
        .or_else(|| topics.iter().find(|c| !c.clean_today(now)));
    match pick {
        Some(card) => {
            // First contact is plain recall; after that, a different angle each time.
            let form = if card.is_new() { "recall" } else { FORMS[card.history.len() % FORMS.len()] };
            ask_card(app, card.key.clone(), "tutor", form).await;
        }
        None => app.note(&format!("Every topic in **{chapter}** was passed today. A pass on another day is what proves it; `/review` shows what is due elsewhere.")),
    }
}

fn resolve_scope(app: App, arg: &str) -> Option<Scope> {
    let arg = arg.trim();
    if arg.is_empty() {
        return Some(app.chapter.peek().clone().map_or(Scope::All, Scope::Chapter));
    }
    let found = drill::resolve(&app.state.peek(), &app.titled(), arg);
    match found {
        Ok(scope) => Some(scope),
        Err(piece) => {
            app.note(&format!("`{piece}` is not a chapter, a book or a tag. Tab after `/drill ` lists what can be drilled; several can be named side by side."));
            None
        }
    }
}

/// A scope as the learner knows it: a chapter by its title.
fn scope_name(app: App, scope: &Scope) -> String {
    match scope {
        Scope::Chapter(c) => format!("**{}**", app.title(c)),
        Scope::Many(all) => all.iter().map(|s| scope_name(app, s)).collect::<Vec<_>>().join(" + "),
        other => other.label(),
    }
}

/// How a topic stands after today's answer: `Good · next tomorrow`.
fn standing(card: &Card) -> String {
    let today = local_date(Utc::now());
    let last = card.history.iter().rev().find(|p| local_date(p.at) == today);
    last.map_or_else(|| due_text(card), |p| format!("{} · {}", p.grade.word(), due_text(card)))
}

async fn cmd_drill(app: App, arg: &str) {
    // Plain `/drill` is the chapter that is open and nothing else; `/drill all`, a tag or a chapter's name widens it.
    let Some(scope) = resolve_scope(app, arg) else { return };
    let now = Utc::now();
    let mut said = app.drill_said;
    let (spent, lone, progress, stepping) = {
        let state = app.state.peek();
        let can = drill::askable(&state, &scope, now);
        // Topics still in their learning or relearning steps, and when the first of them is back.
        let waits: Vec<i64> = can.iter().filter(|c| c.step).filter_map(|c| c.due).map(|due| ((due - now).num_seconds() + 59).div_euclid(60).max(1)).collect();
        let stepping = waits.iter().min().map(|soonest| (waits.len(), *soonest));
        (drill::spent(&state, &scope, now), (can.len() == 1).then(|| can[0].clone()), drill::progress(&state, &scope, now), stepping)
    };
    if spent {
        let name = scope_name(app, &scope);
        let tally = format!("{} of {} right", progress.right, progress.total);
        if let Some(card) = lone {
            // One topic, answered: asking it straight away again teaches nothing.
            let short: String = card.item.lines().next().unwrap_or_default().chars().take(90).collect();
            let (how, again) = if card.step { ("answered for now", " It is asked again when that wait is over.") } else { ("answered for today", "") };
            app.note(&format!(
                "*{short}* is the only topic in {name}, and it is {how}: {}.{again} There is nothing else to ask here. `/drill all` mixes every chapter, `/drill <tag>` a subject; more bullets in Topics (`Alt+1`) give this chapter more to ask.{}",
                standing(&card),
                retention_line(app)
            ));
            return;
        } else if *said.peek() != name {
            // Some are between steps, as in Anki: they are asked again within the sitting.
            let steps = stepping.map_or_else(String::new, |(n, soonest)| {
                let which = if n == 1 { "One is still in its learning steps and is".to_string() } else { format!("{n} are still in their learning steps and are") };
                format!(" {which} asked again from {soonest} min on.")
            });
            app.note(&format!(
                "That is every topic in {name} for now: {tally}.{steps} Enter goes round them again, what was right today the least often; `/drill all` mixes every chapter.{}",
                retention_line(app)
            ));
            said.set(name);
            return;
        }
    } else if !said.peek().is_empty() {
        said.set(String::new());
    }
    let picked = {
        let state = app.state.peek();
        let recent = app.recent.peek();
        drill::pick(&state, &app.sched(), &scope, now, &recent, drill::roll()).map(|c| c.key.clone())
    };
    if let Some(key) = picked {
        let mut mixed = app.mixed;
        mixed.set(spans_chapters(app, &scope));
        return ask_card(app, key, "drill", "recall").await;
    }
    // Nothing was asked, so no drill is under way for Enter or /next to carry on.
    let mut last = app.last_cmd;
    last.set(String::new());
    // A chapter still being written says that, not "no topics".
    // (One with no text yet says that first: it is the nearer reason.)
    let in_progress = matches!(&scope, Scope::Chapter(c) if app.is_wip(c) && app.ws.peek().has_text(c));
    if let Some(why) = waiting_note(app, &scope) {
        app.note(&why);
    } else if in_progress {
        app.note("This chapter is work in progress, so its topics are not asked yet. `/done` puts them into rotation.");
    } else {
        nothing_to_ask(app, &scope_name(app, &scope));
    }
}

/// Whether a drill over this scope draws from more than one chapter.
fn spans_chapters(app: App, scope: &drill::Scope) -> bool {
    let state = app.state.peek();
    let pool = drill::pool(&state, scope);
    !matches!(scope, drill::Scope::Chapter(_)) && pool.iter().any(|c| c.chapter != pool[0].chapter)
}

/// Seconds as a person says them: `50 s`, `2 min`.
fn clock(seconds: u32) -> String {
    if seconds < 90 { format!("{seconds} s") } else { format!("{} min", (seconds + 30) / 60) }
}

/// Topics are there but each waits on another: say which, in the learner's words.
fn waiting_note(app: App, scope: &drill::Scope) -> Option<String> {
    use forge_core::method::Wait;
    let state = app.state.peek();
    let short = |c: &Card| c.item.lines().next().unwrap_or_default().chars().take(70).collect::<String>();
    let (card, wait) = drill::waiting(&state, scope, Utc::now())?;
    Some(match wait {
        Wait::Needs(first) => format!(
            "Nothing to ask yet in {}. *{}* comes after *{}* ({}), which has not been recalled yet. `/drill all` reaches it.",
            scope.label(), short(card), short(first), app.title(&first.chapter)
        ),
        Wait::Like(other) => format!(
            "Nothing more to begin today in {}. *{}* is easily confused with *{}*, which was new today; it starts tomorrow.",
            scope.label(), short(card), short(other)
        ),
    })
}

/// Why a drill found nothing: often a chapter whose text is missing.
fn nothing_to_ask(app: App, scope: &str) {
    let waiting: Vec<String> = app.state.peek().no_text.iter().map(|c| app.title(c)).collect();
    if waiting.is_empty() {
        return app.note(&format!("No topics in {scope}. Write your questions as bullets in the Topics pane (`Alt+1`) and save."));
    }
    app.note(&format!(
        "No topics to ask in {scope}. A topic is only asked when its chapter has text to check it against; without text: **{}**. `/text <chapter>` adds it.",
        waiting.join(", ")
    ));
}

/// A coded drill: the concept plus a small program the learner writes and runs.
/// Topics that have not been coded yet come first, so a chapter gets covered.
async fn cmd_drill_code(app: App, arg: &str) {
    let Some(scope) = resolve_scope(app, arg) else { return };
    let (picked, done, total) = {
        let state = app.state.peek();
        let recent = app.recent.peek();
        let (done, total) = drill::code_coverage(&state, &scope);
        let sched = app.sched();
        let fresh = drill::pick_where(&state, &sched, &scope, Utc::now(), &recent, drill::roll(), |c| !drill::coded(c));
        let any = fresh.or_else(|| drill::pick(&state, &sched, &scope, Utc::now(), &recent, drill::roll()));
        (any.map(|c| c.key.clone()), done, total)
    };
    match picked {
        Some(key) => {
            ask_card(app, key, "drill", "code").await;
            app.say(&if done == total { format!("Every topic in {} has been coded once · going round again", scope.label()) } else { format!("{done} of {total} topics coded in {}", scope.label()) });
        }
        None => nothing_to_ask(app, &scope.label()),
    }
}

/// What a coded unit asks for when there is no tutor to word it.
const CODE_NOTE: &str = "Coded drill: answer in your own words, then write a small program that does it, run it yourself, and paste the code with what happened. Add one line on how it felt. You grade it: `Alt+g` then `1`–`4`.";

async fn cmd_review(app: App) {
    let now = Utc::now();
    let sched = app.sched();
    let picked = {
        let state = app.state.peek();
        let recent = app.recent.peek();
        let last_chapter = recent.last().map(|k| forge_core::state::split_key(k).0.to_string());
        let graph = forge_core::method::Graph::build(&state);
        let mut due: Vec<&Card> = state.live_cards().filter(|c| c.kind == "drill" && graph.is_due(&state, c, now)).collect();
        // Most forgotten first; of two as forgotten, the one whose recall also covers other due topics.
        let need = |c: &Card| graph.recall(&state, &sched, c, now).unwrap_or(0.0) / graph.pull(&state, c, now);
        due.sort_by(|a, b| need(a).total_cmp(&need(b)));
        // Most forgotten first, but switch chapter between questions when there is a choice.
        due.iter()
            .find(|c| Some(&c.chapter) != last_chapter.as_ref() && recent.last() != Some(&c.key))
            .or_else(|| due.iter().find(|c| recent.last() != Some(&c.key)))
            .or_else(|| due.first())
            .map(|c| (c.key.clone(), due.len()))
    };
    if let Some((key, left)) = picked {
        app.say(&format!("{left} due"));
        return ask_card(app, key, "review", "recall").await;
    }
    // The review is over: `/next` is the chapter's own again.
    let mut last = app.last_cmd;
    last.set(String::new());
    app.note("Nothing is due. `/drill all` practises anyway; `/next` continues this chapter.");
}

fn goal_list(app: App) -> Vec<goals::DrillGoal> {
    goals::parse(&std::fs::read_to_string(app.ws.peek().goals()).unwrap_or_default())
}

async fn cmd_drill_goals(app: App, arg: &str) {
    let arg = arg.trim();
    let list = goal_list(app);
    let now = Utc::now();
    if arg.is_empty() {
        if list.is_empty() {
            app.note("No goals yet. `/goal I can explain the padding oracle attack` declares one and the tutor picks the topics that prove it; `/goal Block ciphers = crypto::blockciphers` pools a whole tag or chapter.");
        } else {
            let state = app.state.peek();
            let mut md = String::from("**Drill goals**\n\n");
            for g in &list {
                let s = goals::drill_goal_status(g, &state, &app.sched(), app.rule(), now);
                let _ = writeln!(
                    md,
                    "- `{}` {}: {} of {} proven, {} clean today{}",
                    g.id,
                    s.title,
                    s.spaced_count(),
                    s.cards.len(),
                    s.clean_count(),
                    if s.mastered { " · **mastered**" } else { "" }
                );
            }
            md.push_str("\n`/drill goals <id>` drills one, worst first.");
            drop(state);
            app.note(&md);
        }
        app.focus(Pane::Goals);
        return;
    }
    if let Some(goal) = list.iter().find(|g| g.id.eq_ignore_ascii_case(arg)) {
        let (keys, picked, status) = {
            let state = app.state.peek();
            let keys = goals::goal_keys(goal, &state);
            let picked = drill::pick_for_goal(&state, &app.sched(), &keys, now, &app.recent.peek()).map(|c| c.key.clone());
            let status = goals::drill_goal_status(goal, &state, &app.sched(), app.rule(), now);
            (keys, picked, status)
        };
        match picked {
            Some(key) => ask_card(app, key, "goal", "recall").await,
            None if keys.is_empty() => app.note(&format!("Goal `{}` has no topics. `/goal delete {}` removes it; `/goal <outcome> = <chapter or tag>` declares one that pools topics.", goal.id, goal.id)),
            None => {
                if status.mastered {
                    if !app.state.peek().goals_mastered.contains_key(&goal.id) {
                        app.record(Event::GoalMastered { goal: goal.id.clone() });
                    }
                    app.note(&format!("**Goal `{}` is mastered**: every card passed on spaced days, and clean today.", goal.id));
                } else {
                    let left = status.cards.len() - status.spaced_count();
                    app.note(&format!(
                        "Every card of `{}` is clean today. {left} still need a pass on a later day before the goal counts as mastered. Come back tomorrow.",
                        goal.id
                    ));
                }
                let mut last_cmd = app.last_cmd;
                last_cmd.set(String::new());
            }
        }
        return;
    }
    Box::pin(cmd_goal(app, arg)).await;
}

fn write_goals(app: App, text: &str) -> bool {
    match write_atomic(&app.ws.peek().goals(), text) {
        Ok(()) => {
            let (mut v, mut dirty) = (app.version, app.dirty);
            *v.write() += 1;
            *dirty.write() += 1;
            true
        }
        Err(e) => {
            app.error(&format!("Could not save the goal: {e}"));
            false
        }
    }
}

/// Declare or remove a goal.
async fn cmd_goal(app: App, arg: &str) {
    let arg = arg.trim();
    let current = std::fs::read_to_string(app.ws.peek().goals()).unwrap_or_default();
    if arg.is_empty() {
        return app.note("`/goal <outcome>`: the tutor picks the topics that prove it. `/goal <outcome> = <chapter or tag>, ...` pools every topic there. `/goal delete <id>` removes one.");
    }
    if let Some(id) = arg.strip_prefix("delete ").map(str::trim) {
        match goals::remove_block(&current, id) {
            Some(text) => {
                if write_goals(app, &text) {
                    app.note(&format!("Goal `{id}` removed. Its topics and their history are untouched."));
                }
            }
            None => app.note(&format!("No goal `{id}`. `/drill goals` lists them.")),
        }
        return;
    }
    if let Some((outcome, scope)) = arg.split_once('=') {
        let (outcome, scope) = (outcome.trim(), scope.trim());
        let chapters = app.chapters();
        let parts: Vec<&str> = scope.split([',', '+']).map(str::trim).filter(|p| !p.is_empty()).collect();
        let unknown: Vec<&&str> = {
            let state = app.state.peek();
            parts.iter().filter(|p| !chapters.iter().any(|c| c == **p) && !state.live_cards().any(|c| forge_core::state::tag_matches(&c.tags, p))).collect()
        };
        if outcome.is_empty() || parts.is_empty() || !unknown.is_empty() {
            return app.note(&format!(
                "`/goal <outcome> = <chapter or tag>, ...`{} `/chapters` and `/tags` list what you can use.",
                unknown.first().map_or_default(|u| format!(" `{u}` is not a chapter or a tag."))
            ));
        }
        let id = goals::next_goal_id(&goals::parse(&current));
        let block = goals::render_block(&id, outcome, outcome, Some(&parts.join(", ")), &[], local_date(Utc::now()));
        if write_goals(app, &format!("{}\n{block}", current.trim_end())) {
            let n = {
                let state = app.state.peek();
                goals::parse(&block).first().map_or(0, |g| goals::goal_keys(g, &state).len())
            };
            app.note(&format!("Goal `{id}` declared over {n} topics. `/drill goals {id}` drills it, worst first."));
            let mut open = app.goal_open;
            open.set(None);
        }
        return;
    }
    // A bare outcome: the tutor chooses the topics that would prove it.
    let Some(tutor) = app.tutor() else {
        app.note("Picking topics for an outcome needs the tutor (`/key`). Without it, pool whole chapters or tags: `/goal <outcome> = <chapter or tag>, ...`.");
        return;
    };
    let pool: Vec<(String, String)> = app
        .state
        .peek()
        .live_cards()
        .filter(|c| c.kind == "drill")
        .map(|c| (c.key.clone(), c.item.lines().next().unwrap_or("").chars().take(160).collect()))
        .collect();
    if pool.is_empty() {
        app.note("There are no topics to build a goal from yet.");
        return;
    }
    app.set_phase(Phase::Busy);
    app.say("choosing cards…");
    let model = app.cfg.peek().model.clone();
    match tutor.propose_goal(&model, arg, &pool).await {
        Ok(proposal) if proposal.cards.is_empty() => {
            app.set_phase(Phase::Idle);
            app.note("None of your topics clearly prove that outcome. Write the topics first, or pool a chapter or tag with `/goal <outcome> = <chapter or tag>`.");
        }
        Ok(proposal) => {
            let state = app.state.peek();
            let mut md = format!("**Proposed goal: {}**\n\nOutcome: {arg}\n\n", proposal.title);
            for key in &proposal.cards {
                let item = state.cards.get(key).map_or_default(|c| c.item.lines().next().unwrap_or("").to_string());
                let _ = writeln!(md, "- `{key}` {item}");
            }
            md.push_str("\n`Enter` saves it; `/skip` discards.");
            drop(state);
            app.note(&md);
            app.say("");
            app.set_phase(Phase::GoalDraft { outcome: arg.to_string(), proposal });
        }
        Err(e) => {
            app.set_phase(Phase::Idle);
            app.error(&explain(&e));
        }
    }
}

fn save_goal(app: App) {
    let Phase::GoalDraft { outcome, proposal } = app.phase.peek().clone() else { return };
    let path = app.ws.peek().goals();
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    let id = goals::next_goal_id(&goals::parse(&current));
    let block = {
        let state = app.state.peek();
        let cards: Vec<&Card> = proposal.cards.iter().filter_map(|k| state.cards.get(k)).collect();
        goals::render_block(&id, &proposal.title, &outcome, None, &cards, local_date(Utc::now()))
    };
    if write_goals(app, &format!("{}\n{block}", current.trim_end())) {
        app.note(&format!("Saved as goal `{id}`. `/drill goals {id}` drills it."));
    }
    app.set_phase(Phase::Idle);
}

/// Switch chapter. Safe by construction: the outgoing chapter is written to
/// disk and checked first, and if that fails nothing is switched. An open
/// question and the answer sheet are left exactly as they are.
pub async fn open_chapter(app: App, slug: &str) -> bool {
    let old = app.chapter.peek().clone();
    if old.as_deref() == Some(slug) {
        return true;
    }
    // Another chapter: the drill that was under way in the last one is not what Enter or /next means here.
    let mut last = app.last_cmd;
    last.set(String::new());
    // The excerpt editor exists only while its pane is open in edit mode.
    let excerpt_open = *app.excerpt_edit.peek() && *app.side.peek() == Some(Pane::Excerpt);
    for (ed, what) in [(app.ed_left, "topics"), (app.ed_excerpt, "excerpt")] {
        if what == "excerpt" && !excerpt_open {
            continue;
        }
        if let Some(c) = App::live(ed) {
            if let Err(e) = c.save_checked().await {
                app.error(&format!("Could not save the {what} of this chapter, so it stays open and nothing was switched. ({e})"));
                return false;
            }
        }
    }
    // The confusions pane holds the outgoing chapter's file: it is saved, then let go of,
    // so nothing written for one chapter can ever land in another's.
    if let Some(c) = App::live(app.ed_confusions) {
        if let Err(e) = c.save_checked().await {
            app.error(&format!("Could not save the confusions of this chapter, so it stays open and nothing was switched. ({e})"));
            return false;
        }
    }
    if let Some(old) = &old {
        app.keep_history(old, "saved");
        app.sync_mastery(old);
    }
    // The excerpt editor belongs to the outgoing chapter.
    let mut editing = app.excerpt_edit;
    editing.set(false);
    if let Some(c) = App::live(app.ed_left) {
        // Nothing read from the app's state is held while waiting: another command may change it meanwhile.
        let file = app.ws.peek().mastery(slug);
        if let Err(e) = c.open_checked(&file).await {
            app.error(&format!("Could not open that chapter; you are still in the one you were in. ({e})"));
            return false;
        }
    }
    // The confusions pane goes with the chapter: its editor now holds the new chapter's file.
    if !point_confusions(app, slug).await {
        return false;
    }
    let (mut chapter, mut prev) = (app.chapter, app.prev_chapter);
    prev.set(old);
    chapter.set(Some(slug.to_string()));
    Local::set("chapter", slug);
    app.apply_layout(if Local::get(&format!("layout-{slug}")).as_deref() == Some("mastery") { Layout::Mastery } else { Layout::Study });
    let registered = app.sync_mastery(slug);
    let open = matches!(*app.phase.peek(), Phase::Awaiting(_) | Phase::Confidence(..) | Phase::Grading(_) | Phase::Dumping { .. });
    app.say(&match (registered, open) {
        (Some(summary), _) => summary,
        (None, true) => format!("{} · your open question is still waiting", app.title(slug)),
        (None, false) => format!("{} · previous chapter saved", app.title(slug)),
    });
    let mut v = app.version;
    *v.write() += 1;
    // The pane that had the keyboard may have gone with the old chapter (its text half).
    app.mend_focus();
    true
}

/// Mastery mode: the Topics editor above, the command line below.
async fn cmd_mastery(app: App, arg: &str) {
    let title = arg.trim();
    if title.is_empty() {
        if chapter_or_note(app).is_none() {
            return;
        }
        // From the chapter text it goes back to the topics.
        if app.text_half() {
            return show_half(app, false).await;
        }
        // The same command leaves the mode again.
        if *app.layout.peek() == Layout::Mastery {
            app.set_layout(Layout::Study);
            return app.focus(Pane::Mastery);
        }
    } else {
        let mut slug = slugify(title);
        if slug.is_empty() {
            return app.say("A chapter needs a name with letters or digits");
        }
        let mut fresh = !app.ws.peek().mastery(&slug).exists();
        if fresh {
            // Part of an existing chapter's name means that chapter: this is how you come back to add to it.
            let want = title.to_lowercase();
            let chapters = app.chapters();
            let close: Vec<&String> = chapters.iter().filter(|c| c.contains(&slug) || app.title(c).to_lowercase().contains(&want)).collect();
            match close.as_slice() {
                [] => {}
                [one] => {
                    slug = (*one).clone();
                    fresh = false;
                }
                many => {
                    let names: Vec<String> = many.iter().take(6).map(|c| format!("- {}", app.title(c))).collect();
                    return app.note(&format!("Several chapters match “{title}”. Type more of the name to open one, or `/new {title}` to start a new chapter.\n\n{}", names.join("\n")));
                }
            }
        }
        if fresh {
            return new_chapter(app, title, None).await;
        }
        if !open_chapter(app, &slug).await {
            return;
        }
    }
    app.set_layout(Layout::Mastery);
    show_half(app, false).await;
    // Land on a fresh bullet, ready to type.
    if let Some(c) = App::live(app.ed_left) {
        let _ = c.lua("local last = vim.fn.getline('$'); if not last:match('^%s*-%s*$') then vim.fn.append('$', '- ') end vim.cmd('normal! G') vim.cmd('startinsert!')", vec![]).await;
    }
}

/// Editing is two panes: one half of the chapter on top, the tutor below.
/// `text` puts the chapter text there, otherwise the topics.
pub async fn show_half(app: App, text: bool) {
    let (mut side, mut editing, mut version) = (app.side, app.excerpt_edit, app.version);
    if text {
        if let Some(c) = App::live(app.ed_left) {
            let _ = c.command("stopinsert").await;
            c.autosave().await;
        }
        editing.set(true);
        side.set(Some(Pane::Excerpt));
        app.set_layout(Layout::Mastery);
        return app.focus(Pane::Excerpt);
    }
    if app.text_half() {
        if let Some(c) = App::live(app.ed_excerpt) {
            let _ = c.command("stopinsert").await;
            c.autosave().await;
        }
        side.set(None);
        editing.set(false);
        *version.write() += 1;
    }
    app.focus(Pane::Mastery);
}

/// Save the chapter as work in progress, or as finished.
async fn cmd_status(app: App, wip: bool) {
    let Some(chapter) = chapter_or_note(app) else { return };
    if let Some(c) = App::live(app.ed_left) {
        if let Err(e) = c.save_checked().await {
            return app.error(&format!("Could not save the topics, so nothing was changed. ({e})"));
        }
    }
    let texting = *app.excerpt_edit.peek();
    if let (true, Some(c)) = (texting, App::live(app.ed_excerpt)) {
        let _ = c.save().await;
    }
    app.refresh_text();
    // A chapter is finished only as a pair: its text, and at least one topic written from it.
    if !wip {
        match app.needs(&chapter) {
            Some("needs text") => {
                return app.note("Not finished yet: this chapter has no text. Its topics are checked against the text, so paste it first (`/text`), then `/done`.");
            }
            Some(_) => return app.note("Not finished yet: this chapter has no topics. Write at least one bullet under `## Topics`, then `/done`."),
            None => {}
        }
    }
    app.keep_history(&chapter, if wip { "work in progress" } else { "finished" });
    if app.is_wip(&chapter) != wip {
        app.record(Event::ChapterStatus { chapter: chapter.clone(), wip });
    }
    let mut v = app.version;
    *v.write() += 1;
    if wip {
        return app.say("Kept as work in progress · its topics are not asked until /done");
    }
    let changed = app.sync_mastery(&chapter);
    let n = app.state.peek().live_cards().filter(|c| c.chapter == chapter && c.kind == "drill").count();
    app.say(&changed.map_or_else(|| format!("Finished · {n} topic{} in rotation", if n == 1 { "" } else { "s" }), |summary| format!("Finished · {n} topic{} in rotation · {}", if n == 1 { "" } else { "s" }, summary.trim_start_matches("Topics: "))));
    if let Some(advice) = method_advice(app, &chapter) {
        app.note(&advice);
    }
    let open = app.open_confusions(&chapter);
    if open > 0 {
        app.note(&format!(
            "Finished, with {} still open. The chapter keeps its mark until they are settled or parked: `Alt+8` shows them, `/resolve <number> <what settles it>` settles one, `/park <number>` sets one aside.",
            if open == 1 { "1 confusion".to_string() } else { format!("{open} confusions") }
        ));
    }
}

/// What the study method has to say about a chapter's topics: ones that ask
/// too much for one recall, and links between topics that do not work.
fn method_advice(app: App, chapter: &str) -> Option<String> {
    let state = app.state.peek();
    let short = |text: &str| text.lines().next().unwrap_or_default().chars().take(70).collect::<String>();
    let mut lines = Vec::new();
    for card in state.live_cards().filter(|c| c.chapter == chapter && c.kind == "drill") {
        if let Some(why) = forge_core::method::load(&card.item) {
            lines.push(format!("- *{}* {why}. One recall per topic sticks better: split it into bullets.", short(&card.item)));
        }
    }
    let graph = forge_core::method::Graph::build(&state);
    let mine = |key: &String| forge_core::state::split_key(key).0 == chapter;
    for (key, label) in graph.unknown.iter().filter(|(k, _)| mine(k)) {
        let item = state.cards.get(key).map_or_default(|c| short(&c.item));
        lines.push(format!("- *{item}* comes after `{label}`, but no topic is named that yet (`#name::{label}` on the topic it builds on)."));
    }
    for (key, other) in graph.circles.iter().filter(|(k, o)| mine(k) || mine(o)) {
        let item = |k: &String| state.cards.get(k).map_or_default(|c| short(&c.item));
        lines.push(format!("- *{}* and *{}* each come after the other; one of the two links is left out.", item(key), item(other)));
    }
    (!lines.is_empty()).then(|| format!("Worth a look:\n\n{}", lines.into_iter().take(6).collect::<Vec<_>>().join("\n")))
}

/// One archive of everything the learner made, as a backup apart from sync.
async fn cmd_export(app: App, _arg: &str) {
    for c in app.editors() {
        c.autosave().await;
    }
    let root = app.ws.peek().root.clone();
    // A data folder named by hand (tests, a second profile) keeps its exports beside it.
    let dir = if std::env::var_os("FORGE_DATA").is_some() { root.with_file_name("exports") } else { dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(|| root.clone()) };
    let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M").to_string();
    match tokio::task::spawn_blocking(move || forge_core::export::export(&root, &dir, &stamp)).await {
        Ok(Ok((path, files))) => app.note(&format!(
            "Exported {files} files (chapters, study history, cards, goals, settings) to `{}`. On a new computer: `mr_forge_fire restore <that file>` before first use.",
            path.display()
        )),
        Ok(Err(e)) => app.error(&format!("Could not export: {e:#}")),
        Err(e) => app.error(&format!("Could not export: {e}")),
    }
}

/// Check that nothing was lost, and repair what can be repaired.
///
/// For every chapter, topics and text: what is on disk is compared with the
/// last version kept. A file that is missing, empty or unreadable is put back
/// from that version. A file that differs (edited outside the app, or arrived
/// from another computer) is kept as a new version, so it too can be gone back
/// to. Then every kept version is read back against its checksum.
/// Runs at start and after each sync; `/verify` runs it and reports in full.
pub async fn verify(app: App, loud: bool) {
    let ws = app.ws.peek().clone();
    let history = app.history();
    let (mut healed, mut noted, mut chapters) = (Vec::new(), 0, 0);
    for chapter in ws.chapters() {
        chapters += 1;
        let finished = !app.is_wip(&chapter);
        for (name, path, what) in [(topics_name(&chapter), ws.mastery(&chapter), "topics"), (crate::app::text_name(&chapter), ws.excerpt(&chapter), "text")] {
            let now = std::fs::read_to_string(&path);
            let lost = match &now {
                Err(_) => true,
                Ok(t) if t.trim().is_empty() => true,
                // A finished chapter's text is never emptied from inside the app.
                Ok(t) => what == "text" && finished && excerpt_is_blank(t),
            };
            if !lost {
                let text = now.unwrap_or_default();
                if what == "topics" || !excerpt_is_blank(&text) {
                    let first = history.list(&name).is_empty();
                    if history.keep(&name, &text, if first { "first kept" } else { "changed outside the app" }, Utc::now()).unwrap_or(false) && !first {
                        noted += 1;
                    }
                }
                continue;
            }
            if let Some((_, text)) = history.latest(&name) {
                match write_atomic(&path, &text) {
                    Ok(()) => healed.push(format!("{} ({what})", app.title(&chapter))),
                    Err(e) => app.error(&format!("{} lost its {what} and it could not be put back: {e:#}", app.title(&chapter))),
                }
            }
        }
    }
    if !healed.is_empty() {
        for c in app.editors() {
            let _ = c.reload().await;
        }
        app.refresh_text();
        let (mut v, mut dirty) = (app.version, app.dirty);
        *v.write() += 1;
        *dirty.write() += 1;
        app.note(&format!("Missing or empty on disk, and put back from the last version kept: {}. Nothing else changed; `/history` shows the versions.", healed.join(", ")));
    }
    let checked = tokio::task::spawn_blocking(move || history.check()).await.unwrap_or_default();
    if !checked.damaged.is_empty() {
        let names: std::collections::BTreeSet<String> = checked.damaged.iter().map(|(n, _)| n.split('/').nth(1).map_or_else(|| n.clone(), |c| app.title(c))).collect();
        app.error(&format!(
            "{} of {} kept versions can no longer be read exactly ({}). The chapters themselves are untouched; saving keeps fresh versions. `/sync` may bring the damaged ones back from another computer.",
            checked.damaged.len(),
            checked.versions,
            names.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if !loud {
        return;
    }
    // Chapter by chapter: what is on disk, what is in rotation and the latest kept version must all agree.
    let mut per_chapter = Vec::new();
    let mut disagree = 0;
    {
        let history = app.history();
        let state = app.state.peek();
        for chapter in ws.chapters() {
            if state.removed.contains_key(&chapter) {
                continue;
            }
            let mut wrong: Vec<String> = Vec::new();
            let topics_text = std::fs::read_to_string(ws.mastery(&chapter)).unwrap_or_default();
            let written = forge_core::mastery::parse(&topics_text).topics.len();
            let finished = !state.wip.contains(&chapter);
            if topics_text.trim().is_empty() {
                wrong.push("its topics are missing".to_string());
            } else if history.latest(&topics_name(&chapter)).is_none_or(|(_, kept)| kept != topics_text) {
                wrong.push("the latest kept version of its topics is not what is on disk".to_string());
            }
            let text = std::fs::read_to_string(ws.excerpt(&chapter)).unwrap_or_default();
            let has_text = !excerpt_is_blank(&text);
            if has_text && history.latest(&crate::app::text_name(&chapter)).is_none_or(|(_, kept)| kept != text) {
                wrong.push("the latest kept version of its text is not what is on disk".to_string());
            }
            if finished && !has_text {
                wrong.push("it is finished but has no text to check answers against".to_string());
            }
            // The same comparison a save makes: what would change if the topics were registered now.
            let behind = forge_core::mastery::sync_events(&state, &chapter, &forge_core::mastery::parse(&topics_text)).len();
            // Not a fault: topics written since the last save join the reviews at the next one.
            let waiting = if finished && has_text && behind > 0 { format!(" · {behind} topic changes join your reviews when it is next saved") } else { String::new() };
            let versions = history.list(&topics_name(&chapter)).len() + history.list(&crate::app::text_name(&chapter)).len();
            if !wrong.is_empty() {
                disagree += 1;
            }
            per_chapter.push(format!(
                "  - {}{} · {written} topics · {} · {versions} versions kept · {}",
                app.title(&chapter),
                if finished { "" } else { " (WIP)" },
                if has_text { "text" } else { "no text yet" },
                if wrong.is_empty() { format!("agrees{waiting}") } else { format!("**{}**{waiting}", wrong.join("; ")) }
            ));
        }
    }
    let backups = forge_core::export::backups(&app.backup_dir());
    let last = backups.last().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().trim_start_matches("mr-forge-fire-").trim_end_matches(".tar.gz").to_string());
    let root = ws.root.clone();
    let remote = sync::remote(&root).await.is_some();
    let mut lines = vec![
        if healed.is_empty() && checked.damaged.is_empty() && app.log.peek().damaged == 0 && disagree == 0 {
            "**Everything is intact.**".to_string()
        } else if disagree > 0 {
            format!("**Checked; {disagree} {} below.**", if disagree == 1 { "chapter needs a look, marked" } else { "chapters need a look, marked" })
        } else {
            "**Checked; see above for what was found.**".to_string()
        },
        format!("- {chapters} chapters: topics and text are on disk and readable{}", if healed.is_empty() { String::new() } else { format!(" ({} put back just now)", healed.len()) }),
        format!("- {} versions kept, {} read back and matched their checksum", checked.versions, checked.versions - checked.damaged.len()),
    ];
    let (read, newer, damaged) = {
        let log = app.log.peek();
        (log.events.len(), log.newer, log.damaged)
    };
    lines.push(format!("- Study history: {read} records read, {newer} from a newer version, {damaged} damaged"));
    if newer > 0 {
        lines.push(format!("  {}", crate::app::NEWER));
    }
    if noted > 0 {
        lines.push(format!("- {noted} texts had changed outside the app; those are kept as versions now"));
    }
    lines.push(last.map_or_else(
        || "- Backups: none yet; one is made each day the app is opened".to_string(),
        |day| format!("- Backups: {} kept, the newest from {day}, each read back after it was written", backups.len()),
    ));
    lines.push(if remote { format!("- Sync: {}", app.sync_state.peek()) } else { "- Sync: this computer only. `/remote <url>` adds a copy elsewhere".to_string() });
    if !per_chapter.is_empty() {
        lines.push(format!("- Chapter by chapter, what is on disk, what is in rotation and the latest kept version{}:", if disagree == 0 { " all agree" } else { "" }));
        lines.extend(per_chapter);
    }
    lines.push("\n`/history` lists the versions of the open chapter; `/history <number>` brings one back.".to_string());
    app.note(&lines.join("\n"));
}

/// One backup archive a day, apart from the data folder and from sync.
pub async fn backup(app: App) {
    let (root, dir) = (app.ws.peek().root.clone(), app.backup_dir());
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    for c in app.editors() {
        c.autosave().await;
    }
    match tokio::task::spawn_blocking(move || forge_core::export::daily_backup(&root, &dir, &day, 14)).await {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => app.error(&format!("Today's backup could not be made: {e:#}")),
        Err(e) => app.error(&format!("Today's backup could not be made: {e}")),
    }
}

/// Name, once, the finished chapters that lost a half: at start and after
/// anything arrives from another computer. Their topics wait until repaired.
pub fn pair_check(app: App) {
    app.refresh_text();
    let ws = app.ws.peek().clone();
    let _ = &ws;
    let broken: Vec<String> = app
        .chapters()
        .into_iter()
        .filter(|c| !app.is_wip(c))
        .filter_map(|c| app.needs(&c).map(|half| format!("**{}** {half}", app.title(&c))))
        .collect();
    let told = broken.join("\n");
    if Local::get("pair-told").unwrap_or_default() == told {
        return;
    }
    Local::set("pair-told", &told);
    if !broken.is_empty() {
        app.note(&format!(
            "A chapter is its text and its topics together. Not asked until repaired (history is kept): {}. Open one and use `/text` or `/mastery`; `/history` has earlier versions.",
            broken.join(" · ")
        ));
    }
}

/// Put the clipboard in as the chapter's text. Text already there is only
/// replaced or added to when asked, and is kept in history first.
async fn cmd_paste(app: App, arg: &str) {
    let Some(chapter) = chapter_or_note(app) else { return };
    let Some(any) = app.editors().into_iter().next() else {
        return app.note("No editor is open to read the clipboard with. `Alt+m` opens editing; `Ctrl+Shift+V` pastes at the cursor.");
    };
    let clip = any.lua("return vim.fn.getreg('+')", vec![]).await.ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    if clip.trim().is_empty() {
        return app.note("The clipboard is empty or could not be read. Copy the chapter first; `Ctrl+Shift+V` in the text pane also pastes at the cursor.");
    }
    let open = *app.excerpt_edit.peek();
    if let (true, Some(c)) = (open, App::live(app.ed_excerpt)) {
        let _ = c.save().await;
    }
    let path = app.ws.peek().excerpt(&chapter);
    let now = std::fs::read_to_string(&path).unwrap_or_default();
    let has = !excerpt_is_blank(&now);
    let arg = arg.trim();
    if has && !matches!(arg, "replace" | "add") {
        return app.note("This chapter already has text. `/paste replace` puts the clipboard in its place, `/paste add` puts it after; the text as it is now stays in `/history`.");
    }
    app.keep_text_history(&chapter, "before paste");
    // The heading and source line at the top are the chapter's name: they stay.
    let head: Vec<&str> = now.lines().take_while(|l| excerpt_is_blank(l)).collect();
    let head = if head.iter().any(|l| l.starts_with("# ")) { head.join("\n").trim_end().to_string() } else { format!("# {}", app.title(&chapter)) };
    let text = if has && arg == "add" { format!("{}\n\n{}\n", now.trim_end(), clip.trim()) } else { format!("{head}\n\n{}\n", clip.trim()) };
    let done = match (open, App::live(app.ed_excerpt)) {
        (true, Some(c)) => c.set_text(&text).await.map_err(|e| e.to_string()),
        _ => write_atomic(&path, &text).map_err(|e| format!("{e:#}")),
    };
    match done {
        Ok(()) => {
            app.refresh_text();
            app.keep_text_history(&chapter, "pasted");
            app.sync_mastery(&chapter);
            let (mut v, mut dirty) = (app.version, app.dirty);
            *v.write() += 1;
            *dirty.write() += 1;
            app.say(&format!("Chapter text {} · {} words", if has && arg == "add" { "added to" } else { "set" }, text.split_whitespace().count()));
        }
        Err(e) => app.error(&format!("Could not save the chapter text, so nothing was changed. ({e})")),
    }
}

/// Set the open chapter's tags, which is also its place in the chapter tree.
async fn cmd_tag(app: App, arg: &str) {
    let Some(chapter) = chapter_or_note(app) else { return };
    let path = app.ws.peek().mastery(&chapter);
    if arg.trim().is_empty() {
        let doc = mastery::parse(&std::fs::read_to_string(&path).unwrap_or_default());
        let labels = if doc.labels.is_empty() { String::new() } else { format!(" Labels: `{}`.", doc.labels.join(", ")) };
        return app.note(&if doc.tags.is_empty() {
            format!("This chapter is not filed under a tag yet.{labels} `/tag OS::OSTEP::IO` files it under OS, then OSTEP; `/drill OS::OSTEP` then drills the whole book. `/tag +exam` adds a label without filing it anywhere; `/drill exam` drills everything with that label.")
        } else {
            format!("Filed under `{}`.{labels} `/tag +exam` adds a label, `/tag -exam` takes it off, and `/drill exam` drills everything with it. `/tag <tags>` files the chapter somewhere else; levels nest with `::`.", doc.tags.join(", "))
        });
    }
    // `+exam` adds a label and `-exam` takes one off: the chapter stays filed where it is.
    if arg.split(',').any(|t| t.trim().starts_with(['+', '-'])) {
        return label_chapter(app, &chapter, arg).await;
    }
    let editor = App::live(app.ed_left);
    let current = match &editor {
        Some(c) => c.text().await.unwrap_or_default(),
        None => std::fs::read_to_string(&path).unwrap_or_default(),
    };
    let text = mastery::with_tags(&current, arg);
    let saved = match &editor {
        Some(c) => c.set_text(&text).await.map_err(|e| e.to_string()),
        None => write_atomic(&path, &text).map_err(|e| format!("{e:#}")),
    };
    if let Err(e) = saved {
        return app.error(&format!("Could not save the tags: {e}"));
    }
    app.keep_history(&chapter, "tagged");
    app.sync_mastery(&chapter);
    place_from_file(app, &chapter);
    let mut v = app.version;
    *v.write() += 1;
    let place = mastery::chapter_path(&mastery::parse(&text)).join(" › ");
    app.say(&format!("Filed under {place} · /drill {} drills everything there", arg.split(',').next().unwrap_or("").trim()));
}

/// Add labels to a chapter (`exam, week::3` or `+exam`) or take them off (`-exam`).
/// Every topic of the chapter gets them, so `/drill exam` finds it; where the
/// chapter is filed does not change. Works on any chapter, open or not.
pub async fn label_chapter(app: App, chapter: &str, arg: &str) {
    let (mut add, mut remove) = (Vec::new(), Vec::new());
    for word in arg.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        match word.strip_prefix('-') {
            Some(tag) => remove.push(tag.trim().to_string()),
            None => add.push(word.trim_start_matches('+').trim().to_string()),
        }
    }
    let title = app.title(chapter);
    if add.iter().chain(&remove).all(|t| forge_core::state::norm_tag(t).is_empty()) {
        return app.say("No label was named · /tag +exam adds one, /tag -exam takes it off");
    }
    if let Some(link) = add.iter().find(|t| forge_core::method::is_link(&forge_core::state::norm_tag(t))) {
        return app.say(&format!("{link} links one topic to another, so it goes on a topic, not on a whole chapter"));
    }
    let before = topics_now(app, chapter).await;
    let (text, added) = mastery::add_labels(&before, &add);
    let (text, removed) = mastery::remove_labels(&text, &remove);
    if added.is_empty() && removed.is_empty() {
        let doc = mastery::parse(&before);
        let filed = remove.iter().find(|r| doc.tags.iter().any(|t| forge_core::state::norm_tag(t) == forge_core::state::norm_tag(r)));
        return app.say(&match filed {
            Some(tag) => format!("{title} is filed under {tag}, which is not a label · /move files it somewhere else"),
            None if remove.is_empty() => format!("{title} already has {}", add.join(", ")),
            None => format!("{title} has no label {}", remove.join(", ")),
        });
    }
    if !write_topics(app, chapter, &text, "labels").await {
        return;
    }
    let mut said = Vec::new();
    if !added.is_empty() {
        said.push(format!("{} added to {title} · /drill {} drills everything with it", added.join(", "), added[0]));
    }
    if !removed.is_empty() {
        said.push(format!("{} taken off {title}", removed.join(", ")));
    }
    app.say(&said.join(" · "));
}

// ---------------------------------------------------------------------------
// Books, sections and chapters: the tree on Home.

/// Each chapter's `Tags:` line follows the place the log gives it. Safe to run
/// at any time, and again after a crash: it writes only what differs.
pub async fn settle(app: App) -> usize {
    let ws = app.ws.peek().clone();
    let places: Vec<(String, String)> = {
        let chapters = app.chapters();
        let state = app.state.peek();
        chapters.into_iter().filter_map(|c| state.place.get(&c).map(|p| (c.clone(), p.clone()))).collect()
    };
    let open = app.chapter.peek().clone();
    let mut changed = 0;
    for (chapter, place) in places {
        let path = ws.mastery(&chapter);
        let editor = if open.as_deref() == Some(chapter.as_str()) { App::live(app.ed_left) } else { None };
        let current = match &editor {
            Some(c) => match c.text().await {
                Ok(t) => t,
                Err(_) => continue,
            },
            None => match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(_) => continue,
            },
        };
        let mut text = current.clone();
        for _ in 0..4 {
            if mastery::chapter_path(&mastery::parse(&text)).join("::") == place {
                break;
            }
            text = mastery::with_place(&text, &place);
        }
        if text == current {
            continue;
        }
        let saved = match &editor {
            Some(c) => c.set_text(&text).await.map_err(|e| e.to_string()),
            None => write_atomic(&path, &text).map_err(|e| format!("{e:#}")),
        };
        match saved {
            Ok(()) => {
                app.sync_mastery(&chapter);
                changed += 1;
            }
            Err(e) => app.error(&format!("Could not file {}: {e}", app.title(&chapter))),
        }
    }
    if changed > 0 {
        let (mut v, mut dirty) = (app.version, app.dirty);
        *v.write() += 1;
        *dirty.write() += 1;
    }
    changed
}

/// At start, after a sync and after an import: chapters filed by a tag alone
/// get their place written down, and every file is brought in line.
pub async fn places_check(app: App) {
    if app.tree_held() {
        return;
    }
    let ws = app.ws.peek().clone();
    let found: Vec<Event> = {
        let chapters = app.chapters();
        let state = app.state.peek();
        chapters
            .into_iter()
            .filter(|c| !state.place.contains_key(c))
            .filter_map(|c| {
                let path = mastery::chapter_path(&mastery::parse(&std::fs::read_to_string(ws.mastery(&c)).ok()?)).join("::");
                (!path.is_empty()).then_some(Event::ChapterPlaced { chapter: c, path })
            })
            .collect()
    };
    for event in found {
        app.record(event);
    }
    settle(app).await;
}

/// The learner changed a chapter's tags by hand: its place follows.
pub fn place_from_file(app: App, chapter: &str) {
    if app.tree_held() {
        return;
    }
    let Ok(text) = std::fs::read_to_string(app.ws.peek().mastery(chapter)) else { return };
    let path = mastery::chapter_path(&mastery::parse(&text)).join("::");
    let (known, pins) = {
        let state = app.state.peek();
        (state.place.get(chapter).cloned(), tree::pins(&state))
    };
    if known.as_deref().unwrap_or("") == path {
        return;
    }
    for event in pins {
        app.record(event);
    }
    app.record(Event::ChapterPlaced { chapter: chapter.to_string(), path });
}

/// A save is work on the chapter. One entry in the log says so (at most every ten
/// minutes), so a chapter deleted on another computer in the meantime comes back.
pub fn touched(app: App, chapter: &str) {
    thread_local! {
        static LAST: std::cell::RefCell<std::collections::HashMap<String, std::time::Instant>> = std::cell::RefCell::default();
    }
    let due = LAST.with(|l| {
        let mut l = l.borrow_mut();
        let due = l.get(chapter).is_none_or(|t| t.elapsed().as_secs() >= 600);
        if due {
            l.insert(chapter.to_string(), std::time::Instant::now());
        }
        due
    });
    if due && !app.state.peek().removed.contains_key(chapter) {
        app.record(Event::ChapterStatus { chapter: chapter.to_string(), wip: app.is_wip(chapter) });
    }
}

/// Write a change to the tree, remember how to take it back, and bring the files in line.
async fn change_tree(app: App, change: Result<tree::Change, String>, done: &str) -> bool {
    let change = match change {
        Ok(c) => c,
        Err(why) => {
            app.say(&why);
            return false;
        }
    };
    let real = change.apply.iter().any(|e| !matches!(e, Event::Shelf { gone: false, .. })) || !change.undo.is_empty();
    for event in change.apply {
        app.record(event);
    }
    if real {
        let (mut undo, mut graded) = (app.undo, app.graded);
        undo.set(change.undo);
        graded.set(None);
    }
    settle(app).await;
    let mut v = app.version;
    *v.write() += 1;
    app.say(done);
    true
}

fn shown(path: &str) -> String {
    path.replace("::", " › ")
}

/// A new book (no parent) or a section under `parent`.
pub async fn new_shelf(app: App, parent: &str, name: &str) {
    if app.tree_refused() {
        return;
    }
    if name.trim().is_empty() {
        return app.note("`/book <name>` makes a book. On Home, `B` does the same, `s` makes a section in it and `a` a chapter.");
    }
    let change = tree::add_shelf(&app.state.peek(), parent, name);
    let what = if tree::clean(parent).is_empty() { "Book" } else { "Section" };
    change_tree(app, change, &format!("{what} “{}” made · a starts a chapter in it", name.trim())).await;
}

async fn cmd_section(app: App, arg: &str) {
    let arg = tree::clean(arg);
    if arg.is_empty() {
        return app.note("`/section <book>::<name>` makes a section in a book. On Home, `s` on a book or section does the same.");
    }
    let (parent, name) = if arg.contains("::") {
        (tree::parent(&arg).to_string(), tree::name(&arg).to_string())
    } else {
        // A bare name goes beside the open chapter.
        let here = app.chapter.peek().as_ref().map_or_default(|c| app.state.peek().place_of(c).to_string());
        if here.is_empty() {
            return app.say("A section goes in a book: /section <book>::<name>");
        }
        (here, arg)
    };
    new_shelf(app, &parent, &name).await;
}

/// Start a chapter. Under `parent` when given, else beside the open chapter.
pub async fn new_chapter(app: App, title: &str, parent: Option<&str>) {
    let title = title.trim();
    let slug = slugify(title);
    if slug.is_empty() {
        return app.say("A chapter needs a name with letters or digits");
    }
    if app.state.peek().removed.contains_key(&slug) {
        return app.say(&format!("A deleted chapter has that name · /removed brings “{}” back", app.title(&slug)));
    }
    if app.ws.peek().mastery(&slug).exists() {
        if open_chapter(app, &slug).await {
            app.close_side();
            app.focus(Pane::Mastery);
            app.say(&format!("{} is already there · opened", app.title(&slug)));
        }
        return;
    }
    let place = parent.map_or_else(|| app.chapter.peek().as_ref().map_or_default(|c| app.state.peek().place_of(c).to_string()), tree::clean);
    let place = app.state.peek().shelf_paths().get(&tree::key(&place)).cloned().unwrap_or_default();
    let ws = app.ws.peek().clone();
    if let Err(e) = ws.create_chapter(title) {
        return app.error(&format!("Could not create the chapter: {e:#}"));
    }
    if !place.is_empty() {
        let text = std::fs::read_to_string(ws.mastery(&slug)).unwrap_or_default();
        if let Err(e) = write_atomic(&ws.mastery(&slug), mastery::with_place(&text, &place)) {
            return app.error(&format!("Could not create the chapter: {e:#}"));
        }
    }
    let pins = tree::pins(&app.state.peek());
    for event in pins {
        app.record(event);
    }
    app.record(Event::ChapterStatus { chapter: slug.clone(), wip: true });
    if !place.is_empty() {
        app.record(Event::ChapterPlaced { chapter: slug.clone(), path: place.clone() });
    }
    if !open_chapter(app, &slug).await {
        return;
    }
    app.close_side();
    app.set_layout(Layout::Mastery);
    app.focus(Pane::Mastery);
    if let Some(c) = App::live(app.ed_left) {
        let _ = c.lua("local last = vim.fn.getline('$'); if not last:match('^%s*-%s*$') then vim.fn.append('$', '- ') end vim.cmd('normal! G') vim.cmd('startinsert!')", vec![]).await;
    }
    app.say(&if place.is_empty() {
        format!("{} · work in progress · /done when the topics are ready", app.title(&slug))
    } else {
        format!("{} · in {} · work in progress · /done when the topics are ready", app.title(&slug), shown(&place))
    });
}

/// Move a chapter or a book or section. `to` is a book or section; `before` an item already in it.
pub async fn move_to(app: App, item: &str, to: &str, before: Option<&str>) {
    if app.tree_refused() {
        return;
    }
    let change = tree::move_item(&app.state.peek(), &app.titled(), item, to, before);
    let what = item.strip_prefix("c:").map_or_else(|| tree::name(item.trim_start_matches("s:")).to_string(), |slug| app.title(slug));
    let done = if tree::clean(to).is_empty() { format!("{what} is a book now · u takes it back") } else { format!("{what} → {} · u takes it back", shown(to)) };
    change_tree(app, change, &done).await;
}

/// A drop from the mouse: `from` onto `target`, `into` it or `before` / `after` it.
pub async fn drop_on(app: App, from: &str, target: &str, side: &str) {
    if from == target {
        return;
    }
    let state_parent = |item: &str| item.strip_prefix("c:").map_or_else(|| tree::parent(item.trim_start_matches("s:")).to_string(), |slug| app.state.peek().place_of(slug).to_string());
    let (to, before) = match (side, target.strip_prefix("s:")) {
        ("into", Some(path)) => (path.to_string(), None),
        ("into", None) => (state_parent(target), None),
        ("before", _) => (state_parent(target), Some(target.to_string())),
        _ => {
            // After the target is before whatever follows it.
            let parent = state_parent(target);
            let items = tree::children(&app.state.peek(), &app.titled(), &parent);
            let entry = target.strip_prefix("s:").map_or_else(|| target.to_string(), |path| format!("s:{}", tree::key(tree::name(path))));
            let next = items.iter().position(|i| *i == entry).and_then(|i| items.get(i + 1)).cloned();
            // An order names a section by its own name; `move_item` reads either form.
            (parent, next.or(Some(String::new())))
        }
    };
    move_to(app, from, &to, before.as_deref()).await;
}

pub async fn nudge(app: App, item: &str, by: i32) {
    if app.tree_refused() {
        return;
    }
    let change = tree::nudge(&app.state.peek(), &app.titled(), item, by);
    change_tree(app, change, if by < 0 { "Moved up · u takes it back" } else { "Moved down · u takes it back" }).await;
}

pub async fn undo_tree(app: App) {
    if app.tree_refused() {
        return;
    }
    let events = app.undo.peek().clone();
    if events.is_empty() {
        return app.say("Nothing to take back");
    }
    let back = events.iter().any(|e| matches!(e, Event::ChapterRemoved { removed: false, .. }));
    for event in events {
        app.record(event);
    }
    let mut undo = app.undo;
    undo.set(Vec::new());
    if back {
        app.refresh_text();
    }
    settle(app).await;
    let mut v = app.version;
    *v.write() += 1;
    app.say("Taken back");
}

/// Rename a book or section where it is.
pub async fn rename_shelf(app: App, path: &str, name: &str) {
    if app.tree_refused() {
        return;
    }
    let change = tree::rename_shelf(&app.state.peek(), path, name);
    change_tree(app, change, &format!("Renamed to “{}” · u takes it back", name.trim())).await;
}

/// Take away an empty book or section.
pub async fn remove_shelf(app: App, path: &str) {
    if app.tree_refused() {
        return;
    }
    let change = tree::remove_shelf(&app.state.peek(), path);
    change_tree(app, change, &format!("“{}” removed · u takes it back", tree::name(&tree::clean(path)))).await;
}

async fn cmd_move(app: App, arg: &str) {
    let Some(chapter) = chapter_or_note(app) else { return };
    let to = tree::clean(arg);
    if to.is_empty() {
        let here = app.state.peek().place_of(&chapter).to_string();
        return app.note(&if here.is_empty() {
            "This chapter is in no book yet. `/move <book>` or `/move <book>::<section>` files it; on Home, `m` or a drag does the same.".to_string()
        } else {
            format!("This chapter is in **{}**. `/move <book>[::<section>]` files it elsewhere.", shown(&here))
        });
    }
    if app.tree_refused() {
        return;
    }
    if !app.state.peek().has_shelf(&to) {
        // Filing somewhere new makes the book and its sections.
        if let Some(bad) = to.split("::").find_map(|n| tree::check_name(n).err()) {
            return app.say(&bad);
        }
        app.record(Event::Shelf { path: to.clone(), gone: false });
    }
    move_to(app, &format!("c:{chapter}"), &to, None).await;
}

/// Give a chapter another title. The title is the heading of its text; the chapter itself stays the same one.
pub async fn rename_chapter(app: App, chapter: &str, title: &str) {
    let title = title.trim();
    if title.is_empty() || title.contains('\n') || !title.chars().any(char::is_alphanumeric) {
        return app.say("A title needs letters or digits");
    }
    let here = app.state.peek().place_of(chapter).to_string();
    let clash = app.titled().into_iter().any(|(c, t)| c != chapter && t.to_lowercase() == title.to_lowercase() && tree::key(app.state.peek().place_of(&c)) == tree::key(&here));
    if clash {
        return app.say(&format!("“{title}” is already there"));
    }
    let is_open = app.chapter.peek().as_deref() == Some(chapter);
    let editor = if is_open && *app.excerpt_edit.peek() { App::live(app.ed_excerpt) } else { None };
    if let Some(c) = &editor {
        let _ = c.save().await;
    }
    let path = app.ws.peek().excerpt(chapter);
    let now = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = now.lines().map(str::to_string).collect();
    if let Some(i) = lines.iter().position(|l| l.starts_with("# ")).filter(|i| lines[..*i].iter().all(|l| l.trim().is_empty())) { lines[i] = format!("# {title}") } else {
        lines.insert(0, String::new());
        lines.insert(0, format!("# {title}"));
    }
    let text = lines.join("\n") + "\n";
    let saved = match &editor {
        Some(c) => c.set_text(&text).await.map_err(|e| e.to_string()),
        None => write_atomic(&path, &text).map_err(|e| format!("{e:#}")),
    };
    if let Err(e) = saved {
        return app.error(&format!("Could not rename the chapter, so nothing was changed. ({e})"));
    }
    app.refresh_text();
    // An entry in the log, so the change travels and counts as work on the chapter.
    app.record(Event::ChapterStatus { chapter: chapter.to_string(), wip: app.is_wip(chapter) });
    let mut v = app.version;
    *v.write() += 1;
    app.say(&format!("Renamed to “{title}” · topics and history stay"));
}

/// No chapter is open any more: Home, studying layout.
fn leave_chapter(app: App) {
    let (mut chapter, mut editing, mut ed) = (app.chapter, app.excerpt_edit, app.ed_left);
    editing.set(false);
    app.apply_layout(Layout::Study);
    chapter.set(None);
    ed.set(None);
    let (mut ed_confusions, mut held) = (app.ed_confusions, app.confusions_text);
    ed_confusions.set(None);
    held.set(String::new());
    if *app.side.peek() == Some(Pane::Confusions) {
        app.close_side();
    }
    Local::set("chapter", "");
    let mut v = app.version;
    *v.write() += 1;
    app.focus(Pane::Home);
}

/// What deleting a chapter would take out of rotation, for the question before it.
pub fn delete_summary(app: App, chapter: &str) -> String {
    let state = app.state.peek();
    let cards: Vec<&Card> = state.cards.values().filter(|c| c.chapter == chapter && !c.retired && c.kind == "drill").collect();
    let reviews: usize = cards.iter().map(|c| c.history.len()).sum();
    let written = mastery::parse(&std::fs::read_to_string(app.ws.peek().mastery(chapter)).unwrap_or_default()).topics.len();
    format!("{} topics, {reviews} reviews", cards.len().max(written))
}

/// Take a chapter out. Nothing is erased: its text, topics, history and schedule wait in `/removed`.
pub async fn remove_chapter(app: App, chapter: &str) {
    if !app.chapters().iter().any(|c| c == chapter) {
        return app.say("That chapter is not here");
    }
    let title = app.title(chapter);
    if app.chapter.peek().as_deref() == Some(chapter) {
        if let Some(c) = App::live(app.ed_confusions) {
            if let Err(e) = c.save_checked().await {
                return app.error(&format!("Could not save the confusions of this chapter, so it was not deleted. ({e})"));
            }
        }
        // What is on screen goes to disk first; if that fails nothing is deleted.
        let excerpt_open = *app.excerpt_edit.peek() && *app.side.peek() == Some(Pane::Excerpt);
        for (ed, what) in [(app.ed_left, "topics"), (app.ed_excerpt, "text")] {
            if what == "text" && !excerpt_open {
                continue;
            }
            if let Some(c) = App::live(ed) {
                if let Err(e) = c.save_checked().await {
                    return app.error(&format!("Could not save the {what} of this chapter, so it was not deleted. ({e})"));
                }
            }
        }
        app.keep_history(chapter, "before delete");
        app.sync_mastery(chapter);
        if matches!(&*app.phase.peek(), Phase::Awaiting(_) | Phase::Confidence(..) | Phase::Grading(_)) {
            app.set_phase(Phase::Idle);
        }
        leave_chapter(app);
    }
    let pins = tree::pins(&app.state.peek());
    for event in pins {
        app.record(event);
    }
    let held = delete_summary(app, chapter);
    app.record(Event::ChapterRemoved { chapter: chapter.to_string(), removed: true });
    // No question first: it is one key to take back, and nothing is erased either way.
    let (mut undo, mut graded) = (app.undo, app.graded);
    undo.set(vec![Event::ChapterRemoved { chapter: chapter.to_string(), removed: false }]);
    graded.set(None);
    let mut v = app.version;
    *v.write() += 1;
    app.say(&format!("“{title}” deleted ({held}) · u or /undo takes it back · /removed keeps it"));
}

async fn cmd_delete(app: App, arg: &str) {
    let Some(chapter) = chapter_or_note(app) else { return };
    let _ = arg;
    let (title, held) = (app.title(&chapter), delete_summary(app, &chapter));
    remove_chapter(app, &chapter).await;
    if app.state.peek().removed.contains_key(&chapter) {
        app.note(&format!("**{title}** is deleted ({held}). It left the rotation and the list; nothing is erased. `/undo` takes it back now, `/removed` at any time. Cards already in Anki stay there."));
    }
}

/// Deleted chapters, newest first.
fn removed_list(app: App) -> Vec<(String, chrono::DateTime<Utc>)> {
    let state = app.state.peek();
    let ws = app.ws.peek();
    let mut all: Vec<(String, chrono::DateTime<Utc>)> = state.removed.iter().filter(|(c, _)| ws.mastery(c).exists()).map(|(c, at)| (c.clone(), *at)).collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all
}

async fn cmd_removed(app: App, arg: &str) {
    let all = removed_list(app);
    if all.is_empty() {
        return app.note("No chapter has been deleted.");
    }
    let Ok(n) = arg.trim().parse::<usize>() else {
        let lines: Vec<String> = all
            .iter()
            .enumerate()
            .map(|(i, (c, at))| format!("{}. **{}** · {} · deleted {}", i + 1, app.title(c), delete_summary(app, c), at.with_timezone(&chrono::Local).format("%b %-d")))
            .collect();
        return app.note(&format!("Deleted chapters. `/removed <number>` brings one back with its topics, history and schedule.\n\n{}", lines.join("\n")));
    };
    let Some((chapter, _)) = all.get(n.wrapping_sub(1)) else {
        return app.say(&format!("There are {} deleted chapters", all.len()));
    };
    app.record(Event::ChapterRemoved { chapter: chapter.clone(), removed: false });
    app.refresh_text();
    let mut v = app.version;
    *v.write() += 1;
    settle(app).await;
    app.say(&format!("{} is back, with its history and schedule", app.title(chapter)));
}

/// Open a chapter from Home: to study it, or to edit it.
pub async fn open_from_home(app: App, chapter: &str, edit: bool) {
    if !open_chapter(app, chapter).await {
        return;
    }
    app.close_side();
    if edit {
        app.set_layout(Layout::Mastery);
    }
    app.focus(Pane::Mastery);
}

/// Pick up the open chapter where it was left: editing if it is unfinished, else its next topic.
pub async fn resume(app: App) {
    let Some(chapter) = chapter_or_note(app) else { return };
    app.close_side();
    if app.is_wip(&chapter) || app.needs(&chapter).is_some() {
        app.set_layout(Layout::Mastery);
        return app.focus(Pane::Mastery);
    }
    app.set_layout(Layout::Study);
    app.focus(Pane::Answer);
    cmd_next(app).await;
}

/// Quiz everything under a book or section.
pub async fn quiz(app: App, path: &str) {
    let n = app.state.peek().live_cards().filter(|c| c.kind == "drill" && tree::under(app.state.peek().place_of(&c.chapter), path)).count();
    if n == 0 {
        return app.say(&format!("Nothing in {} can be asked yet: finish a chapter in it first", shown(path)));
    }
    app.close_side();
    cmd_drill(app, path).await;
}

/// Earlier versions of this chapter's topics.
async fn cmd_history(app: App, arg: &str) {
    let Some(chapter) = chapter_or_note(app) else { return };
    let versions = app.history().list(&topics_name(&chapter));
    if versions.is_empty() {
        return app.note("No earlier versions of this chapter yet. One is kept each time you save, topics and text together.");
    }
    let when = |at: chrono::DateTime<Utc>| {
        let local = at.with_timezone(&chrono::Local);
        if local.date_naive() == chrono::Local::now().date_naive() { local.format("today %H:%M").to_string() } else { local.format("%-d %b %H:%M").to_string() }
    };
    let Ok(n) = arg.trim().parse::<usize>() else {
        let texts = app.history().list(&crate::app::text_name(&chapter));
        let whole = versions.iter().chain(texts.iter()).filter(|v| app.history().read(v).is_some()).count();
        let mut md = format!(
            "**Earlier versions of {}** · {} kept, {}. Every save is kept, on every computer that syncs. `/history <number>` brings one back, topics and chapter text together; what is there now is kept first.\n\n",
            app.title(&chapter),
            versions.len() + texts.len(),
            if whole == versions.len() + texts.len() { "all intact".to_string() } else { format!("{} of them damaged", versions.len() + texts.len() - whole) }
        );
        let me = Local::device_id();
        for (i, v) in versions.iter().enumerate() {
            let Some(text) = app.history().read(v) else {
                let _ = writeln!(md, "{}. {} · {} · damaged, cannot be brought back", i + 1, when(v.at), v.note);
                continue;
            };
            // The chapter text as it stood with these topics.
            let until = i.checked_sub(1).and_then(|j| versions.get(j)).map_or_else(Utc::now, |next| next.at);
            let words = texts.iter().find(|t| t.at < until).and_then(|t| app.history().read(t)).map(|t| t.split_whitespace().count());
            let _ = writeln!(
                md,
                "{}. {} · {} · {} topics{}{}",
                i + 1,
                when(v.at),
                v.note,
                mastery::parse(&text).topics.len(),
                words.map_or_default(|w| format!(" · text of {w} words")),
                if v.device == me { "" } else { " · from another computer" }
            );
        }
        return app.note(&md);
    };
    let Some(v) = versions.get(n.wrapping_sub(1)) else {
        return app.say(&format!("There are {} versions", versions.len()));
    };
    let Some(text) = app.history().read(v) else {
        return app.error("That version is damaged on disk and cannot be brought back. The others are untouched.");
    };
    // What is there now is kept before anything is replaced.
    if let Some(c) = App::live(app.ed_left) {
        if let Err(e) = c.save_checked().await {
            return app.error(&format!("Could not save the current topics first, so nothing was changed. ({e})"));
        }
    }
    let texting = *app.excerpt_edit.peek();
    if let (true, Some(c)) = (texting, App::live(app.ed_excerpt)) {
        let _ = c.save().await;
    }
    // The chapter text as it stood with those topics, which lasted until the
    // next version of them was kept: the pair goes back together.
    let until = n.checked_sub(2).and_then(|i| versions.get(i)).map_or_else(Utc::now, |next| next.at);
    let old_text = app
        .history()
        .list(&crate::app::text_name(&chapter))
        .into_iter()
        .find(|t| t.at < until)
        .and_then(|t| app.history().read(&t))
        .filter(|t| !excerpt_is_blank(t));
    app.keep_history(&chapter, "before restore");
    let done = match App::live(app.ed_left) {
        Some(c) => c.set_text(&text).await.map_err(|e| e.to_string()),
        None => write_atomic(&app.ws.peek().mastery(&chapter), &text).map_err(|e| format!("{e:#}")),
    };
    let done = match (done, old_text) {
        (Ok(()), Some(old)) if std::fs::read_to_string(app.ws.peek().excerpt(&chapter)).ok().as_deref() != Some(old.as_str()) => {
            let (texting, file) = (*app.excerpt_edit.peek(), app.ws.peek().excerpt(&chapter));
            match (texting, App::live(app.ed_excerpt)) {
                (true, Some(c)) => c.set_text(&old).await.map_err(|e| e.to_string()),
                _ => write_atomic(&file, &old).map_err(|e| format!("{e:#}")),
            }
        }
        (done, _) => done,
    };
    app.refresh_text();
    match done {
        Ok(()) => {
            app.sync_mastery(&chapter);
            app.say(&format!("Brought back the version from {} · the text it replaced is in /history", when(v.at)));
        }
        Err(e) => app.error(&format!("Could not bring that version back: {e}")),
    }
}

/// The card file as it stands now: the open editor's text, else what is on disk.
async fn cards_now(app: App) -> String {
    if let Some(c) = App::live(app.ed_cards) {
        if let Ok(text) = c.text().await {
            return text;
        }
    }
    std::fs::read_to_string(app.ws.peek().cards()).unwrap_or_default()
}

/// Save the card file through the editor if it is open, else straight to disk.
async fn put_cards(app: App, text: &str) -> bool {
    let mut shown = app.cards_text;
    if let Some(c) = App::live(app.ed_cards) {
        if c.set_text(text).await.is_ok() {
            shown.set(text.to_string());
            return true;
        }
    }
    match write_atomic(&app.ws.peek().cards(), text) {
        Ok(()) => {
            shown.set(text.to_string());
            true
        }
        Err(e) => {
            app.error(&format!("Could not save the card: {e:#}"));
            false
        }
    }
}

/// The chapter a card was made from, if it names one.
pub fn card_chapter(card: &cards::Card) -> Option<&str> {
    card.source.as_deref().and_then(|s| s.rsplit_once('/')).map(|(chapter, _)| chapter)
}

/// Cards in the order the list shows them: waiting to be vetted first, then
/// drafts, vetted, sent, rejected. Positions are those in the card file.
pub fn card_order(app: App, all: &[cards::Card], filter: &str, only_to_vet: bool) -> Vec<usize> {
    let needle = filter.trim().to_lowercase();
    let mut order: Vec<usize> = (0..all.len())
        .filter(|&i| {
            let c = &all[i];
            if c.front.trim().is_empty() && c.back.trim().is_empty() {
                return false;
            }
            if only_to_vet && c.state() != CardState::ToVet {
                return false;
            }
            if needle.is_empty() {
                return true;
            }
            let chapter = card_chapter(c).map_or_default(|slug| app.title(slug));
            format!("{}\n{}\n{}\n{}\n{}", c.front, c.deck, c.tags.join(" "), chapter, c.state().label()).to_lowercase().contains(&needle)
        })
        .collect();
    order.sort_by_key(|&i| (all[i].state(), i));
    order
}

/// The card a key or command is about: the one selected in the list, or the one under the editor's cursor.
pub fn current_card(app: App, all: &[cards::Card]) -> Option<usize> {
    if *app.cards_list.peek() {
        let order = card_order(app, all, &app.cards_filter.peek(), *app.vetting.peek());
        let pick = *app.cards_pick.peek();
        pick.filter(|i| order.contains(i)).or_else(|| order.first().copied())
    } else {
        let line = *app.cards_line.peek();
        all.iter().position(|c| line < c.end_line).or_else(|| all.len().checked_sub(1))
    }
}

/// The first lint error inside one card.
fn card_error(text: &str, card: &cards::Card) -> Option<cards::Diagnostic> {
    cards::lint(text)
        .into_iter()
        .find(|d| d.severity == cards::Severity::Error && d.line >= card.front_line.saturating_sub(1) && d.line < card.end_line)
}

/// Why a card may not go to Anki yet, if anything. Every card is vetted first; there is no way around it.
fn not_sendable(text: &str, card: &cards::Card) -> Option<String> {
    let vetted = card.vetted_as.as_deref() == Some(card.fingerprint().as_str());
    Some(match card.state() {
        CardState::Draft => "the card needs a Front and a Back".to_string(),
        CardState::Sent if card.sent_as.is_some() => "it is already in Anki as it stands".to_string(),
        CardState::Rejected => "it was rejected · Alt+v vets it after all".to_string(),
        _ if !vetted => "vet it first (Alt+v) · every card is read before it goes to Anki".to_string(),
        _ => {
            let d = card_error(text, card)?;
            format!("line {}: {}", d.line, d.message)
        }
    })
}

/// Put the editor's cursor back on a card after its text was replaced.
async fn back_to_card(app: App, line: usize) {
    if !*app.cards_list.peek() {
        if let Some(c) = App::live(app.ed_cards) {
            let _ = c.command(&format!("normal! {line}G")).await;
        }
    }
}

/// `/vet`: go through the cards that wait. `/vet this` approves one card as it stands, `/vet reject` shelves it.
async fn cmd_vet(app: App, arg: &str) {
    let text = cards_now(app).await;
    let all = cards::parse(&text);
    let (mut vetting, mut list, mut pick, mut suggestion) = (app.vetting, app.cards_list, app.cards_pick, app.suggestion);
    let reject = match arg.trim() {
        "" => {
            let waiting = card_order(app, &all, "", true).len();
            if waiting == 0 {
                return app.say("Nothing is waiting to be vetted");
            }
            let mut filter = app.cards_filter;
            filter.set(String::new());
            suggestion.set(None);
            vetting.set(true);
            list.set(true);
            pick.set(None);
            app.focus(Pane::Cards);
            return app.say(&format!("{waiting} to vet · Enter vets · e edits · x rejects · q stops"));
        }
        "stop" => {
            vetting.set(false);
            return app.say("");
        }
        "this" => false,
        "reject" => true,
        _ => return app.note("`/vet` goes through the cards that wait; `Alt+v` vets the card you are on."),
    };
    let Some(i) = current_card(app, &all) else {
        return app.say("No card here");
    };
    let card = all[i].clone();
    if !reject {
        match card.state() {
            CardState::Draft if card.front.contains("{{c") => return app.say("Not vetted: the gap is not complete · write it as {{c1::the word}}, or give the card a Back"),
            CardState::Draft => return app.say("Not vetted: the card needs a Front and a Back"),
            CardState::Sent if card.sent_as.is_some() => return app.say("Already in Anki as it stands"),
            CardState::Vetted => return app.say("Already vetted · Alt+Enter sends it"),
            _ if card.vetted_as.as_deref() == Some(card.fingerprint().as_str()) => return app.say("Already vetted · Alt+Enter sends it"),
            _ => {}
        }
        if let Some(d) = card_error(&text, &card) {
            app.say(&format!("Not vetted: line {}: {}", d.line, d.message));
            return back_to_card(app, d.line).await;
        }
    }
    // Where to go next: the following card that still waits, else an earlier one.
    let waiting = card_order(app, &all, &app.cards_filter.peek(), true);
    let next = waiting.iter().copied().find(|&j| j > i).or_else(|| waiting.iter().copied().find(|&j| j != i));
    let new = if reject { cards::stamp_rejected(&text, &card) } else { cards::stamp_vetted(&text, &card, &chrono::Local::now().format("%Y-%m-%d").to_string()) };
    if !put_cards(app, &new).await {
        return;
    }
    let line = *app.cards_line.peek();
    back_to_card(app, line).await;
    let done = if reject { "Rejected: kept here, never sent" } else { "Vetted" };
    match next {
        Some(j) if *list.peek() => {
            pick.set(Some(j));
            app.say(&format!("{done} · {} left to vet", waiting.len().saturating_sub(1)));
        }
        _ => {
            if *list.peek() {
                pick.set(Some(i));
            }
            let was_walk = *vetting.peek();
            vetting.set(false);
            let ready = cards::parse(&new).iter().filter(|c| c.state() == CardState::Vetted).count();
            app.say(&match (reject, was_walk || *list.peek()) {
                (false, false) => "Vetted · Alt+Enter sends it".to_string(),
                _ if ready == 0 => format!("{done} · nothing left to vet"),
                _ => format!("{done} · nothing left to vet · /send all sends {ready}"),
            });
        }
    }
}

/// The tutor's context for a card: the chapter it came from, else the open chapter.
fn card_context(app: App, card: &cards::Card, question: &str) -> Context {
    if let Some(source) = card.source.as_ref().and_then(|k| app.state.peek().cards.get(k).cloned()) {
        return context(app, &source);
    }
    let ws = app.ws.peek().clone();
    let chapter = card_chapter(card).map(str::to_string).filter(|c| ws.mastery(c).exists()).or_else(|| app.chapter.peek().clone());
    let mut excerpt = chapter.as_ref().and_then(|c| std::fs::read_to_string(ws.excerpt(c)).ok()).unwrap_or_default();
    if excerpt_is_blank(&excerpt) {
        excerpt.clear();
    }
    Context {
        model: app.cfg.peek().model.clone(),
        excerpt,
        chapter_title: chapter.map_or_default(|c| ws.chapter_title(&c)),
        topic: question.to_string(),
        ..Default::default()
    }
}

/// What the learner last wrote when asked this topic: the tutor words a card from it.
fn own_answer(app: App, key: Option<&str>) -> String {
    let Some(key) = key else { return String::new() };
    let log = app.log.peek();
    log.events
        .iter()
        .rev()
        .find_map(|e| match &e.event {
            Event::Review(r) if r.key == key && !r.imported && !r.elaboration && r.amends.is_none() && !r.answer.trim().is_empty() => Some(r.answer.chars().take(1200).collect()),
            _ => None,
        })
        .unwrap_or_default()
}

/// The tutor's view of the card as it stands, in words: one step of building a card together.
async fn review_card(app: App) {
    let text = cards_now(app).await;
    let all = cards::parse(&text);
    let Some(i) = current_card(app, &all) else {
        return app.note("No card here. `/card` starts one from the topic you are on.");
    };
    let card = all[i].clone();
    if card.front.trim().is_empty() {
        return app.note("Write the Front first, or let the tutor propose one with `/card suggest`.");
    }
    let Some(tutor) = app.tutor() else {
        return app.note("A review of the card needs the tutor (`/key`). The list of the card's problems beside it needs nothing.");
    };
    let ctx = card_context(app, &card, card.front.trim());
    let (tx, rx) = unbounded_channel();
    if let Err(e) = stream(app, Kind::Tutor, "card", tutor.review_card(&ctx, card.front.trim(), card.back.trim(), &tx), rx).await {
        return app.error(&explain(&e));
    }
    app.say("Change the card and /card review again · /card suggest proposes wording · Alt+v vets it · /send sends it");
}

/// Ask the tutor for a Front, a Back or both. The suggestion is shown beside
/// the card; nothing of it is in the card until the learner takes it.
async fn suggest_card(app: App, which: &str) {
    let text = cards_now(app).await;
    let all = cards::parse(&text);
    let Some(i) = current_card(app, &all) else {
        return app.note("No card here. `/card` starts one from the topic you are on.");
    };
    let card = all[i].clone();
    let bullet = card.source.as_ref().and_then(|k| app.state.peek().cards.get(k).map(|c| c.item.trim().to_string())).unwrap_or_default();
    let (front, back) = (card.front.trim(), card.back.trim());
    let question = if front.is_empty() { bullet.as_str() } else { front };
    if question.is_empty() {
        return app.note("Write the Front first, or start the card from a topic with `/card`.");
    }
    let (want_front, want_back) = match which {
        "front" => (true, false),
        "back" => (false, true),
        // A Front that is still the bare topic may be reworded; one the learner wrote is left alone.
        _ if back.is_empty() => (front.is_empty() || front == bullet, true),
        _ if front.is_empty() => (true, false),
        _ => (true, true),
    };
    let Some(tutor) = app.tutor() else {
        return app.note("Suggestions need the tutor (`/key`). The card can still be written by hand.");
    };
    let ctx = card_context(app, &card, question);
    app.say("asking the tutor…");
    let answered = own_answer(app, card.source.as_deref());
    match tutor.suggest_card(&ctx, question, back, want_front, want_back, &answered).await {
        Ok(s) => {
            if want_back && !s.covered {
                app.note(if ctx.excerpt.is_empty() {
                    "This chapter has no text to check against, so the tutor suggests no Back. Add it with `/excerpt edit`, or write the Back yourself."
                } else {
                    "The chapter text does not cover this question, so the tutor suggests no Back. Write it yourself, or add the passage with `/excerpt edit`."
                });
            }
            let front_new = if s.front == front { String::new() } else { s.front.clone() };
            if front_new.is_empty() && s.back.is_empty() {
                return app.say(if want_back && !s.covered { "No suggestion: not covered by the chapter text" } else { "The tutor has nothing to change" });
            }
            let mut suggestion = app.suggestion;
            suggestion.set(Some(Suggestion { card: i, front: front_new, back: s.back, quote: s.quote }));
            app.focus(Pane::Cards);
            app.say("Tutor suggests · Enter takes it · Esc drops it");
        }
        Err(e) => app.error(&explain(&e)),
    }
}

/// Put the tutor's suggestion into the card. It then waits to be vetted like any other change.
async fn take_suggestion(app: App, take: bool) {
    let mut suggestion = app.suggestion;
    let Some(s) = suggestion.peek().clone() else {
        return app.say("No suggestion is open");
    };
    suggestion.set(None);
    if !take {
        app.focus(Pane::Cards);
        return app.say("Dropped: the card is as you left it");
    }
    let mut text = cards_now(app).await;
    for (is_front, new) in [(true, &s.front), (false, &s.back)] {
        if let (false, Some(card)) = (new.is_empty(), cards::parse(&text).get(s.card).cloned()) {
            text = cards::with_side(&text, &card, is_front, new);
        }
    }
    if let (false, Some(card)) = (s.back.is_empty(), cards::parse(&text).get(s.card).cloned()) {
        text = cards::stamp_quote(&text, &card, &s.quote);
    }
    if put_cards(app, &text).await {
        if let Some(card) = cards::parse(&text).get(s.card) {
            back_to_card(app, card.front_line + 2).await;
        }
        app.focus(Pane::Cards);
        app.say("Taken · read it against the chapter, then Alt+v vets it");
    }
}

/// The topic a new card starts from, with the learner's answer if one is on the sheet.
/// `Err` is a message for the learner.
async fn card_topic(app: App, words: &str) -> Result<(Option<Card>, String, Vec<String>, String), String> {
    let state_card = |key: &str| app.state.peek().cards.get(key).cloned();
    let from = |c: Card, answer: String| (Some(c.clone()), c.item.clone(), c.tags.into_iter().filter(|t| !forge_core::method::is_link(t)).collect::<Vec<_>>(), answer);
    let chapter = app.chapter.peek().clone();
    if !words.is_empty() {
        let needle = words.to_lowercase();
        let state = app.state.peek();
        let hits: Vec<&Card> = state.live_cards().filter(|c| c.kind == "drill" && c.item.to_lowercase().contains(&needle)).collect();
        let here: Vec<&Card> = hits.iter().copied().filter(|c| Some(&c.chapter) == chapter.as_ref()).collect();
        return match (here.as_slice(), hits.as_slice()) {
            ([one], _) | (_, [one]) => Ok(from((*one).clone(), String::new())),
            (_, []) => Err(format!("No topic contains “{words}”.")),
            _ => Err(format!(
                "Several topics contain “{words}”; add a word or two:\n\n{}",
                if here.is_empty() { &hits } else { &here }.iter().take(8).map(|c| format!("- {}", c.item.lines().next().unwrap_or(""))).collect::<Vec<_>>().join("\n")
            )),
        };
    }
    let open = match app.phase.peek().clone() {
        Phase::Awaiting(q) => state_card(&q.key).map(|c| from(c, String::new())),
        Phase::Grading(p) | Phase::Elaborating(p) => state_card(&p.q.key).map(|c| from(c, p.answer)),
        _ => None,
    };
    // The bullet the cursor is on in the Topics pane.
    let mut bullet = None;
    if let Some(slug) = chapter {
        let text = match App::live(app.ed_left) {
            Some(c) => c.text().await.ok(),
            None => None,
        }
        .unwrap_or_else(|| std::fs::read_to_string(app.ws.peek().mastery(&slug)).unwrap_or_default());
        let doc = mastery::parse(&text);
        let line = *app.mastery_line.peek();
        if let Some(topic) = doc.topics.iter().rev().find(|t| t.line <= line && !t.build) {
            let first = |t: &str| t.trim().lines().next().unwrap_or("").trim().to_string();
            let known = app.state.peek().live_cards().find(|c| c.chapter == slug && c.kind == "drill" && first(&c.item) == first(&topic.text)).cloned();
            bullet = Some(match known {
                Some(c) => from(c, String::new()),
                None => (None, topic.text.trim().to_string(), doc.tags.iter().chain(&topic.tags).filter(|t| !forge_core::method::is_link(t)).cloned().collect(), String::new()),
            });
        }
    }
    let last = app.recent.peek().last().and_then(|k| state_card(k)).map(|c| from(c, String::new()));
    // In the Topics pane the bullet under the cursor is what was pointed at; elsewhere an open question comes first.
    // While studying the topics are put away, so a bullet is only meant while editing.
    let found = if *app.layout.peek() != Layout::Mastery {
        open.or(last).or(bullet)
    } else if *app.focus.peek() == Pane::Mastery {
        bullet.or(open).or(last)
    } else {
        open.or(bullet).or(last)
    };
    Ok(found.unwrap_or((None, String::new(), Vec::new(), String::new())))
}

/// Start a card from a topic and open it in the Anki pane, or ask the tutor about the card that is open.
async fn cmd_card(app: App, arg: &str) {
    match arg.trim() {
        "suggest" | "front" | "back" => return suggest_card(app, arg.trim()).await,
        "review" | "check" | "edit" => return review_card(app).await,
        "take" => return take_suggestion(app, true).await,
        "drop" => return take_suggestion(app, false).await,
        _ => {}
    }
    let (card, front, tags, back) = match card_topic(app, arg.trim()).await {
        Ok(found) => found,
        Err(why) => return app.note(&why),
    };
    // Deck and tags are stated for every new card, so it never inherits those of the card above it.
    // The deck is the chapter's book and section under the root deck, there to be changed.
    let of = card.as_ref().map(|c| c.chapter.clone()).or_else(|| app.chapter.peek().clone()).unwrap_or_default();
    let deck = forge_core::anki::deck_for(&app.cfg.peek().anki_deck, app.state.peek().place_of(&of));
    let mut block = format!("\n---\n\nDeck: {deck}\nTags: {}\n", tags.join(", "));
    if let Some(card) = &card {
        let _ = writeln!(block, "Source: {}", card.key);
    }
    let _ = writeln!(block, "\n## Front\n\n{front}\n\n## Back\n\n{back}");
    let mut text = cards_now(app).await.trim_end().to_string();
    // A fresh file is just the empty template: replace it rather than append.
    if cards::parse(&text).iter().all(|c| c.front.trim().is_empty() && c.back.trim().is_empty()) {
        text = block.trim_start_matches("\n---\n\n").to_string();
    } else {
        text.push('\n');
        text.push_str(&block);
    }
    // The new card is the last one; the cursor goes to the line under its Front heading.
    let front_line = cards::parse(&text).last().map_or(1, |c| c.front_line + 2);
    let had_editor = app.ed_cards.peek().is_some() && *app.side.peek() == Some(Pane::Cards);
    if !put_cards(app, &text).await {
        return;
    }
    let (mut list, mut vetting, mut suggestion) = (app.cards_list, app.vetting, app.suggestion);
    list.set(false);
    vetting.set(false);
    suggestion.set(None);
    app.focus(Pane::Cards);
    app.say("Your card · Alt+a asks the tutor · Alt+v vets · Alt+Enter sends");
    // The pane may only now be opening; go to the new card once its editor is there.
    for _ in 0..40 {
        // Read the signals before waiting: nothing may be held across an await.
        let (editor, side) = (App::live(app.ed_cards), *app.side.peek());
        if let (Some(c), Some(Pane::Cards)) = (editor, side) {
            if !had_editor {
                tokio::time::sleep(Duration::from_millis(250)).await;
                // An editor that has just started reads the file itself.
                let _ = c.command("silent! checktime").await;
            }
            if c.command(&format!("normal! {front_line}Gzz")).await.is_ok() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Send the current card, or with `all` every vetted card, to Anki over `AnkiConnect`.
/// A card that was not vetted exactly as it stands is never sent.
pub async fn send_card(app: App, arg: &str) {
    let (everything, duplicate) = (arg.trim() == "all", arg.trim() == "duplicate");
    let mut text = cards_now(app).await;
    let all = cards::parse(&text);
    let targets: Vec<usize> = if everything {
        (0..all.len()).filter(|&i| not_sendable(&text, &all[i]).is_none()).collect()
    } else {
        current_card(app, &all).into_iter().collect()
    };
    let Some(&first) = targets.first() else {
        return app.say(if everything { "No vetted card is waiting to be sent" } else { "No card here" });
    };
    if !everything {
        if let Some(why) = not_sendable(&text, &all[first]) {
            return app.say(&format!("Not sent: {why}"));
        }
    }
    let cfg = app.cfg.peek().clone();
    let anki = Anki::new(&cfg.anki_url);
    let up = anki.available().await;
    let mut anki_up = app.anki_up;
    anki_up.set(Some(up));
    if !up {
        return app.say("Anki is not open · the card stays vetted · /send all sends it once Anki is running with AnkiConnect");
    }
    let (mut added, mut updated, mut twins, mut failed) = (0, 0, 0, None);
    for i in targets {
        // Earlier stamps moved lines, so read the card again each time.
        let Some(card) = cards::parse(&text).get(i).cloned() else { continue };
        if not_sendable(&text, &card).is_some() {
            continue;
        }
        // Notes the other cards here own: never taken for this card's.
        let claimed: Vec<i64> = cards::parse(&text).iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, c)| c.note_id).collect();
        if card.note_id.is_none() && !duplicate {
            if let Ok(Some(twin)) = anki.duplicates(&card, &cfg.anki_note_type, &claimed).await.map(|d| d.into_iter().next()) {
                twins += 1;
                if !everything {
                    app.note(&format!("Anki already has a note with this Front: *{}*. Reword the Front, or `/send duplicate` adds this one as a second note.", twin.front));
                }
                continue;
            }
        }
        // With no deck written on it, a card goes to the deck of the chapter it was made from.
        let home = card.source.as_deref().and_then(|s| s.split_once('/')).map_or_else(|| cfg.anki_deck.clone(), |(chapter, _)| forge_core::anki::deck_for(&cfg.anki_deck, app.state.peek().place_of(chapter)));
        match anki.send(&card, &home, &cfg.anki_note_type, !duplicate, &claimed).await {
            Ok(sent) => {
                let note_id = sent.id();
                text = cards::stamp_note_id(&text, &card, note_id);
                if matches!(sent, forge_core::anki::Sent::Updated(_)) {
                    updated += 1;
                } else {
                    if let forge_core::anki::Sent::Remade { old, .. } = sent {
                        app.note(&format!("This card changed kind (a sentence with gaps, or no longer one), and Anki cannot change the kind of a note. It was added as a new note; the old one ({old}) is still in Anki for you to delete there."));
                    }
                    if matches!(sent, forge_core::anki::Sent::Adopted(_)) {
                        app.note("Anki already had this card from an earlier send that was cut short. It was brought up to date there, not added twice.");
                    }
                    added += 1;
                    app.record(Event::AnkiSent {
                        note_id,
                        deck: if card.deck.is_empty() { home.clone() } else { card.deck.clone() },
                        front: card.front.chars().take(120).collect(),
                        card_key: card.source.clone(),
                    });
                }
            }
            Err(e) => {
                failed = Some(format!("{e:#}"));
                break;
            }
        }
    }
    if added + updated > 0 && put_cards(app, &text).await {
        let line = *app.cards_line.peek();
        back_to_card(app, line).await;
    }
    let mut said = match (everything, added, updated) {
        (false, 1, _) => "Card sent to Anki".to_string(),
        (false, _, 1) => "Card updated in Anki".to_string(),
        (false, ..) => "Not sent".to_string(),
        (true, a, u) => format!("{a} sent to Anki, {u} updated"),
    };
    if twins > 0 {
        if everything {
            let _ = write!(said, " · {twins} skipped: Anki already has that Front");
        } else {
            said.push_str(": Anki already has that Front");
        }
    }
    if let Some(e) = failed {
        let _ = write!(said, " · Anki refused a card: {e}");
    }
    // What was sent goes on to AnkiWeb, so it is on the phone too. Anki does that itself; it is only asked to.
    if added + updated > 0 && anki.sync().await.is_ok() {
        said.push_str(" · Anki asked to sync");
    }
    app.say(&said);
}

/// Open the Anki pane on the list of cards.
fn open_cards(app: App) {
    let (mut list, mut vetting) = (app.cards_list, app.vetting);
    list.set(true);
    vetting.set(false);
    app.focus(Pane::Cards);
}

/// What keeps being forgotten in Anki is asked here again: the topics those cards were made from.
/// Anki is only read; nothing in it changes.
async fn cmd_anki_drill(app: App) {
    let anki = Anki::new(&app.cfg.peek().anki_url);
    let flags = match anki.flags().await {
        Ok(flags) => flags,
        Err(e) => return app.note(&format!("Anki could not be read ({e:#}). Open Anki with the **AnkiConnect** add-on; `/anki status` checks the connection.")),
    };
    let keys: Vec<String> = {
        let state = app.state.peek();
        let mut keys: Vec<String> = flags.iter().filter_map(|f| f.source.clone()).filter(|k| state.cards.get(k).is_some_and(|c| !c.retired)).collect();
        keys.sort();
        keys.dedup();
        keys
    };
    if keys.is_empty() {
        let mut last = app.last_cmd;
        last.set(String::new());
        return app.note(if flags.is_empty() { "No card of yours has lapsed twice or more in Anki: nothing to ask from there." } else { "The cards that keep lapsing in Anki were not made from a topic here, so there is no topic to ask. `/anki status` lists them: rewrite or split them." });
    }
    let scope = Scope::Keys(keys.clone());
    let now = Utc::now();
    let picked = {
        let state = app.state.peek();
        // What was right today has had its turn; the rest, most forgotten first.
        drill::pick_where(&state, &app.sched(), &scope, now, &app.recent.peek(), drill::roll(), |c| !drill::settled(c, now)).map(|c| c.key.clone())
    };
    if let Some(key) = picked {
        let mut mixed = app.mixed;
        mixed.set(spans_chapters(app, &scope));
        ask_card(app, key, "drill", "recall").await;
    } else {
        let mut last = app.last_cmd;
        last.set(String::new());
        app.note(&format!("Every topic behind a card that keeps lapsing in Anki ({}) is answered for today.", keys.len()));
    }
}

async fn cmd_anki(app: App) {
    let anki = Anki::new(&app.cfg.peek().anki_url);
    let up = anki.available().await;
    let mut anki_up = app.anki_up;
    anki_up.set(Some(up));
    if !up {
        app.note("Anki is not reachable. Open Anki with the **AnkiConnect** add-on (code `2055492159`) installed. Cards are only ever added or updated; nothing in Anki's schedule is changed and nothing is deleted.");
        return;
    }
    match anki.flags().await {
        Ok(flags) if flags.is_empty() => app.note("Anki is connected. No sent card has lapsed twice or more."),
        Ok(flags) => {
            let mut md = String::from("**Cards that keep lapsing in Anki** (rewrite or split them, or drill the topic here)\n\n");
            for f in flags.iter().take(20) {
                let _ = writeln!(md, "- {} lapses · {}{}", f.lapses, f.front, f.source.as_ref().map_or_default(|s| format!(" · `{s}`")));
            }
            if flags.iter().any(|f| f.source.is_some()) {
                md.push_str("\n`/anki drill` asks the topics these cards came from.");
            }
            app.note(&md);
        }
        Err(e) => app.error(&format!("Anki: {e:#}")),
    }
}

pub async fn do_sync(app: App, announce: bool) {
    // One sync at a time: a background one gives way, a requested one waits its turn.
    let mut syncing = app.syncing;
    while *syncing.peek() {
        if !announce {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    syncing.set(true);
    do_sync_now(app, announce).await;
    syncing.set(false);
}

async fn do_sync_now(app: App, announce: bool) {
    let root = app.ws.peek().root.clone();
    let mut ss = app.sync_state;
    ss.set("syncing…".to_string());
    let seen = *app.dirty.peek();
    // What is on screen goes to disk first, so the sync carries it.
    for c in app.editors() {
        c.autosave_idle().await;
    }
    // Vim settings nobody has touched are not sent: real ones from another computer simply arrive.
    let settings_before = std::fs::read_to_string(crate::nvim::vimrc_path()).unwrap_or_default();
    let synced = sync::sync_with(&root, &host_name(), crate::nvim::starter_vimrc).await;
    if let Ok(report) = &synced {
        // Vim settings changed here and on another computer: these stay in use, the other's go underneath, commented out.
        for (_, theirs) in report.kept.iter().filter(|(path, _)| path == forge_core::vimrc::NAME) {
            if forge_core::vimrc::keep_other(&root, theirs, crate::nvim::starter_vimrc) || !report.joined.is_empty() {
                app.note("Your Vim settings were changed on this computer and on another. Yours are in use as they were; the other computer's are underneath them, commented out. `/vimrc` shows both.");
            }
        }
    }
    crate::nvim::ensure_vimrc();
    if std::fs::read_to_string(crate::nvim::vimrc_path()).unwrap_or_default() != settings_before {
        // Different settings arrived: every open editor takes them up.
        if let Some(c) = App::live(app.ed_vimrc) {
            let _ = c.reload().await;
        }
        let mut problem = None;
        for c in app.editors() {
            problem = c.apply_vimrc().await.or(problem);
        }
        if synced.as_ref().is_ok_and(|r| r.pulled) {
            app.say("Vim settings from another computer applied to every editor");
        }
        if let Some(p) = problem {
            app.note(&format!("The Vim settings that arrived have a mistake, so the editors run on the built-in defaults plus whatever loaded before it. `/vimrc` opens them.\n\n`{}`", p.lines().last().unwrap_or(&p).trim()));
        }
    }
    match synced {
        Ok(report) => {
            // Text edited here and on another computer: this one stays, the other goes to history.
            // The to-do list changed on both: the two lists become one, nothing dropped.
            for (_, theirs) in report.kept.iter().filter(|(path, _)| path == forge_core::todo::NAME) {
                let path = app.ws.peek().todo();
                let ours = std::fs::read_to_string(&path).unwrap_or_default();
                let merged = forge_core::todo::merge(&ours, theirs);
                if merged != ours && write_atomic(&path, &merged).is_ok() {
                    if let Some(c) = App::live(app.ed_todo) {
                        let _ = c.reload().await;
                    }
                    let (mut dirty, mut text) = (app.dirty, app.todo_text);
                    text.set(merged);
                    *dirty.write() += 1;
                    app.note("Your to-do list was changed on this computer and on another. The two are now one list: every item of both, and anything ticked on either is ticked.");
                }
            }
            // Confusions written for the same chapter on both: one list, every line of both,
            // and each confusion as far along as either computer took it.
            let confusions_file = format!("/{}", forge_core::confusions::NAME);
            let mut merged_confusions = 0;
            for (file, theirs) in report.kept.iter().filter(|(path, _)| path.ends_with(&confusions_file)) {
                let path = app.ws.peek().root.join(file);
                let ours = std::fs::read_to_string(&path).unwrap_or_default();
                let merged = forge_core::confusions::merge(&ours, theirs);
                let _ = app.history().keep(file, theirs, "other computer", Utc::now());
                if merged != ours && write_atomic(&path, &merged).is_ok() {
                    let _ = app.history().keep(file, &merged, "both computers", Utc::now());
                    merged_confusions += 1;
                }
            }
            if merged_confusions > 0 {
                if let Some(c) = App::live(app.ed_confusions) {
                    let _ = c.reload().await;
                }
                let mut dirty = app.dirty;
                *dirty.write() += 1;
                app.refresh_confused();
                app.note("Confusions were written for the same chapter on this computer and on another. They are now one list: every line of both, and each confusion as far along as either took it.");
            }
            let texts: Vec<&(String, String)> = report.kept.iter().filter(|(path, _)| path != forge_core::vimrc::NAME && path != forge_core::todo::NAME && !path.ends_with(&confusions_file)).collect();
            for (path, theirs) in &texts {
                let _ = app.history().keep(path, theirs, "other computer", Utc::now());
            }
            if !texts.is_empty() {
                app.note(&format!(
                    "{} edited on this computer and on another. Yours is kept as it is; the other version is in `/history`.",
                    if texts.len() == 1 { "One text was".to_string() } else { format!("{} texts were", texts.len()) }
                ));
            }
            if report.pulled {
                let gone_before: Vec<String> = app.state.peek().removed.keys().cloned().collect();
                app.reload();
                for c in app.editors() {
                    let _ = c.reload().await;
                }
                // What arrived is checked like everything else: nothing may come back missing or empty.
                verify(app, false).await;
                pair_check(app);
                // Deleted here, then worked on elsewhere: the later work wins and the chapter is back.
                let back: Vec<String> = gone_before.iter().filter(|c| !app.state.peek().removed.contains_key(*c) && app.ws.peek().mastery(c).exists()).map(|c| app.title(c)).collect();
                if !back.is_empty() {
                    app.say(&format!("{} came back: changed on another computer after it was deleted here", back.join(", ")));
                }
                let ws = app.ws.peek().clone();
                let current = app.chapter.peek().clone();
                if let Some(c) = current.as_ref().filter(|c| app.state.peek().removed.contains_key(*c)) {
                    // The open chapter was deleted on another computer.
                    let title = app.title(c);
                    leave_chapter(app);
                    app.say(&format!("{title} was deleted on another computer · /removed brings it back"));
                } else if current.is_none_or(|c| !ws.mastery(&c).exists()) {
                    let mut chapter = app.chapter;
                    chapter.set(app.chapters().into_iter().next());
                }
                places_check(app).await;
            }
            let summary = report.summary();
            ss.set(match (&report.problem, sync::remote(&root).await.is_some()) {
                (Some(_), _) => "sync failed".to_string(),
                (None, false) => "local only".to_string(),
                (None, true) if *app.dirty.peek() != seen => "unsynced changes".to_string(),
                (None, true) => "synced".to_string(),
            });
            if announce || report.problem.is_some() {
                if report.problem.is_some() {
                    app.error(&summary);
                } else {
                    app.note(&summary);
                }
            }
        }
        Err(e) => {
            ss.set("sync failed".to_string());
            app.error(&format!("Sync: {e:#}"));
        }
    }
}

/// Steps as typed: minutes apart, `1 10`, or `none`. As in Anki, at most a day each here.
fn steps_from(value: &str) -> Result<Vec<f32>, String> {
    let wrong = || "minutes, such as `1 10`, each from 0.5 to 1440, or `none`".to_string();
    if value.trim() == "none" {
        return Ok(vec![]);
    }
    let steps: Vec<f32> = value.split([' ', ',']).filter(|w| !w.is_empty()).map(|w| w.trim_end_matches('m').parse::<f32>().map_err(|_| wrong())).collect::<Result<_, _>>()?;
    if steps.is_empty() || steps.len() > 6 || steps.iter().any(|m| !(0.5..=1440.0).contains(m)) {
        return Err(wrong());
    }
    Ok(steps)
}

fn steps_words(steps: &[f32]) -> String {
    if steps.is_empty() { "none".to_string() } else { steps.iter().map(|m| format!("{m}")).collect::<Vec<_>>().join(" ") }
}

fn cmd_set(app: App, arg: &str) {
    let mut parts = arg.split_whitespace();
    let (name, value) = (parts.next().unwrap_or(""), parts.collect::<Vec<_>>().join(" "));
    let mut cfg = app.cfg.peek().clone();
    let result: Result<(), String> = match name {
        "" => {
            app.note(&format!(
                "**Settings** (`/set <name> <value>`)\n\n- `retention` {} (target recall when a topic comes due)\n- `pass-days` {} (unaided pass-days that prove a topic)\n- `span-days` {} (days those passes must span)\n- `partial-is-lapse` {} (a partial sends the topic back to today)\n- `spread` {} (waits of three days or more land a few days either way, so topics learned together do not all return on one day)\n- `learn-steps` {} (minutes; the steps a new topic goes through before it waits whole days, as in Anki)\n- `relearn-steps` {} (minutes; the steps after a miss on a topic that was on a whole-day wait)\n- `model` {}\n- `deck` {}\n- `theme` {}\n- `auto-sync` {}\n- `auto-update` {} (a newer version of the app is installed for the next start)",
                cfg.desired_retention, cfg.mastery_pass_days, cfg.mastery_span_days, cfg.partial_is_lapse, cfg.spread_intervals, steps_words(&cfg.learn_steps), steps_words(&cfg.relearn_steps), cfg.model, cfg.anki_deck, cfg.theme, cfg.auto_sync, cfg.auto_update
            ));
            return;
        }
        "retention" => value.parse::<f32>().ok().filter(|r| (0.7..=0.99).contains(r)).map(|r| cfg.desired_retention = r).ok_or_else(|| "a number from 0.70 to 0.99".into()),
        "pass-days" => value.parse::<usize>().ok().filter(|n| (1..=10).contains(n)).map(|n| cfg.mastery_pass_days = n as _).ok_or_else(|| "a whole number from 1 to 10".into()),
        "span-days" => value.parse::<i64>().ok().filter(|n| (0..=90).contains(n)).map(|n| cfg.mastery_span_days = n as _).ok_or_else(|| "a whole number from 0 to 90".into()),
        "partial-is-lapse" => value.parse::<bool>().map(|b| cfg.partial_is_lapse = b).map_err(|_| "true or false".into()),
        "spread" => value.parse::<bool>().map(|b| cfg.spread_intervals = b).map_err(|_| "true or false".into()),
        "learn-steps" => steps_from(&value).map(|s| cfg.learn_steps = s),
        "relearn-steps" => steps_from(&value).map(|s| cfg.relearn_steps = s),
        "auto-sync" => value.parse::<bool>().map(|b| cfg.auto_sync = b).map_err(|_| "true or false".into()),
        "auto-update" => value.parse::<bool>().map(|b| cfg.auto_update = b).map_err(|_| "true or false".into()),
        "model" if !value.is_empty() => {
            cfg.model.clone_from(&value);
            Ok(())
        }
        "deck" if !value.is_empty() => {
            cfg.anki_deck.clone_from(&value);
            Ok(())
        }
        "theme" if matches!(value.as_str(), "dark" | "light") => {
            cfg.theme.clone_from(&value);
            Ok(())
        }
        "theme" => Err("dark or light".into()),
        "motion" if matches!(value.as_str(), "on" | "off") => {
            cfg.reduce_motion = value == "off";
            Ok(())
        }
        "motion" => Err("on or off".into()),
        _ => Err("one of: retention, pass-days, span-days, partial-is-lapse, model, deck, theme, motion, auto-sync".into()),
    };
    match result {
        Ok(()) => match app.ws.peek().save_config(&cfg) {
            Ok(()) => {
                let mut c = app.cfg;
                c.set(cfg);
                // Mastery and schedules are derived, so a rule change applies to all history at once.
                app.reload();
                app.say(&format!("{name} = {value}"));
            }
            Err(e) => app.error(&format!("Could not save settings: {e:#}")),
        },
        Err(expected) => app.note(&format!("`/set {name}` takes {expected}.")),
    }
}

/// Put new topics text in place for a chapter: through its editor if it is the one open, so
/// what is on screen and what is on disk stay one thing. Kept as a version, and brought into rotation.
async fn write_topics(app: App, chapter: &str, text: &str, note: &str) -> bool {
    let path = app.ws.peek().mastery(chapter);
    let editor = if app.chapter.peek().as_deref() == Some(chapter) { App::live(app.ed_left) } else { None };
    app.keep_history(chapter, &format!("before {note}"));
    let saved = match &editor {
        Some(c) => match c.set_text(text).await {
            Ok(()) => c.save_checked().await.map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        },
        None => write_atomic(&path, text).map_err(|e| format!("{e:#}")),
    };
    if let Err(e) = saved {
        app.error(&format!("Could not save the topics, so nothing was changed: {e}"));
        return false;
    }
    app.keep_history(chapter, note);
    app.sync_mastery(chapter);
    let (mut v, mut dirty) = (app.version, app.dirty);
    *v.write() += 1;
    *dirty.write() += 1;
    true
}

/// The topics of a chapter as they stand now: the editor's text if it is open, else the file.
async fn topics_now(app: App, chapter: &str) -> String {
    if app.chapter.peek().as_deref() == Some(chapter) {
        if let Some(c) = App::live(app.ed_left) {
            if let Ok(t) = c.text().await {
                return t;
            }
        }
    }
    std::fs::read_to_string(app.ws.peek().mastery(chapter)).unwrap_or_default()
}

/// Which of the proposal's numbered lines were asked for: all of them, or `1 3`.
fn picked(arg: &str, n: usize) -> Result<Vec<usize>, String> {
    let words: Vec<&str> = arg.split([' ', ',']).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return Ok((0..n).collect());
    }
    words.iter().map(|w| w.parse::<usize>().ok().filter(|i| (1..=n).contains(i)).map(|i| i - 1).ok_or_else(|| format!("`{w}` is not one of 1 to {n}"))).collect()
}

fn chapter_context(app: App, chapter: &str, topic: &str) -> Context {
    let ws = app.ws.peek().clone();
    let mut excerpt = std::fs::read_to_string(ws.excerpt(chapter)).unwrap_or_default();
    if excerpt_is_blank(&excerpt) {
        excerpt.clear();
    }
    Context { model: app.cfg.peek().model.clone(), excerpt, chapter_title: ws.chapter_title(chapter), topic: topic.to_string(), ..Default::default() }
}

/// `/links`: the tutor suggests which topics build on which and which are easily confused.
/// `/links take [numbers]` writes them into the topics; `/links drop` forgets them.
async fn cmd_links(app: App, arg: &str) {
    use crate::app::Proposal;
    use forge_core::links::Link;
    let mut proposal = app.proposal;
    let (word, rest) = arg.trim().split_once(' ').unwrap_or_else(|| (arg.trim(), ""));
    match word {
        "drop" => {
            let had = matches!(&*proposal.peek(), Some(Proposal::Links { .. }));
            proposal.set(None);
            return app.say(if had { "Dropped · nothing was changed" } else { "No links are waiting" });
        }
        "take" => {
            let Some(Proposal::Links { chapter, links }) = proposal.peek().clone() else {
                return app.note("No links are waiting. `/links` asks the tutor for some.");
            };
            let which = match picked(rest, links.len()) {
                Ok(w) => w,
                Err(why) => return app.note(&format!("{why}. `/links take` takes them all, `/links take 1 3` only those.")),
            };
            let chosen: Vec<Link> = which.iter().map(|i| links[*i].0.clone()).collect();
            let text = topics_now(app, &chapter).await;
            let (new, written) = forge_core::links::add_links(&text, &chosen);
            if written == 0 {
                proposal.set(None);
                return app.say("Nothing to add: those links are already there, or the topics changed since");
            }
            if write_topics(app, &chapter, &new, "links").await {
                proposal.set(None);
                app.say(&format!("{written} {} written into the topics · /history has the version before", if written == 1 { "link" } else { "links" }));
            }
            return;
        }
        "" => {}
        _ => return app.note("`/links` asks the tutor which topics build on which; `/links take [numbers]` writes them in; `/links drop` forgets them."),
    }
    let Some(chapter) = chapter_or_note(app) else { return };
    let Some(tutor) = app.tutor() else {
        return app.note("Suggested links need the tutor (`/key`). Links can be written by hand: `#name::x` on one topic, `#after::x` on the one that builds on it, `#like::x` on two that are easily confused.");
    };
    let text = topics_now(app, &chapter).await;
    let topics: Vec<String> = mastery::parse(&text).topics.into_iter().map(|t| t.text).collect();
    if topics.len() < 2 {
        return app.note("Links run between topics, and this chapter has fewer than two.");
    }
    app.say("asking the tutor…");
    match tutor.suggest_links(&chapter_context(app, &chapter, ""), &topics).await {
        Ok(found) => {
            let short = |n: u32| topics[n as usize - 1].lines().next().unwrap_or("").chars().take(70).collect::<String>();
            let mut so_far = text.clone();
            let links: Vec<(Link, String)> = found
                .iter()
                .map(|l| {
                    let (a, b) = (l.topic as usize, l.other as usize);
                    let why = if l.why.is_empty() { String::new() } else { format!(" ({})", l.why) };
                    if l.relation == "after" {
                        (Link::After { topic: a, on: b }, format!("“{}” comes after “{}”{why}", short(l.topic), short(l.other)))
                    } else {
                        (Link::Like { a, b }, format!("“{}” is easily confused with “{}”{why}", short(l.topic), short(l.other)))
                    }
                })
                // Only what would really be written, each on top of the ones before it: not what is there already, and nothing that goes round in a circle.
                .filter(|(link, _)| {
                    let (next, written) = forge_core::links::add_links(&so_far, std::slice::from_ref(link));
                    so_far = next;
                    written == 1
                })
                .collect();
            if links.is_empty() {
                proposal.set(None);
                return app.note("The tutor found no links worth adding between these topics.");
            }
            let listed: Vec<String> = links.iter().enumerate().map(|(i, (_, line))| format!("{}. {line}", i + 1)).collect();
            app.note(&format!(
                "**Links the tutor suggests** (nothing is written yet)\n\n{}\n\nA topic that comes after another is not begun until that one has been recalled, and recalling it counts toward the other. Take only links that really hold. `/links take` writes them all into the topics, `/links take 1 3` only those, `/links drop` none.",
                listed.join("\n")
            ));
            proposal.set(Some(Proposal::Links { chapter, links }));
            app.say("Links suggested · /links take · /links drop");
        }
        Err(e) => app.error(&format!("The tutor could not suggest links: {e:#}")),
    }
}

/// `/steps`: the tutor breaks a missed topic into smaller questions (questions only).
/// `/steps take [numbers]` puts them in front of the topic; `/steps drop` forgets them.
async fn cmd_steps(app: App, arg: &str) {
    use crate::app::Proposal;
    let mut proposal = app.proposal;
    let (word, rest) = arg.trim().split_once(' ').unwrap_or_else(|| (arg.trim(), ""));
    match word {
        "drop" => {
            let had = matches!(&*proposal.peek(), Some(Proposal::Steps { .. }));
            proposal.set(None);
            return app.say(if had { "Dropped · nothing was changed" } else { "No steps are waiting" });
        }
        "take" => {
            let Some(Proposal::Steps { chapter, topic, steps }) = proposal.peek().clone() else {
                return app.note("No steps are waiting. After a missed topic, `/steps` asks the tutor for some.");
            };
            let which = match picked(rest, steps.len()) {
                Ok(w) => w,
                Err(why) => return app.note(&format!("{why}. `/steps take` takes them all, `/steps take 1 3` only those.")),
            };
            let chosen: Vec<String> = which.iter().map(|i| steps[*i].clone()).collect();
            let text = topics_now(app, &chapter).await;
            let Some(place) = mastery::parse(&text).topics.iter().position(|t| t.text == topic) else {
                proposal.set(None);
                return app.say("That topic is no longer in the chapter as it was, so nothing was added");
            };
            let (new, added) = forge_core::links::add_steps(&text, place + 1, &chosen);
            if added == 0 {
                proposal.set(None);
                return app.say("Nothing to add: those questions are already among the topics");
            }
            if write_topics(app, &chapter, &new, "steps").await {
                proposal.set(None);
                app.say(&format!("{added} smaller {} added in front of the topic · asked before it comes back", if added == 1 { "question" } else { "questions" }));
            }
            return;
        }
        _ => {}
    }
    // Which topic: the words given, else the one just graded.
    let wanted = arg.trim().to_lowercase();
    let card = {
        let state = app.state.peek();
        if wanted.is_empty() {
            app.graded.peek().as_ref().and_then(|(_, p)| state.cards.get(&p.q.key).cloned())
        } else {
            let open = app.chapter.peek().clone();
            state.live_cards().filter(|c| c.kind == "drill" && open.as_ref().is_none_or(|o| &c.chapter == o)).find(|c| c.item.to_lowercase().contains(&wanted)).cloned()
        }
    };
    let Some(card) = card else {
        return app.note(if wanted.is_empty() {
            "`/steps` breaks the topic you just answered into smaller questions. Nothing has been graded in this sitting yet; `/steps <words>` picks the topic containing those words."
        } else {
            "No topic of this chapter contains those words."
        });
    };
    let Some(tutor) = app.tutor() else {
        return app.note("Steps need the tutor (`/key`). Smaller questions can be written by hand in front of the topic.");
    };
    let gaps = app.graded.peek().as_ref().filter(|(_, p)| p.q.key == card.key).map_or_default(|(_, p)| p.feedback.clone());
    app.say("asking the tutor…");
    match tutor.suggest_steps(&context(app, &card), &card.item, &gaps).await {
        Ok(steps) if steps.is_empty() => app.note("The tutor had no smaller questions to offer for this topic."),
        Ok(steps) => {
            let lines: Vec<String> = steps.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect();
            app.note(&format!(
                "**Smaller questions leading up to** “{}” (nothing is written yet)\n\n{}\n\nQuestions only; the answers are yours to recall. `/steps take` puts them in front of the topic, `/steps take 1 3` only those, `/steps drop` none.",
                card.item.lines().next().unwrap_or(""),
                lines.join("\n")
            ));
            proposal.set(Some(Proposal::Steps { chapter: card.chapter.clone(), topic: card.item.clone(), steps }));
            app.say("Steps suggested · /steps take · /steps drop");
        }
        Err(e) => app.error(&format!("The tutor could not suggest steps: {e:#}")),
    }
}

/// How well the schedule has predicted this learner, in plain words.
pub fn calibration_words(c: &forge_core::fit::Calibration) -> String {
    if c.reviews == 0 {
        return "No review has yet come a day or more after the one before it, so there is nothing to compare the schedule's predictions with.".to_string();
    }
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    let gap = (c.predicted - c.recalled) * 100.0;
    let verdict = if gap.abs() < 3.0 {
        "It is predicting you well."
    } else if gap > 0.0 {
        "It expects more than you recall: topics are coming back a little late for you."
    } else {
        "You recall more than it expects: topics are coming back a little early for you."
    };
    let mut lines = vec![format!("Over {} reviews the schedule expected you to recall {} and you recalled {}. {verdict}", c.reviews, pct(c.predicted), pct(c.recalled))];
    for b in &c.bands {
        lines.push(format!("- expected {}–{}: recalled {} ({} reviews)", pct(b.from), pct(b.to), pct(b.recalled), b.reviews));
    }
    lines.join("\n")
}

/// `/fit`: train the schedule on this learner's own history, and take the result only if it predicts better.
async fn cmd_fit(app: App, arg: &str) {
    let current = app.cfg.peek().fsrs_parameters.clone();
    let standard = forge_core::config::Config::default().fsrs_parameters;
    let samples = forge_core::fit::samples(&app.state.peek());
    let adopt = |parameters: Vec<f32>, said: &str| {
        let mut cfg = app.cfg.peek().clone();
        cfg.fsrs_parameters = parameters;
        match app.ws.peek().save_config(&cfg) {
            Ok(()) => {
                let (mut c, mut dirty) = (app.cfg, app.dirty);
                c.set(cfg);
                // Schedules are derived from history, so the new fit applies to all of it at once, on every computer.
                app.reload();
                *dirty.write() += 1;
                app.say(said);
                true
            }
            Err(e) => {
                app.error(&format!("Could not save settings: {e:#}"));
                false
            }
        }
    };
    match arg.trim() {
        "check" => return app.note(&format!("**How well the schedule predicts you**\n\n{}", calibration_words(&forge_core::fit::calibration_of(&samples, &current)))),
        "standard" => {
            if current == standard {
                return app.say("The standard schedule is already the one in use");
            }
            if adopt(standard, "Back on the standard schedule") {
                app.note("The schedule is the standard one again. Due dates are worked out afresh from your history; nothing in the history changed.");
            }
            return;
        }
        "" => {}
        _ => return app.note("`/fit` trains the schedule on your own history and takes the result only if it predicts you better. `/fit check` only shows how well it predicts now; `/fit standard` goes back to the standard schedule."),
    }
    app.say("Fitting the schedule to your history…");
    let before = forge_core::fit::calibration_of(&samples, &current);
    let (trained_on, params) = (samples.clone(), current.clone());
    let fit = tokio::task::spawn_blocking(move || forge_core::fit::fit_samples(trained_on, &params, forge_core::fit::ENOUGH)).await.unwrap_or_else(|e| forge_core::fit::Fit::Failed(e.to_string()));
    let mut text = format!("**Fitting the schedule to you**\n\n{}", forge_core::fit::words(&fit));
    match &fit {
        forge_core::fit::Fit::Better { parameters, .. } => {
            if adopt(parameters.clone(), "The schedule now fits your own history") {
                let _ = write!(
                    text,
                    "\n\nIt is in use now, here and on your other computers after a sync. Due dates are worked out afresh from your history; nothing in the history changed. `/fit standard` goes back.\n\n{}",
                    calibration_words(&forge_core::fit::calibration_of(&samples, parameters))
                );
            }
        }
        forge_core::fit::Fit::Failed(_) => return app.error(&forge_core::fit::words(&fit)),
        _ => {
            let _ = write!(text, "\n\n{}", calibration_words(&before));
            app.say("The schedule stays as it is");
        }
    }
    app.note(&text);
}

fn cmd_tags(app: App) {
    let state = app.state.peek();
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for c in state.live_cards().filter(|c| c.kind == "drill") {
        // The tags that link topics to each other are not subjects to drill.
        for t in c.tags.iter().filter(|t| !forge_core::method::is_link(t)) {
            *counts.entry(t.clone()).or_default() += 1;
        }
    }
    if counts.is_empty() {
        drop(state);
        app.note("No tags yet. `/tag +exam` labels the open chapter (`t` on a chapter in the list does the same), and `#tag` at the end of a topic tags that one topic. `/drill exam` then drills everything with it.");
        return;
    }
    let mut md = String::from("**Tags** (`/drill <tag>` pools every topic under it)\n\n");
    for (tag, n) in counts {
        let _ = writeln!(md, "- `{tag}` {n}");
    }
    drop(state);
    app.note(&md);
}

/// Everything typed in the prompt, and every `:Forge` or key-bound command, lands here.
pub fn run(app: App, input: String) {
    // Typed while the tutor is working: held, and sent when it finishes.
    if *app.phase.peek() == Phase::Busy && !input.trim().is_empty() && input.trim() != "/stop" {
        let mut queued = app.queued;
        queued.set(Some(input));
        return;
    }
    // Typed while an earlier command is still being carried out (an editor saving, a chapter opening):
    // it waits its turn, so commands always take effect in the order they were given.
    let mut waiting = app.waiting;
    if *app.commanding.peek() && input.trim() != "/stop" {
        waiting.write().push_back(input);
        return;
    }
    let mut commanding = app.commanding;
    commanding.set(true);
    go(app, async move {
        // Stopped or finished, the next command is free to start.
        struct Free(Signal<bool>, Signal<std::collections::VecDeque<String>>);
        impl Drop for Free {
            fn drop(&mut self) {
                self.0.set(false);
                self.1.write().clear();
            }
        }
        let _free = Free(app.commanding, app.waiting);
        run_command(app, input, true).await;
        loop {
            let mut queued = app.queued;
            let busy = *app.phase.peek() == Phase::Busy;
            let next = waiting.write().pop_front();
            let next = match next {
                // The tutor started working: what was typed after it is held the usual way.
                Some(n) if busy && !n.trim().is_empty() && n.trim() != "/stop" => {
                    queued.set(Some(n));
                    continue;
                }
                Some(n) => Some(n),
                None if busy => None,
                None => queued.write().take(),
            };
            match next {
                Some(next) => run_command(app, next, true).await,
                None => break,
            }
        }
    });
}

/// A bar key or a click: not echoed into the log.
pub fn run_quiet(app: App, input: String) {
    go(app, async move { run_command(app, input, false).await });
}

pub async fn run_command(app: App, input: String, echo: bool) {
    let input = input.trim().to_string();
    let phase = app.phase.peek().clone();
    app.say("");

    // The API key is never echoed or logged.
    if phase == Phase::AwaitKey {
        app.set_phase(Phase::Idle);
        if input.is_empty() || input.starts_with('/') {
            app.say("Key unchanged");
        } else {
            let key = input.clone();
            match tokio::task::spawn_blocking(move || store_key(&key)).await {
                Ok(Ok(())) => app.note("API key saved in the OS keyring."),
                _ => app.note("The OS keyring is not available, so the key is kept for this session only. Set `ANTHROPIC_API_KEY` in your environment to make it permanent."),
            }
            let mut k = app.api_key;
            k.set(Some(input));
        }
        return;
    }

    if input.is_empty() {
        match phase {
            Phase::Confidence(..) => confidence(app, None).await,
            Phase::DumpPredict { .. } => check_dump(app, None).await,
            Phase::Grading(p) => match p.suggested {
                Some(g) => apply_grade(app, g),
                None => app.say("Your call: 1 Again · 2 Hard · 3 Good · 4 Easy"),
            },
            Phase::GoalDraft { .. } => save_goal(app),
            // Enter with an answer on the sheet hands it in; with none, it says how.
            // Enter with an answer written hands it in and goes straight to its feedback.
            Phase::Awaiting(_) if !answer::parse(&read_sheet(app).await).answer.is_empty() => {
                submit(app).await;
                straight_to_feedback(app).await;
            }
            Phase::Awaiting(_) | Phase::Dumping { .. } => app.say("Alt+Enter submits the sheet"),
            Phase::Idle => {
                let last = app.last_cmd.peek().clone();
                if last.is_empty() {
                    app.say("/next, /drill or /review starts a question");
                } else {
                    Box::pin(run_command(app, last, false)).await;
                }
            }
            _ => {}
        }
        return;
    }

    // A bare digit answers the bar that is showing.
    if let (true, Some(n)) = (input.len() == 1, input.chars().next().and_then(|c| c.to_digit(10)).filter(|n| (1..=4).contains(n))) {
        match phase {
            Phase::Confidence(..) => return confidence(app, Some([25, 50, 75, 95][n as usize - 1])).await,
            Phase::DumpPredict { .. } => return check_dump(app, Some([25, 50, 75, 95][n as usize - 1])).await,
            Phase::Grading(_) => return apply_grade(app, Grade::from_rating(n)),
            _ => {}
        }
    }

    if !input.starts_with('/') {
        if echo {
            app.push(Kind::User, "", &input);
        }
        if let Phase::Elaborating(_) = phase { elaborate(app, input).await } else {
            // Written here and not on the sheet, it is still the answer: a line ending in a
            // question mark is a question for the tutor, anything else is handed in.
            if matches!(phase, Phase::Awaiting(_)) && !input.trim_end().ends_with('?') && answer::parse(&read_sheet(app).await).answer.is_empty() {
                write_sheet(app, &input).await;
                submit(app).await;
                return straight_to_feedback(app).await;
            }
            let Some(tutor) = app.tutor() else {
                app.note("The tutor needs an API key: `/key`. Commands start with `/`; `/help` lists them.");
                return;
            };
            let (open, key) = match &phase {
                Phase::Awaiting(q) => (Some(q.text.clone()), Some(q.key.clone())),
                Phase::Grading(p) => (None, Some(p.q.key.clone())),
                _ => (None, app.recent.peek().last().cloned()),
            };
            let card = key.and_then(|k| app.state.peek().cards.get(&k).cloned());
            let ctx = card.as_ref().map_or_else(|| Context { model: app.cfg.peek().model.clone(), ..Default::default() }, |c| context(app, c));
            let (tx, rx) = unbounded_channel();
            if let Err(e) = stream(app, Kind::Tutor, "", tutor.chat(&ctx, open.as_deref(), &input, &tx), rx).await {
                app.error(&explain(&e));
            }
        }
        return;
    }

    let (cmd, arg) = input.split_once(char::is_whitespace).map_or((input.as_str(), ""), |(c, a)| (c, a.trim()));
    // Vim's `:q!` arrives with its bang; here it means the same as without.
    let cmd = cmd.to_lowercase().trim_end_matches('!').to_string();

    // With a drill or a review under way, `/next` is its next question; `/next chapter` is this chapter's topics in order.
    if cmd == "/next" {
        let last = app.last_cmd.peek().clone();
        if arg.is_empty() && (last.starts_with("/drill") || last.starts_with("/review") || last == "/anki drill") {
            return Box::pin(run_command(app, last, false)).await;
        }
    }
    // Asking for another way of studying leaves the one in hand.
    let starts_question = matches!(cmd.as_str(), "/next" | "/drill" | "/drill-code" | "/review" | "/dump" | "/retrieval-practice" | "/drill-goals") || (cmd == "/anki" && arg == "drill");
    if starts_question {
        let current = app.chapter.peek().clone();
        // Why this chapter cannot be asked from, if it cannot: said once the answer in hand is seen to.
        let mut refused = None;
        if let Some(c) = current {
            for ed in app.editors() {
                ed.autosave().await;
            }
            app.refresh_text();
            if !app.ws.peek().has_text(&c) && matches!(cmd.as_str(), "/next" | "/dump" | "/retrieval-practice") {
                refused = Some("This chapter has no text yet, so its topics cannot be checked and are not asked. `/text` adds it: paste the chapter beside your topics.");
            } else if app.is_wip(&c) && cmd == "/next" {
                refused = Some("This chapter is work in progress, so its topics are not asked yet. `/done` puts them into rotation.");
            }
            app.sync_mastery(&c);
        }
        // Asking for another way of studying leaves the one in hand, and says what became of it.
        if phase == Phase::Busy {
            return app.say("The tutor is still working (Alt+. stops it)");
        }
        let mut last = app.last_cmd;
        let keep = if matches!(cmd.as_str(), "/dump" | "/retrieval-practice") || (arg.starts_with("goals") && !goal_list(app).iter().any(|g| arg.ends_with(&g.id))) {
            String::new()
        } else {
            input.clone()
        };
        // An answer that is written is never dropped for the next question: it is handed in and
        // graded first, and Enter then goes on with what was asked for.
        let mut then_next = app.then_next;
        then_next.set(false);
        let stage = match &phase {
            Phase::Awaiting(q) => {
                let written = !answer::parse(&read_sheet(app).await).answer.is_empty();
                // With nothing written and nothing else to ask, the question stays instead of coming straight back.
                let scope = match cmd.as_str() {
                    "/next" => app.chapter.peek().clone().map(Scope::Chapter),
                    "/drill" if arg.is_empty() => resolve_scope(app, arg),
                    "/drill" => drill::resolve(&app.state.peek(), &app.titled(), arg).ok(),
                    _ => None,
                };
                let only = scope.is_some_and(|scope| drill::only_choice(&app.state.peek(), &scope, Utc::now(), &q.key));
                drill::Stage::Open { written, only }
            }
            // A brain dump that was written is checked, like any answer.
            Phase::Dumping { .. } => drill::Stage::Open { written: !answer::parse(&read_sheet(app).await).answer.is_empty(), only: false },
            Phase::Confidence(..) | Phase::DumpPredict { .. } => drill::Stage::Sure,
            Phase::Grading(p) => drill::Stage::Read { suggested: p.suggested.is_some() },
            _ => drill::Stage::Other,
        };
        let dump = matches!(phase, Phase::Dumping { .. } | Phase::DumpPredict { .. });
        // An answer that is written is never dropped for the next question: it is handed in and
        // graded first, and the question asked for follows its grade.
        let step = drill::on_next(stage);
        if !matches!(step, drill::Step::SetAside | drill::Step::Accept) {
            last.set(keep);
            then_next.set(step.keeps_the_answer() && !dump);
            return match step {
                drill::Step::HandIn => {
                    app.note(if dump { "What you wrote is handed in first, to be checked." } else { "Your answer is handed in first. The next question follows its grade." });
                    submit(app).await;
                    straight_to_feedback(app).await;
                }
                drill::Step::Feedback if dump => check_dump(app, None).await,
                drill::Step::Feedback => confidence(app, None).await,
                drill::Step::GradeFirst => app.say("Grade your answer first: 1 Again · 2 Hard · 3 Good · 4 Easy · /skip leaves it ungraded"),
                _ => {
                    app.focus(Pane::Answer);
                    app.say("This is the only topic to ask here, so it stays open · write the answer, Alt+Enter hands it in · /skip drops it");
                }
            };
        }
        if let Some(why) = refused {
            return app.note(why);
        }
        set_aside(app).await;
        last.set(keep);
    }

    match cmd.as_str() {
        "/next" => cmd_next(app).await,
        "/drill" if arg == "goals" || arg.starts_with("goals ") => cmd_drill_goals(app, arg.strip_prefix("goals").unwrap_or("")).await,
        "/drill-goals" => cmd_drill_goals(app, arg).await,
        "/drill" if arg == "code" || arg.starts_with("code ") => cmd_drill_code(app, arg.strip_prefix("code").unwrap_or("")).await,
        "/drill-code" => cmd_drill_code(app, arg).await,
        "/drill" => cmd_drill(app, arg).await,
        "/review" => cmd_review(app).await,
        "/submit" => submit(app).await,
        "/hint" => match phase {
            Phase::Awaiting(mut q) => {
                let Some(tutor) = app.tutor() else {
                    return app.note("Hints come from the tutor (`/key`). Without it, `/excerpt` lets you look, which also marks the attempt as aided.");
                };
                let Some(card) = app.state.peek().cards.get(&q.key).cloned() else {
                    return app.note("No hint: this question's topic is no longer among the chapter's topics. `/skip` moves on; `/history` has the earlier versions.");
                };
                q.aided = true;
                app.set_phase(Phase::Awaiting(q.clone()));
                let so_far = answer::parse(&read_sheet(app).await).answer;
                let ctx = context(app, &card);
                let (tx, rx) = unbounded_channel();
                if let Err(e) = stream(app, Kind::Tutor, "hint", tutor.hint(&ctx, &q.text, &so_far, &tx), rx).await {
                    app.error(&explain(&e));
                }
            }
            _ => app.say("No open question"),
        },
        // The last thing done is what comes back: a grade, or a move, rename or delete.
        "/undo" if app.graded.peek().is_none() && !app.undo.peek().is_empty() => {
            let restored = app.undo.peek().iter().find_map(|e| match e {
                Event::ChapterRemoved { chapter, removed: false } => Some(chapter.clone()),
                _ => None,
            });
            undo_tree(app).await;
            // Deleted from the prompt while it was open: it is open again, as it was.
            if let Some(chapter) = restored {
                if app.chapter.peek().is_none() && !*app.home.peek() && app.chapters().contains(&chapter) {
                    open_chapter(app, &chapter).await;
                    app.say("Taken back · the chapter is open again");
                }
            }
        }
        "/undo" => undo_grade(app),
        "/skip" => match phase {
            Phase::Awaiting(_) | Phase::Confidence(..) | Phase::Grading(_) | Phase::Dumping { .. } | Phase::DumpPredict { .. } => {
                app.set_phase(Phase::Idle);
                app.say("Dropped without a grade");
            }
            Phase::Elaborating(_) | Phase::GoalDraft { .. } => {
                app.set_phase(Phase::Idle);
                app.say("Skipped. Enter: next question");
                go_on(app);
            }
            _ => app.say("Nothing to skip"),
        },
        "/dump" | "/retrieval-practice" => {
            let Some(chapter) = chapter_or_note(app) else { return };
            let scope = if arg.is_empty() { app.ws.peek().chapter_title(&chapter) } else { arg.to_string() };
            if *app.side.peek() == Some(Pane::Excerpt) {
                app.close_side();
            }
            write_sheet(app, "").await;
            app.set_phase(Phase::Dumping { chapter, scope, started: Instant::now() });
            app.focus(Pane::Answer);
        }
        "/card" => cmd_card(app, arg).await,
        "/send" => send_card(app, arg).await,
        "/vet" => cmd_vet(app, arg).await,
        "/anki" if arg.trim() == "status" => cmd_anki(app).await,
        "/anki" if arg.trim() == "drill" => cmd_anki_drill(app).await,
        "/anki" if arg.trim() == "sync" => {
            let anki = Anki::new(&app.cfg.peek().anki_url);
            match anki.sync().await {
                Ok(()) => app.say("Anki asked to sync · your cards go to AnkiWeb and your phone"),
                Err(e) => app.note(&format!("Anki could not be asked to sync ({e:#}). Open Anki with the **AnkiConnect** add-on (code `2055492159`); `/anki status` checks the connection.")),
            }
        }
        "/anki" | "/cards" => open_cards(app),
        "/go" => handle_key(app, arg),
        // Vim's :q. The side pane closes; from editing, back to studying. The app itself stays.
        "/close" => {
            let focus = *app.focus.peek();
            if app.side.peek().is_some_and(|s| s == focus) && !(focus == Pane::Excerpt && *app.layout.peek() == Layout::Mastery) {
                app.close_side();
            } else if *app.layout.peek() == Layout::Mastery {
                for ed in [app.ed_left, app.ed_excerpt] {
                    if let Some(c) = App::live(ed) {
                        c.autosave().await;
                    }
                }
                app.set_layout(Layout::Study);
                app.focus(Pane::Answer);
            } else if app.side.peek().is_some() {
                app.close_side();
            } else if *app.zoom.peek() {
                let mut zoom = app.zoom;
                zoom.set(false);
                app.say("All panes are back");
            } else {
                // Nothing here can be closed: the study panes always stay, so a :q by habit costs nothing.
                for c in app.editors() {
                    c.autosave().await;
                }
                app.say("Saved · the study panes stay open · Alt+0 chooses a chapter · Alt+? shows what works here");
            }
        }
        "/export" => cmd_export(app, arg).await,
        "/mastery" | "/edit" => cmd_mastery(app, arg).await,
        // The chapter text: the other half of editing a chapter.
        "/text" => {
            if *app.layout.peek() != Layout::Mastery || !arg.trim().is_empty() {
                cmd_mastery(app, arg).await;
            }
            if *app.layout.peek() == Layout::Mastery {
                show_half(app, true).await;
            }
        }
        // The chapter text on top, the tutor below. With a question open it stays a look at the text.
        "/excerpt" if chapter_or_none(app) && (*app.layout.peek() == Layout::Mastery || arg == "edit" || !matches!(&*app.phase.peek(), Phase::Awaiting(_) | Phase::Confidence(..) | Phase::Grading(_) | Phase::Dumping { .. })) => {
            show_half(app, true).await;
        }
        "/study" => {
            app.leave_home();
            app.set_layout(Layout::Study);
            app.focus(Pane::Tutor);
        }
        "/focus" => {
            // Typed at the prompt, it means the pane you were in before.
            let (at, before, zoomed) = (*app.focus.peek(), *app.prev_focus.peek(), *app.zoom.peek());
            if at == Pane::Tutor && !zoomed {
                app.focus(before);
            }
            handle_key(app, "z");
        }
        "/wip" | "/done" => cmd_status(app, cmd == "/wip").await,
        "/history" => cmd_history(app, arg).await,
        "/todo" => cmd_todo(app, arg).await,
        "/stuck" | "/confusions" | "/confused" => cmd_stuck(app, arg).await,
        "/resolve" | "/settle" => cmd_settle(app, arg, forge_core::confusions::Status::Resolved).await,
        "/park" => cmd_settle(app, arg, forge_core::confusions::Status::Parked).await,
        "/reopen" => cmd_settle(app, arg, forge_core::confusions::Status::Open).await,
        "/vimrc" => {
            crate::nvim::ensure_vimrc();
            app.set_layout(Layout::Study);
            app.focus(Pane::Vimrc);
        }
        "/home" => app.go_home(),
        "/chapters" | "/chapter" => app.focus(Pane::Home),
        "/reset" | "/discard" => {
            // Every pane back to normal: drop unsaved buffer changes, reload from
            // disk, close any side pane, and re-centre on the open chapter.
            app.reload();
            for c in app.editors() {
                let _ = c.reload().await;
            }
            app.refresh_text();
            app.close_side();
            // Re-centre: the open chapter's pane, or the Chapters list when none is open.
            match app.chapter.peek().clone() {
                Some(_) => app.focus(if *app.layout.peek() == Layout::Mastery { Pane::Mastery } else { Pane::Answer }),
                None => app.focus(Pane::Home),
            }
            app.say("Reset · every pane is back to what is saved");
        }
        "/open" if arg.is_empty() => app.focus(Pane::Home),
        "/open" => {
            let chapters = app.chapters();
            let hit = chapters.iter().find(|c| c.as_str() == arg).or_else(|| {
                let want = arg.to_lowercase();
                let m: Vec<&String> = chapters.iter().filter(|c| c.contains(&want) || app.title(c).to_lowercase().contains(&want)).collect();
                (m.len() == 1).then(|| m[0])
            });
            if let Some(slug) = hit {
                // Asked for by name from the Home page: the chapter is shown, not just chosen.
                if open_chapter(app, slug).await {
                    app.leave_home();
                }
            } else {
                app.say(&format!("No single chapter matches “{arg}”"));
                app.focus(Pane::Home);
            }
        }
        "/new" => {
            if slugify(arg).is_empty() {
                return app.note("`/new <title>`, for example `/new OSTEP 36 IO devices`.");
            }
            new_chapter(app, arg, None).await;
        }
        "/excerpt" if arg == "edit" => {
            if chapter_or_note(app).is_some() {
                let mut editing = app.excerpt_edit;
                editing.set(true);
                app.focus(Pane::Excerpt);
            }
        }
        "/excerpt" => {
            let mut editing = app.excerpt_edit;
            if *editing.peek() {
                if let Some(c) = App::live(app.ed_excerpt) {
                    let _ = c.save().await;
                }
                editing.set(false);
                let mut v = app.version;
                *v.write() += 1;
            }
            if let Phase::Awaiting(mut q) = phase {
                if !q.aided {
                    q.aided = true;
                    app.set_phase(Phase::Awaiting(q));
                    app.note("Looking at the excerpt with a question open: this attempt now counts as **aided**.");
                }
            }
            app.focus(Pane::Excerpt);
        }
        "/goal" => cmd_goal(app, arg).await,
        "/goals" => app.focus(Pane::Goals),
        "/today" => app.focus(Pane::Today),
        "/tag" => cmd_tag(app, arg).await,
        "/book" => new_shelf(app, "", arg).await,
        "/section" => cmd_section(app, arg).await,
        "/move" => cmd_move(app, arg).await,
        "/rename" => match chapter_or_note(app) {
            Some(c) if !arg.trim().is_empty() => rename_chapter(app, &c, arg).await,
            Some(c) => app.note(&format!("This chapter is “{}”. `/rename <new title>` changes it.", app.title(&c))),
            None => {}
        },
        "/delete" => cmd_delete(app, arg).await,
        "/removed" => cmd_removed(app, arg).await,
        "/verify" => {
            for c in app.editors() {
                c.autosave().await;
            }
            app.say("Checking…");
            verify(app, true).await;
            app.say("Checked");
        }
        "/continue" => resume(app).await,
        "/paste" => cmd_paste(app, arg).await,
        "/tags" => cmd_tags(app),
        "/sync" => do_sync(app, true).await,
        "/update" => update(app, true).await,
        "/remote" => {
            let root = app.ws.peek().root.clone();
            if arg.is_empty() {
                match sync::remote(&root).await {
                    Some(url) => app.note(&format!("Progress syncs to `{url}`.")),
                    None => app.note("Progress is on this computer only. Create an empty **private** git repository, then `/remote <url>`. On another computer, install the app and give it the same `/remote <url>`: your progress appears there."),
                }
            } else {
                match sync::set_remote(&root, arg).await {
                    Ok(()) => do_sync(app, true).await,
                    Err(e) => app.error(&format!("{e:#}")),
                }
            }
        }
        "/key" if arg == "clear" => {
            let _ = tokio::task::spawn_blocking(|| store_key("")).await;
            let mut k = app.api_key;
            k.set(None);
            app.note("API key removed. Answers are self-graded until you set one with `/key`.");
        }
        "/key" => {
            app.set_phase(Phase::AwaitKey);
            app.note("Paste the Anthropic API key and press Enter. It is masked, kept in the OS keyring, and never written to the synced folder. Empty Enter cancels.");
            app.focus(Pane::Tutor);
        }
        "/import" => {
            let path = if arg.is_empty() {
                app.say("Choose your BookDojo folder");
                match rfd::AsyncFileDialog::new().set_title("Choose your BookDojo folder").pick_folder().await {
                    Some(dir) => dir.path().to_path_buf(),
                    None => return app.say("Import cancelled"),
                }
            } else {
                std::path::PathBuf::from(arg.replace('~', &dirs::home_dir().unwrap_or_default().to_string_lossy()))
            };
            let ws = app.ws.peek().clone();
            let sched = app.sched();
            let mut log = app.log;
            let result = import::import_bookdojo(&path, &ws, &mut log.write(), &sched);
            match result {
                Ok(report) => {
                    app.reload();
                    // Register topics written after the old tool last synced them.
                    let mut changed = 0;
                    for slug in app.chapters() {
                        changed += usize::from(app.sync_mastery(&slug).is_some());
                    }
                    places_check(app).await;
                    app.note(&format!("{}. {changed} chapters had topics the old tool never registered; they are in now.", report.summary()));
                    if app.chapter.peek().is_none() {
                        if let Some(first) = app.chapters().first() {
                            open_chapter(app, first).await;
                        }
                    }
                }
                Err(e) => app.error(&format!("Import: {e:#}")),
            }
        }
        "/set" => cmd_set(app, arg),
        "/fit" => cmd_fit(app, arg).await,
        "/links" => cmd_links(app, arg).await,
        "/steps" => cmd_steps(app, arg).await,
        "/theme" => cmd_set(app, &format!("theme {arg}")),
        // Out of whatever is going on: the tutor stops, an open question is set aside.
        "/stop" | "/exit" => {
            let was = app.phase.peek().clone();
            if was == Phase::Busy {
                stop(app);
            } else if was == Phase::Idle {
                if app.last_cmd.peek().is_empty() {
                    app.say("Nothing is open · /next, /drill, /drill-code or /review starts");
                } else {
                    end_run(app);
                    app.say("Stopped · /next, /drill, /drill-code or /review starts another");
                }
            } else {
                // Stopping does not drop a written answer either: it is graded, and that is the end of the run.
                let stage = match &was {
                    Phase::Awaiting(_) | Phase::Dumping { .. } => drill::Stage::Open { written: !answer::parse(&read_sheet(app).await).answer.is_empty(), only: false },
                    Phase::Confidence(..) | Phase::DumpPredict { .. } => drill::Stage::Sure,
                    Phase::Grading(p) => drill::Stage::Read { suggested: p.suggested.is_some() },
                    _ => drill::Stage::Other,
                };
                let mut last = app.last_cmd;
                match drill::on_next(stage) {
                    drill::Step::HandIn => {
                        last.set(String::new());
                        app.note("Your answer is handed in before the drill stops: grade it and that is the end.");
                        submit(app).await;
                        straight_to_feedback(app).await;
                    }
                    drill::Step::Feedback => {
                        last.set(String::new());
                        if matches!(was, Phase::DumpPredict { .. }) { check_dump(app, None).await } else { confidence(app, None).await }
                    }
                    drill::Step::GradeFirst => {
                        last.set(String::new());
                        app.say("Grade your answer first: 1 Again · 2 Hard · 3 Good · 4 Easy · /skip leaves it ungraded");
                    }
                    _ => {
                        set_aside(app).await;
                        end_run(app);
                        app.say("Left · /next, /drill, /drill-code or /review starts another");
                    }
                }
            }
        }
        "/clear" => {
            if phase == Phase::Busy {
                return app.say("The tutor is still writing (Alt+. stops it)");
            }
            let mut feed = app.feed;
            // With a question in hand, it and what was said about it stay on screen.
            let keep = if phase == Phase::Idle { None } else { feed.peek().iter().rposition(|e| e.kind == Kind::Question) };
            match keep {
                Some(from) => drop(feed.write().drain(..from)),
                None => feed.write().clear(),
            }
            app.say("Cleared · every answer and grade is kept");
        }
        "/here" => app.note(&here(app)),
        "/help" => {
            let mut md = String::from("**Commands**\n\n");
            for (name, args, what) in COMMANDS {
                let _ = writeln!(md, "- `{name}{}{args}` {what}", if args.is_empty() { "" } else { " " });
            }
            md.push('\n');
            md.push_str(KEYS_HELP);
            app.note(&md);
        }
        other => app.note(&format!("No command `{other}`. `/help` lists them.")),
    }
}

/// Alt-layer keys, already filtered by the page script.
pub fn handle_key(app: App, key: &str) {
    let side = *app.side.peek();
    let focus = *app.focus.peek();
    // On the Home page the only two panes are the chapters and the tutor below:
    // j/l move down to the tutor, k/h back up to the chapters. Everything else
    // (0, /, command keys) runs as usual and leaves Home when it should.
    if *app.home.peek() {
        match key {
            "j" | "l" => return app.focus(Pane::Tutor),
            "k" | "h" => return app.focus(Pane::Home),
            _ => {}
        }
    }
    let editing = *app.layout.peek() == Layout::Mastery;
    // Left to right: what the mode shows, then the side pane.
    let mut order = vec![if editing { Pane::Mastery } else { Pane::Answer }];
    order.extend(side);
    let column = |p: Pane| if p == Pane::Tutor { Pane::Answer } else { p };
    match key {
        // Topics live in editing, the answer sheet in studying: asking for one goes there.
        "1" => {
            if !editing && app.chapter.peek().is_some() {
                app.set_layout(Layout::Mastery);
            }
            go(app, async move { show_half(app, false).await });
        }
        "2" => {
            if editing {
                app.set_layout(Layout::Study);
            }
            app.focus(Pane::Answer);
        }
        "3" | "j" => app.focus(Pane::Tutor),
        "4" => run_quiet(app, "/excerpt".into()),
        // Again from inside the pane: back and forth between the list and the editor.
        "5" => {
            if focus == Pane::Cards {
                let (mut list, mut vetting) = (app.cards_list, app.vetting);
                let now = !*list.peek();
                list.set(now);
                vetting.set(false);
            }
            app.focus(Pane::Cards);
        }
        "v" => run_quiet(app, "/vet this".into()),
        "a" => run_quiet(app, "/card suggest".into()),
        "6" => app.focus(Pane::Goals),
        "7" => app.focus(Pane::Today),
        "9" => run_quiet(app, "/todo".into()),
        "8" => run_quiet(app, "/confusions".into()),
        "0" => app.go_home(),
        "m" => run_quiet(app, if *app.layout.peek() == Layout::Mastery { "/study".into() } else { "/mastery".into() }),
        "w" => run_quiet(app, "/wip".into()),
        "f" => run_quiet(app, "/done".into()),
        // Back and forth between the last two chapters.
        "b" => {
            if let Some(prev) = app.prev_chapter.peek().clone() {
                go(app, async move {
                    open_chapter(app, &prev).await;
                });
            } else {
                app.focus(Pane::Home);
            }
        }
        // Editing has two halves, one at a time: left is the topics, right the chapter text.
        "h" | "l" if editing && (side.is_none() || app.text_half()) => {
            let text = key == "l";
            go(app, async move { show_half(app, text).await });
        }
        "h" | "l" => {
            let at = order.iter().position(|p| *p == column(focus)).unwrap_or(0) as i32;
            let to = (at + if key == "h" { -1 } else { 1 }).clamp(0, (order.len() as i32 - 1).max(0));
            if let Some(pane) = order.get(to as usize) {
                app.focus(*pane);
            }
        }
        "k" if *app.layout.peek() == Layout::Mastery => app.focus(Pane::Mastery),
        "k" => app.focus(Pane::Answer),
        "o" => {
            let before = *app.prev_focus.peek();
            app.focus(before);
        }
        "q" => app.close_side(),
        "z" => {
            let mut zoom = app.zoom;
            let now = !*zoom.peek();
            zoom.set(now);
        }
        "p" | "P" => {
            let mut palette = app.palette;
            palette.set(true);
        }
        "/" => {
            let mut input = app.input;
            input.set("/".to_string());
            app.focus(Pane::Tutor);
        }
        "Enter" => {
            if focus == Pane::Cards {
                go(app, async move { send_card(app, "").await });
            } else {
                go(app, async move { submit(app).await });
            }
        }
        "n" => run_quiet(app, "/next".into()),
        "d" => run_quiet(app, "/drill".into()),
        "x" => run_quiet(app, "/drill-code".into()),
        "r" => run_quiet(app, "/review".into()),
        "c" => run_quiet(app, "/card".into()),
        "t" => run_quiet(app, "/today".into()),
        "." if *app.phase.peek() == Phase::Busy => stop(app),
        "." => run_quiet(app, "/stop".into()),
        "e" => {
            if let Some(c) = App::live(app.ed_cards) {
                go(app, async move {
                    let _ = c.lua("pcall(vim.diagnostic.goto_next, { float = false })", vec![]).await;
                });
                app.focus(Pane::Cards);
            }
        }
        "g" => app.say("grade: 1 Again · 2 Hard · 3 Good · 4 Easy · Enter accepts"),
        "?" => run_quiet(app, "/here".into()),
        ";" => {
            let mut leader = app.leader;
            leader.set(true);
        }
        // Resize: the column that has focus, or the tutor dock's height.
        "H" | "L" => {
            let step = if key == "L" { 2.0 } else { -2.0 };
            let s = *app.sizes.peek();
            match focus {
                Pane::Mastery => app.resize(0, s[0] + step),
                p if p.is_side() => app.resize(1, s[1] - step),
                _ if side.is_some() => app.resize(1, s[1] - step),
                _ => app.resize(0, s[0] + step),
            }
        }
        "J" | "K" => {
            let s = *app.sizes.peek();
            app.resize(2, s[2] + if key == "K" { 4.0 } else { -4.0 });
        }
        // A row dragged on Home and dropped: ["from", "onto", "into" | "before" | "after"].
        k if k.starts_with("drop:") => {
            if let Ok(parts) = serde_json::from_str::<Vec<String>>(&k[5..]) {
                if let [from, target, side] = parts.as_slice() {
                    let (from, target, side) = (from.clone(), target.clone(), side.clone());
                    go(app, async move { drop_on(app, &from, &target, &side).await });
                }
            }
        }
        k if k.starts_with("size:") => {
            let mut it = k[5..].split(':');
            if let (Some(which), Some(v)) = (it.next().and_then(|w| w.parse::<usize>().ok()), it.next().and_then(|v| v.parse::<f32>().ok())) {
                if which < 3 {
                    app.resize(which, v);
                }
            }
        }
        k if k.starts_with("leader:") => {
            let mut leader = app.leader;
            leader.set(false);
            if let Some((_, _, cmd)) = LEADER.iter().flat_map(|(_, keys)| keys.iter()).find(|(key, _, _)| *key == &k[7..]) {
                match *cmd {
                    "zoom" => handle_key(app, "z"),
                    "back" => handle_key(app, "b"),
                    "close" => handle_key(app, "q"),
                    "palette" => handle_key(app, "p"),
                    // Commands that need a word from you wait in the prompt.
                    cmd if cmd.ends_with(' ') => {
                        let mut input = app.input;
                        input.set(cmd.to_string());
                        app.focus(Pane::Tutor);
                    }
                    "theme" => {
                        let next = if app.cfg.peek().theme == "light" { "dark" } else { "light" };
                        run_quiet(app, format!("/set theme {next}"));
                    }
                    cmd => run_quiet(app, cmd.to_string()),
                }
            }
        }
        k if k.starts_with("g:") => {
            let k = &k[2..];
            let input = if k == "Enter" { String::new() } else { k.to_string() };
            if matches!(input.as_str(), "" | "1" | "2" | "3" | "4") && matches!(*app.phase.peek(), Phase::Grading(_) | Phase::Confidence(..) | Phase::DumpPredict { .. }) {
                go(app, async move { run_command(app, input, false).await });
            }
        }
        _ => {}
    }
}

/// Sync shortly after the last change, so closing the app loses nothing.
pub fn schedule_sync(app: App) {
    let stamp = *app.dirty.peek();
    spawn_forever(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        if *app.dirty.peek() == stamp && app.cfg.peek().auto_sync {
            if *app.syncing.peek() {
                schedule_sync(app);
            } else {
                do_sync(app, false).await;
            }
        }
    });
}

/// Keys of the to-do pane: Enter ticks or unticks the line, and a new line under an item starts the next one.
pub const TODO_LUA: &str = r"
local function tick()
  local line = vim.api.nvim_get_current_line()
  local new
  if line:match('^%s*%- %[ ?%]') then new = line:gsub('^(%s*%- )%[ ?%]', '%1[x]', 1)
  elseif line:match('^%s*%- %[[xX]%]') then new = line:gsub('^(%s*%- )%[[xX]%]', '%1[ ]', 1)
  elseif line:match('^%s*$') then return
  else new = line:gsub('^(%s*)%-? ?', '%1- [ ] ', 1) end
  vim.api.nvim_set_current_line(new)
end
local function setup()
  vim.keymap.set('n', '<CR>', tick, { buffer = true, silent = true })
  vim.keymap.set('n', 'o', 'o- [ ] ', { buffer = true })
  vim.keymap.set('n', 'O', 'O- [ ] ', { buffer = true })
  vim.keymap.set('i', '<CR>', function()
    local line = vim.api.nvim_get_current_line()
    if line:match('^%s*%- %[[ xX]?%]%s*$') then return '<C-u>' end
    if line:match('^%s*%- %[[ xX]?%]') then return '<CR>- [ ] ' end
    return '<CR>'
  end, { buffer = true, expr = true })
end
vim.api.nvim_create_autocmd('BufEnter', { callback = setup })
setup()
";

/// Keys of the Confusions pane: Enter moves the confusion the cursor is in one step on
/// (open, settled, parked, open again). One settled this way becomes a topic when the
/// pane is saved, as with `/resolve`. Writing is plain Vim, so a confusion can run as
/// deep as it needs; only a bullet at the left edge starts a new one.
pub const CONFUSIONS_LUA: &str = r"
local function step()
  local last = vim.api.nvim_win_get_cursor(0)[1]
  local lines = vim.api.nvim_buf_get_lines(0, 0, last, false)
  local at, code = nil, false
  for i, line in ipairs(lines) do
    local fence = line:match('^%s*```') ~= nil
    if not code and not fence and (line:match('^[-*] ') or line == '-') then at = i end
    if fence then code = not code end
  end
  if not at then return end
  local line = lines[at]
  local new
  if line:match('^[-*] %[ ?%]') then new = line:gsub('^([-*] )%[ ?%]', '%1[x]', 1)
  elseif line:match('^[-*] %[[xX]%]') then new = line:gsub('^([-*] )%[[xX]%]', '%1[~]', 1)
  elseif line:match('^[-*] %[~%]') then new = line:gsub('^([-*] )%[~%]', '%1[ ]', 1)
  elseif line == '-' then return
  else new = line:gsub('^([-*]) ', '%1 [x] ', 1) end
  vim.api.nvim_buf_set_lines(0, at - 1, at, false, { new })
end
local function setup()
  vim.keymap.set('n', '<CR>', step, { buffer = true, silent = true })
end
vim.api.nvim_create_autocmd('BufEnter', { callback = setup })
setup()
";

/// Each confusion settled since the last look becomes a topic of the chapter, once: by
/// `/resolve`, or by Enter in the pane and a save. How many did. One whose topic is
/// already there, or was settled before, is left alone, so a topic the learner deleted
/// does not come back.
pub async fn settled_to_topics(app: App, chapter: &str) -> usize {
    use forge_core::confusions::{self, Status};
    let after = std::fs::read_to_string(app.ws.peek().confusions(chapter)).unwrap_or_default();
    let mut base = app.confusions_base;
    let before = base.peek().clone();
    base.set((chapter.to_string(), after.clone()));
    if before.0 != chapter {
        return 0;
    }
    let name = |head: &str| head.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let was: Vec<String> = confusions::parse(&before.1).into_iter().filter(|i| i.status == Status::Resolved).map(|i| name(&i.head)).collect();
    let mut topics = topics_now(app, chapter).await;
    let mut added = 0;
    for item in confusions::parse(&after) {
        if item.status != Status::Resolved || item.head.trim().is_empty() || was.contains(&name(&item.head)) {
            continue;
        }
        let bullet = confusions::as_topic(&item.head);
        if topics.contains(bullet.trim()) {
            continue;
        }
        if let Some(with) = forge_core::mastery::add_topic(&topics, &bullet) {
            topics = with;
            added += 1;
        }
    }
    if added > 0 && !write_topics(app, chapter, &topics, "topic from a settled confusion").await {
        return 0;
    }
    added
}

/// Point the confusions editor, if it is running, at a chapter's file. Saved first, so
/// what was written stays with the chapter it was written for. False if it could not be done.
pub async fn point_confusions(app: App, chapter: &str) -> bool {
    let file = app.ws.peek().confusions(chapter);
    if let Some(c) = App::live(app.ed_confusions) {
        if !file.exists() {
            let _ = write_atomic(&file, "");
        }
        if c.file() != file {
            // (Opening another file saves the one that is open first.)
            if let Err(e) = c.open_checked(&file).await {
                app.error(&format!("Could not open that chapter's confusions; you are still in the chapter you were in. ({e})"));
                return false;
            }
        }
    }
    let on_disk = std::fs::read_to_string(&file).unwrap_or_default();
    let mut base = app.confusions_base;
    if base.peek().0 != chapter {
        base.set((chapter.to_string(), on_disk.clone()));
    }
    let mut held = app.confusions_text;
    held.set(on_disk);
    true
}

/// The open chapter's confusions as they stand now: the editor's text if the pane is open, else the file.
async fn confusions_now(app: App, chapter: &str) -> String {
    if app.chapter.peek().as_deref() == Some(chapter) {
        if let Some(c) = App::live(app.ed_confusions) {
            if let Ok(text) = c.text().await {
                return text;
            }
        }
    }
    std::fs::read_to_string(app.ws.peek().confusions(chapter)).unwrap_or_default()
}

/// Write a chapter's confusions, through the editor when the pane is open. What was
/// there before is in the history first.
async fn write_confusions(app: App, chapter: &str, text: &str, note: &str) -> bool {
    let path = app.ws.peek().confusions(chapter);
    let name = crate::app::confusions_name(chapter);
    if let Ok(before) = std::fs::read_to_string(&path) {
        let _ = app.history().keep(&name, &before, &format!("before {note}"), Utc::now());
    }
    let live = if app.chapter.peek().as_deref() == Some(chapter) { App::live(app.ed_confusions) } else { None };
    // The command that asked for this says what happened; the save it causes says nothing over it.
    let mut quiet = app.confusions_quiet;
    quiet.set(true);
    spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        quiet.set(false);
    });
    let through_editor = match &live {
        Some(c) => c.set_text(text).await.is_ok() && c.save_checked().await.is_ok(),
        None => false,
    };
    if !through_editor {
        if let Err(e) = write_atomic(&path, text) {
            app.error(&format!("Could not save the confusions, so nothing was changed: {e:#}"));
            return false;
        }
        if let Some(c) = &live {
            let _ = c.reload().await;
        }
    }
    let _ = app.history().keep(&name, text, note, Utc::now());
    if app.chapter.peek().as_deref() == Some(chapter) {
        let mut held = app.confusions_text;
        held.set(text.to_string());
    }
    app.refresh_confused();
    let (mut v, mut dirty) = (app.version, app.dirty);
    *v.write() += 1;
    *dirty.write() += 1;
    sync_after_save(app);
    true
}

/// `/confusions` opens the chapter's confusions; `/confusions <words>` writes one down first.
/// The file sits beside the chapter's topics and text, so it syncs, is in every
/// export and backup, and has its history.
async fn cmd_stuck(app: App, arg: &str) {
    let Some(chapter) = chapter_or_note(app) else { return };
    let path = app.ws.peek().confusions(&chapter);
    if !path.exists() {
        if let Err(e) = write_atomic(&path, "") {
            return app.error(&format!("Could not start the confusions of this chapter: {e:#}"));
        }
    }
    let words = arg.trim();
    if !words.is_empty() {
        let now = confusions_now(app, &chapter).await;
        let new = forge_core::confusions::add(&now, words);
        if !write_confusions(app, &chapter, &new, "confusion written down").await {
            return;
        }
        let open = forge_core::confusions::counts(&new).0;
        app.say(&format!("Written down · {open} open in {} · the tutor aims at them and points you to the text", app.title(&chapter)));
    }
    app.focus(Pane::Confusions);
}

/// The confusions of a chapter, numbered as `/resolve`, `/park` and `/reopen` count them.
fn confusions_listed(text: &str) -> String {
    use forge_core::confusions::Status;
    forge_core::confusions::parse(text)
        .iter()
        .filter(|i| !(i.head.is_empty() && i.body.iter().all(|l| l.trim().is_empty())))
        .enumerate()
        .map(|(n, i)| format!("{}. {} {}", n + 1, match i.status { Status::Open => "open ·", Status::Parked => "parked ·", Status::Resolved => "settled ·" }, i.head))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `/resolve <n> <what settles it>`, `/park <n>`, `/reopen <n>`. Settling takes the
/// learner's own words, and the confusion then joins the chapter's topics so it is
/// asked again: what was worked out once is kept by being retrieved.
async fn cmd_settle(app: App, arg: &str, to: forge_core::confusions::Status) {
    use forge_core::confusions::{self, Status};
    let Some(chapter) = chapter_or_note(app) else { return };
    let now = confusions_now(app, &chapter).await;
    let items: Vec<confusions::Item> = confusions::parse(&now).into_iter().filter(|i| !(i.head.is_empty() && i.body.iter().all(|l| l.trim().is_empty()))).collect();
    let verb = match to {
        Status::Resolved => "/resolve",
        Status::Parked => "/park",
        Status::Open => "/reopen",
    };
    if items.is_empty() {
        return app.note("This chapter has no confusions written down. `/confusions <what confuses you>` writes one; `Alt+8` opens the pane.");
    }
    let mut words = arg.trim().splitn(2, char::is_whitespace);
    let first = words.next().unwrap_or_default();
    let (n, rest) = first.parse::<usize>().map_or_else(
        |_| {
            // With no number, the only one it can be: the single confusion not yet in that state.
            let can: Vec<usize> = items.iter().enumerate().filter(|(_, i)| i.status != to).map(|(k, _)| k + 1).collect();
            (if can.len() == 1 { Some(can[0]) } else { None }, arg.trim().to_string())
        },
        |n| (Some(n), words.next().unwrap_or_default().trim().to_string()),
    );
    let Some(n) = n.filter(|n| (1..=items.len()).contains(n)) else {
        return app.note(&format!("Which one? `{verb} <number>`:\n\n{}", confusions_listed(&now)));
    };
    let item = &items[n - 1];
    if item.status == to {
        return app.say(&format!("“{}” is already {}", item.head, match to { Status::Resolved => "settled", Status::Parked => "parked", Status::Open => "open" }));
    }
    // Whatever this settles is looked for against the confusions as they are now.
    let mut base = app.confusions_base;
    base.set((chapter.clone(), now.clone()));
    let new = match to {
        Status::Resolved => {
            if rest.is_empty() {
                return app.note(&format!("Say what settles it, in your own words: `/resolve {n} <what settles it>`. Writing it out is what makes it stick; a tick alone does not.\n\n“{}”", item.head));
            }
            confusions::resolve(&now, n, &rest)
        }
        _ => confusions::set(&now, n, to),
    };
    let Some(new) = new else { return app.error("That confusion could not be changed; nothing was written.") };
    if !write_confusions(app, &chapter, &new, match to { Status::Resolved => "confusion settled", Status::Parked => "confusion parked", Status::Open => "confusion reopened" }).await {
        return;
    }
    let open = confusions::counts(&new).0;
    let left = if open == 0 { "none left open".to_string() } else { format!("{open} still open") };
    match to {
        Status::Parked => app.say(&format!("Parked · {left} · /reopen {n} brings it back")),
        Status::Open => app.say(&format!("Open again · {left}")),
        Status::Resolved => {
            // It becomes a topic, so it is asked again and graded against the text like any other.
            let added = settled_to_topics(app, &chapter).await > 0;
            app.say(&if added {
                format!("Settled · {left} · it is now a topic, so it is asked again later · delete that line in Topics if you would rather not")
            } else {
                format!("Settled · {left}")
            });
        }
    }
}

/// `/todo` opens the list; `/todo <words>` adds an item first. The list is a file of its
/// own in the study folder, so it syncs and is in every export and backup.
async fn cmd_todo(app: App, arg: &str) {
    let path = app.ws.peek().todo();
    if !path.exists() {
        if let Err(e) = write_atomic(&path, "") {
            return app.error(&format!("Could not start the to-do list: {e:#}"));
        }
    }
    let words = arg.trim();
    if !words.is_empty() {
        let live = App::live(app.ed_todo);
        let now = match &live {
            Some(c) => c.text().await.ok(),
            None => None,
        }
        .unwrap_or_else(|| std::fs::read_to_string(&path).unwrap_or_default());
        let new = forge_core::todo::add(&now, words);
        let kept = match &live {
            Some(c) => c.set_text(&new).await.is_ok() && c.save_checked().await.is_ok(),
            None => false,
        };
        if !kept {
            if let Err(e) = write_atomic(&path, &new) {
                return app.error(&format!("Could not add to the to-do list: {e:#}"));
            }
            if let Some(c) = &live {
                let _ = c.reload().await;
            }
        }
        let (mut dirty, mut text) = (app.dirty, app.todo_text);
        text.set(new.clone());
        *dirty.write() += 1;
        let (open, _) = forge_core::todo::counts(&new);
        app.say(&format!("Added · {open} to do"));
        sync_after_save(app);
    }
    if *app.layout.peek() == Layout::Mastery {
        app.set_layout(Layout::Study);
    }
    app.focus(Pane::Todo);
}

/// What can be done right now, from the pane, chapter and moment the learner is in.
/// Look for a newer release and install it the way this copy was installed.
/// At start it is quiet unless there is something to say; asked for, it always answers.
pub async fn update(app: App, asked: bool) {
    use forge_core::update::{install, installed, latest, newer, Installed};
    let current = &forge_core::update::current(env!("CARGO_PKG_VERSION"));
    let tag = match latest().await {
        Ok(tag) => tag,
        Err(e) => {
            if asked {
                app.note(&format!("Could not look for a newer version: {e:#}. Nothing was changed."));
            }
            return;
        }
    };
    if !newer(current, &tag) {
        if asked {
            app.say(&format!("This is the latest version ({current})"));
        }
        return;
    }
    let how = std::env::current_exe().map_or(Installed::Other, |exe| installed(&exe));
    if how == Installed::Other {
        app.note(&format!("Version {} is out; this is {current}. This copy was not put here by the installer or by cargo, so it is updated the way it was built.", tag.trim_start_matches('v')));
        return;
    }
    if !asked && !app.cfg.peek().auto_update {
        app.say(&format!("Version {} is out · /update installs it", tag.trim_start_matches('v')));
        return;
    }
    app.say(&format!("Installing version {}…", tag.trim_start_matches('v')));
    match install(how).await {
        Ok(()) => app.note(&format!(
            "Version {} is installed. This window carries on as it is; the new version opens the next time you start the app. Your study data and settings were not touched. `/set auto-update false` turns this off.",
            tag.trim_start_matches('v')
        )),
        Err(e) => app.note(&format!("Version {} is out, but it could not be installed: {e:#}. Nothing was changed; `/update` tries again.", tag.trim_start_matches('v'))),
    }
}

pub fn here(app: App) -> String {
    let focus = *app.focus.peek();
    let chapter = app.chapter.peek().clone();
    let wip = chapter.as_ref().is_some_and(|c| app.is_wip(c));
    let title = chapter.as_ref().map_or_else(|| "no chapter open".to_string(), |c| app.title(c));
    let mut out = format!("**Here:** {} · {title}{}\n\n", focus.name(), if wip { " · WIP" } else { "" });
    let mut add = |what: &str, how: &str| {
        let _ = writeln!(out, "- {what}: {how}");
    };
    match &*app.phase.peek() {
        Phase::Busy => add("The tutor is working", "`Alt+.` stops it"),
        Phase::Awaiting(_) | Phase::Dumping { .. } => {
            add("A question is open", "write in the Answer pane (`Alt+2`), `Alt+Enter` hands it in");
            add("Stuck", "`/hint` for a nudge, `/skip` to leave it for later");
        }
        Phase::Confidence(..) | Phase::DumpPredict { .. } => add("One key", "`1` to `4` for how sure you are, `Enter` skips"),
        Phase::Grading(_) => {
            add("Grade it", "`1` Again · `2` Hard · `3` Good · `4` Easy · `Enter` takes the tutor's suggestion");
            add("Then", "`/undo` takes a grade back, `/steps` breaks a failed topic into smaller questions");
        }
        Phase::Elaborating(_) => add("A follow-up is open", "answer in the prompt, or `/skip`"),
        Phase::AwaitKey => add("The next line is your API key", "paste and `Enter`; an empty `Enter` cancels"),
        Phase::GoalDraft { .. } => add("A goal is drafted", "`Enter` saves it, `/skip` drops it"),
        Phase::Idle => match (&chapter, wip) {
            (None, _) => add("Start", "`Alt+0` or `/home` chooses a chapter · `/new <title>` starts one"),
            (Some(_), true) => {
                add("Write this chapter", "`/mastery` for its topics, `/text` for its text (`Alt+1`, `Alt+4`)");
                add("Finish it", "`/done` (`Alt+f`) puts its topics into your reviews; until then it stays in progress");
            }
            (Some(_), false) => {
                add("Study", "`/next` (`Alt+n`) asks what is due · `/drill` (`Alt+d`) · `/drill-code` (`Alt+x`) · `/review` (`Alt+r`)");
                add("Change the chapter", "`/mastery` edits topics, `/text` its text, `/wip` takes it out of your reviews while you rework it");
            }
        },
    }
    match focus {
        Pane::Home => add("In the list", "`j` `k` move · `Enter` opens · `a` chapter · `s` section · `B` book · `m` move · `r` rename · `d` delete · `u` takes back · right-click or drag"),
        Pane::Cards => add("Cards", "`/card` from this topic · `Alt+v` vets · `Alt+Enter` sends to Anki · `Alt+5` list"),
        Pane::Confusions => add("Your confusions about this chapter", "write each as a bullet, with as much under it as you like · `Enter` moves one on: open, settled, parked · a settled one becomes a topic when you save, so it is asked again · write what settled it under it · `:w` saves and syncs · `/resolve <number> <what settles it>` settles one in your own words and brings it back later as a topic · `/park <number>` sets one aside"),
        Pane::Todo => add("The to-do list", "`Enter` ticks a line · `o` starts the next item · `:w` saves and syncs · `:q` closes the pane · `/todo <words>` adds from anywhere"),
        Pane::Mastery | Pane::Excerpt | Pane::Answer | Pane::Vimrc => add("In this editor", "Vim as usual · `:w` saves and syncs · `:q` never loses the pane or the text"),
        Pane::Tutor => add("At the prompt", "`/` then `Tab` completes a command · `Alt+p` lists them all"),
        Pane::Goals | Pane::Today => add("This side pane", "`Alt+q` or `:q` closes it"),
    }
    if let Some(c) = app.chapter.peek().as_ref() {
        let open = app.open_confusions(c);
        if open > 0 && focus != Pane::Confusions {
            add(if open == 1 { "1 confusion is open here" } else { "Confusions are open here" }, "`Alt+8` shows them · `/resolve <number> <what settles it>` · `/park <number>`");
        }
    }
    add("Move", "`Ctrl+h` `j` `k` `l` between panes · `Alt+z` zooms one · `Alt+;` every key · `/help` everything");
    if !app.undo.peek().is_empty() {
        add("Just changed the chapter list", "`u` on the list or `/undo` takes it back");
    }
    out
}

/// Sync right after a save made by hand (`:w`), without holding the editor up: the save is
/// already on disk, and this carries it on. Several saves in a row make one sync.
pub fn sync_after_save(app: App) {
    let stamp = *app.dirty.peek();
    spawn_forever(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        if *app.dirty.peek() == stamp && app.cfg.peek().auto_sync && !*app.syncing.peek() {
            do_sync(app, false).await;
        }
    });
}

#[cfg(test)]
mod prompt_tests {
    use super::*;

    fn offers(names: &[&str]) -> Vec<(String, String, String)> {
        names.iter().map(|n| (format!("{n} "), n.to_string(), String::new())).collect()
    }

    #[test]
    fn an_unfinished_command_that_can_only_be_one_thing_is_that_thing() {
        assert_eq!(enter("/cha"), Settled::Run("/chapters".into()));
        assert_eq!(enter("/ver"), Settled::Run("/verify".into()));
        assert_eq!(enter("  /CHA  "), Settled::Run("/chapters".into()));
    }

    #[test]
    fn a_whole_command_or_alias_runs_as_typed_even_when_others_begin_with_it() {
        for line in ["/drill", "/home", "/tag", "/tags", "/edit", "/chapter", "/go", "/key", "/goals"] {
            let want = if line == "/tag" { Settled::Fill("/tag ".into()) } else { Settled::Run(line.into()) };
            assert_eq!(enter(line), want, "{line}");
        }
    }

    #[test]
    fn one_that_could_be_several_is_never_guessed() {
        let Settled::Unsure(names) = enter("/d") else { panic!("guessed") };
        assert!(names.contains(&"/drill".to_string()) && names.contains(&"/done".to_string()) && names.contains(&"/delete".to_string()), "{names:?}");
        assert!(matches!(enter("/re"), Settled::Unsure(_)));
    }

    #[test]
    fn one_that_needs_a_word_waits_for_it_instead_of_running_half_finished() {
        assert_eq!(enter("/nex"), Settled::Run("/next".into()));
        assert!(matches!(enter("/ne"), Settled::Unsure(_)));
        assert_eq!(enter("/new"), Settled::Fill("/new ".into()));
        assert_eq!(enter("/boo"), Settled::Fill("/book ".into()));
        // Enter again, on the line that is waiting, runs it as it is: the command then says what it needs.
        assert_eq!(enter("/new "), Settled::Run("/new ".into()));
    }

    #[test]
    fn everything_else_is_left_exactly_as_typed() {
        for line in ["", " ", "/", "an answer", "/open msp", "/nosuchthing", "/drill goals", "1/2 is a half", "/new My Chapter"] {
            assert_eq!(enter(line), Settled::Run(line.into()), "{line:?}");
        }
    }

    #[test]
    fn every_command_reaches_itself_and_no_prefix_reaches_a_different_one_silently() {
        for (name, args, _) in COMMANDS.iter().filter(|(n, ..)| !n.contains(' ')) {
            for end in 2..=name.len() {
                match enter(&name[..end]) {
                    Settled::Run(line) => assert!(line == *name || COMMANDS.iter().any(|(n, ..)| *n == line) && line == name[..end] || ALIASES.contains(&&name[..end]), "{} ran {line}", &name[..end]),
                    Settled::Fill(line) => assert!(line.trim_end() == *name || COMMANDS.iter().any(|(n, a, _)| *n == line.trim_end() && a.starts_with('<')), "{} filled {line}", &name[..end]),
                    Settled::Unsure(names) => assert!(names.len() > 1 && names.iter().all(|n| n.starts_with(&name[..end])), "{names:?}"),
                }
            }
            if args.starts_with('<') {
                assert_eq!(enter(name), Settled::Fill(format!("{name} ")));
            }
        }
    }

    #[test]
    fn tab_fills_in_as_far_as_every_match_agrees() {
        assert_eq!(common("/dr", &offers(&["/drill", "/drill-code", "/drill goals"])), Some("/drill".into()));
        assert_eq!(common("/drill", &offers(&["/drill", "/drill-code"])), None, "nothing more to agree on: Tab goes through them");
        assert_eq!(common("/ch", &offers(&["/chapters"])), Some("/chapters".into()));
        assert_eq!(common("/open ms", &offers(&["/open MSP430 Overview", "/open MSP430 Timers"])), Some("/open MSP430".into()));
        assert_eq!(common("/open over", &offers(&["/open MSP430 Overview", "/open An Overview"])), None, "matches in the middle of a name share no beginning");
        assert_eq!(common("/x", &[]), None);
        assert_eq!(common("/é", &offers(&["/éa", "/éb"])), None);
    }
}
