//! The study loop: slash commands, asking, grading, elaboration, cards, sync.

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
use forge_core::{answer, cards, goals, import, mastery, sync};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use crate::app::{host_name, store_key, topics_name, App, Kind, Layout, Pane, Pending, Phase, Question, Suggestion};
use forge_core::safe::write_atomic;

/// name, arguments, what it does. Shown by /help, the palette and the slash menu.
pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("/next", "", "Next topic of this chapter, in your order, asked a new way"),
    ("/drill", "[all | tag | chapter]", "A weighted-random topic: the more forgotten, the likelier"),
    ("/drill-code", "[all | tag | chapter]", "A drill with a small program to write and run yourself; topics not coded yet come first"),
    ("/drill goals", "[id]", "List goals, or drill one worst-first"),
    ("/goal", "<outcome> [= chapters or tags]", "Declare a goal: the tutor picks the cards, or `=` pools whole chapters or tags"),
    ("/goal delete", "<id>", "Remove a goal (its topics and history stay)"),
    ("/review", "", "What is due today across every chapter, interleaved"),
    ("/submit", "", "Hand in what is on the answer sheet"),
    ("/hint", "", "One nudge; the attempt then counts as aided"),
    ("/skip", "", "Drop the open question or follow-up without a grade"),
    ("/dump", "[scope]", "Closed-book brain dump of a section, checked against the excerpt"),
    ("/card", "[words]", "Start an Anki card from the topic under the cursor, the open question, or the topic containing the words"),
    ("/card suggest", "", "The tutor suggests a Front and a Back from the chapter text; nothing changes until you take it (`/card front`, `/card back` for one side)"),
    ("/vet", "", "Go through the cards waiting to be read and approved; Alt+v vets the card you are on"),
    ("/send", "[all]", "Send the vetted card you are on to Anki; `all` sends every vetted card"),
    ("/anki", "[status]", "Your Anki cards: to vet, drafts, vetted, sent. `status` checks the connection and cards that keep lapsing"),
    ("/mastery", "[title]", "Editing: your topics beside the chapter text, commands below. A title starts or opens that chapter (`/edit` is the same)"),
    ("/text", "[title]", "Editing, with the cursor in the chapter text: paste or type what the topics are checked against"),
    ("/study", "", "Studying: just the answer sheet and the tutor"),
    ("/focus", "", "The pane you are in fills the window; again to return"),
    ("/wip", "", "Save this chapter as work in progress: its topics are not asked yet"),
    ("/done", "", "Save this chapter as finished: its topics go into rotation"),
    ("/history", "[number]", "Earlier versions of this chapter's topics; a number brings that one back"),
    ("/vimrc", "", "Edit your Vim settings; saving applies them to every editor"),
    ("/home", "", "Chapters: pick one, see its topics and how well each is known"),
    ("/open", "[chapter]", "Switch chapter (no name: pick from the list)"),
    ("/new", "<title>", "Create a chapter"),
    ("/chapters", "", "List chapters"),
    ("/paste", "[replace|add]", "Put the clipboard in as this chapter's text"),
    ("/excerpt", "[edit]", "Show the chapter text answers are checked against, or edit it"),
    ("/goals", "", "Goals and what is mastered"),
    ("/today", "", "Daily tracker"),
    ("/tag", "<tags>", "Set where this chapter belongs, e.g. /tag OS::OSTEP::IO. Levels nest with ::, several tags with commas"),
    ("/tags", "", "Tags in use, with topic counts"),
    ("/sync", "", "Commit, pull and push progress now"),
    ("/remote", "<git url>", "Set where progress syncs to; on a new computer this brings your progress in"),
    ("/key", "[clear]", "Set the Anthropic API key (stored in the OS keyring), or remove it"),
    ("/import", "", "Bring over chapters, cards and history from BookDojo (opens a folder chooser)"),
    ("/set", "<name> <value>", "Settings: retention, pass-days, span-days, partial-is-lapse, model, deck, theme, auto-sync"),
    ("/stop", "", "Stop the tutor"),
    ("/help", "", "This list and the keys"),
];

const KEYS_HELP: &str = "**Keys** (Alt layer; everything else goes to Vim)\n\n\
`Alt+1` topics · `Alt+2` answer · `Alt+3` tutor prompt · `Alt+4` excerpt · `Alt+5` cards · `Alt+6` goals · `Alt+7` today\n\n\
`Ctrl+h` `Ctrl+j` `Ctrl+k` `Ctrl+l` move between panes (from Vim normal mode and from lists; `Alt+` the same letters works everywhere) · `Alt+o` previous pane · `Alt+q` close side pane · `Alt+z` focus one pane\n\n\
`Alt+0` chapters · `Alt+b` previous chapter · `Alt+m` write topics beside the book / back · `Alt+w` save as work in progress · `Alt+f` finish the chapter\n\n\
`Alt+Enter` submit the answer (in Cards: send the card) · `Alt+n` /next · `Alt+d` /drill · `Alt+x` /drill-code · `Alt+r` /review · `Alt+c` /card · `Alt+t` /today\n\n\
`Alt+g` then `1`-`4` grade from anywhere · `Alt+.` stop the tutor · `Alt+e` next card problem · `Alt+p` palette · `Alt+/` slash command\n\n\
In the prompt: `Enter` sends, `Shift+Enter` newline, empty `Enter` repeats the last drill command, `1`-`4` answer a grade or confidence bar.\n\n\
In Vim: `:Forge <command>` runs any command, so your vimrc can map keys to them.";

/// Run a future that outlives the component that started it.
/// The leader layer (`Alt+;`): groups of one-key actions, shown by which-key.
pub const LEADER: &[(&str, &[(&str, &str, &str)])] = &[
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
    let (cmd, arg) = (cmd.to_lowercase(), arg.trim_start().to_lowercase());
    let mut offer = |word: &str, what: &str| {
        if word.to_lowercase().contains(&arg) && word.to_lowercase() != arg {
            out.push((format!("/{cmd} {word}"), word.to_string(), what.to_string()));
        }
    };
    let chapters = |offer: &mut dyn FnMut(&str, &str)| {
        for slug in app.ws.peek().chapters() {
            offer(&app.title(&slug), "chapter");
        }
    };
    let tags = |offer: &mut dyn FnMut(&str, &str)| {
        let state = app.state.peek();
        let mut seen = std::collections::BTreeSet::new();
        for c in state.live_cards().filter(|c| c.kind == "drill") {
            for t in &c.tags {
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
        "drill" | "drill-code" | "dump" => {
            offer("all", "every chapter");
            tags(&mut offer);
            chapters(&mut offer);
        }
        "tag" => tags(&mut offer),
        "card" => [("suggest", "the tutor suggests a Front and a Back"), ("front", "the tutor suggests a Front"), ("back", "the tutor suggests a Back")].iter().for_each(|(w, d)| offer(w, d)),
        "send" => offer("all", "every vetted card"),
        "anki" => offer("status", "connection and cards that keep lapsing"),
        "excerpt" => offer("edit", "change the chapter text"),
        "paste" => [("replace", "put the clipboard in place of the text that is there"), ("add", "put the clipboard after the text that is there")].iter().for_each(|(w, d)| offer(w, d)),
        "key" => offer("clear", "remove the stored key"),
        "set" => ["retention", "pass-days", "span-days", "partial-is-lapse", "model", "deck", "theme", "auto-sync"].iter().for_each(|w| offer(w, "setting")),
        _ => {}
    }
    out.truncate(40);
    out
}

pub fn go(app: App, fut: impl Future<Output = ()> + 'static) {
    let t = spawn_forever(fut);
    // While the tutor is streaming, that stream stays the one Alt+. stops.
    if *app.phase.peek() != Phase::Busy {
        let mut task = app.task;
        task.set(Some(t));
    }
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
                    e.text = text.clone();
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
        e.text = text.clone();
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
    }
}

async fn write_sheet(app: App, text: &str) {
    let path = app.ws.peek().answer();
    let client = app.ed_answer.peek().clone();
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
    let client = app.ed_answer.peek().clone();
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
        if let Some(c) = app.ed_left.peek().clone() {
            let _ = c.command("stopinsert").await;
        }
        app.set_layout(Layout::Study);
    }
    // The excerpt stays shut while a question is open.
    if *app.side.peek() == Some(Pane::Excerpt) {
        app.close_side();
    }
    let code = form == "code";
    // In a coded drill the writing of code is the point, so the tutor still asks and reviews in words.
    let build = !code && (card.kind == "outcome" || mastery::is_build(&card.item));
    let label = format!("{} · {mode}", app.title(&card.chapter));
    let mut self_graded = build;
    let form = form.to_string();
    let text = match app.tutor().filter(|_| !build) {
        Some(tutor) => {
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
        }
        None => {
            app.push(Kind::Question, &label, &card.item);
            if build {
                app.note(BUILD_NOTE);
            }
            if code {
                app.note(CODE_NOTE);
            }
            self_graded = true;
            card.item.clone()
        }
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
                }));
                return;
            }
            app.set_phase(Phase::Confidence(q, sheet, seconds));
            app.say("How sure are you? 1-4, or Enter to skip");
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
    if pending.suggested.is_none() {
        app.say("Your call: 1 fail · 2 partial · 3 pass · 4 easy");
    }
    app.set_phase(Phase::Grading(pending));
}

fn due_text(card: &Card) -> String {
    let now = Utc::now();
    match card.due {
        Some(due) if card.step => format!("back in {} min", (due - now).num_minutes().max(1)),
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

/// The learner's key is the grade of record.
pub fn apply_grade(app: App, grade: Grade) {
    let Phase::Grading(p) = app.phase.peek().clone() else { return };
    let self_reported = p.q.self_graded || p.suggested.is_none();
    app.record(Event::Review(Review {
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
    }));
    app.record(Event::Time { mode: p.q.mode.clone(), seconds: p.seconds });
    let state = app.state.peek();
    let card = state.cards.get(&p.q.key);
    let mut line = format!("**{}** · {}", grade.label(), card.map(due_text).unwrap_or_default());
    if let Some(card) = card {
        let rule = app.rule();
        let days = card.pass_days();
        if card.spaced(rule) {
            line.push_str(" · proven on spaced days");
        } else if grade.is_pass() && !p.q.aided {
            line.push_str(&format!(" · pass-day {days} of {}", rule.pass_days));
        }
    }
    if p.q.aided {
        line.push_str(" · aided, so it does not count toward mastery");
    }
    if p.suggested.is_some_and(|s| s != grade) {
        line.push_str(&format!(" · tutor suggested {}", p.suggested.map(Grade::label).unwrap_or_default()));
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
        app.say("Enter: next question");
    }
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
    // Stored apart from recall: it never moves the schedule.
    app.record(Event::Review(Review {
        key: p.q.key.clone(),
        grade: Some(match genuine {
            Some(false) => Grade::Partial,
            _ => Grade::Pass,
        }),
        mode: p.q.mode.clone(),
        form: Some(if p.follow_form.is_empty() { "why".into() } else { p.follow_form.clone() }),
        elaboration: true,
        self_reported: genuine.is_none(),
        question: p.follow_up.clone(),
        answer: text,
        feedback,
        ..Default::default()
    }));
    app.set_phase(Phase::Idle);
    app.say("Enter: next question");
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
            ask_card(app, card.key.clone(), "tutor", form).await
        }
        None => app.note(&format!("Every topic in **{chapter}** was passed today. A pass on another day is what proves it; `/review` shows what is due elsewhere.")),
    }
}

fn resolve_scope(app: App, arg: &str) -> Option<Scope> {
    let arg = arg.trim();
    if arg.is_empty() {
        return Some(app.chapter.peek().clone().map_or(Scope::All, Scope::Chapter));
    }
    if arg.eq_ignore_ascii_case("all") {
        return Some(Scope::All);
    }
    let chapters = app.ws.peek().chapters();
    if let Some(c) = chapters.iter().find(|c| c.as_str() == arg) {
        return Some(Scope::Chapter(c.clone()));
    }
    let tag = arg.trim_start_matches('#');
    if app.state.peek().live_cards().any(|c| forge_core::state::tag_matches(&c.tags, tag)) {
        return Some(Scope::Tag(tag.to_string()));
    }
    let partial: Vec<&String> = chapters.iter().filter(|c| c.contains(&arg.to_lowercase())).collect();
    if partial.len() == 1 {
        return Some(Scope::Chapter(partial[0].clone()));
    }
    app.note(&format!("`{arg}` is not a chapter or a tag. `/chapters` and `/tags` list them."));
    None
}

async fn cmd_drill(app: App, arg: &str) {
    let Some(scope) = resolve_scope(app, arg) else { return };
    let picked = {
        let state = app.state.peek();
        let recent = app.recent.peek();
        drill::pick(&state, &app.sched(), &scope, Utc::now(), &recent, drill::roll()).map(|c| c.key.clone())
    };
    match picked {
        Some(key) => ask_card(app, key, "drill", "recall").await,
        None => nothing_to_ask(app, &scope.label()),
    }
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
        let mut due: Vec<&Card> = state.live_cards().filter(|c| c.kind == "drill" && c.is_due(now)).collect();
        due.sort_by(|a, b| sched.recall(a, now).unwrap_or(0.0).total_cmp(&sched.recall(b, now).unwrap_or(0.0)));
        // Most forgotten first, but switch chapter between questions when there is a choice.
        due.iter()
            .find(|c| Some(&c.chapter) != last_chapter.as_ref() && recent.last() != Some(&c.key))
            .or_else(|| due.iter().find(|c| recent.last() != Some(&c.key)))
            .or(due.first())
            .map(|c| (c.key.clone(), due.len()))
    };
    match picked {
        Some((key, left)) => {
            app.say(&format!("{left} due"));
            ask_card(app, key, "review", "recall").await
        }
        None => app.note("Nothing is due. `/drill all` practises anyway; `/next` continues this chapter."),
    }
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
                md.push_str(&format!(
                    "- `{}` {}: {} of {} proven, {} clean today{}\n",
                    g.id,
                    s.title,
                    s.spaced_count(),
                    s.cards.len(),
                    s.clean_count(),
                    if s.mastered { " · **mastered**" } else { "" }
                ));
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
                let mut last = app.last_cmd;
                last.set(String::new());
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
        let chapters = app.ws.peek().chapters();
        let parts: Vec<&str> = scope.split([',', '+']).map(str::trim).filter(|p| !p.is_empty()).collect();
        let unknown: Vec<&&str> = {
            let state = app.state.peek();
            parts.iter().filter(|p| !chapters.iter().any(|c| c == **p) && !state.live_cards().any(|c| forge_core::state::tag_matches(&c.tags, p))).collect()
        };
        if outcome.is_empty() || parts.is_empty() || !unknown.is_empty() {
            return app.note(&format!(
                "`/goal <outcome> = <chapter or tag>, ...`{} `/chapters` and `/tags` list what you can use.",
                unknown.first().map(|u| format!(" `{u}` is not a chapter or a tag.")).unwrap_or_default()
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
                let item = state.cards.get(key).map(|c| c.item.lines().next().unwrap_or("").to_string()).unwrap_or_default();
                md.push_str(&format!("- `{key}` {item}\n"));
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
    // The excerpt editor exists only while its pane is open in edit mode.
    let excerpt_open = *app.excerpt_edit.peek() && *app.side.peek() == Some(Pane::Excerpt);
    for (ed, what) in [(app.ed_left, "topics"), (app.ed_excerpt, "excerpt")] {
        if what == "excerpt" && !excerpt_open {
            continue;
        }
        if let Some(c) = ed.peek().clone() {
            if let Err(e) = c.save_checked().await {
                app.error(&format!("Could not save the {what} of this chapter, so it stays open and nothing was switched. ({e})"));
                return false;
            }
        }
    }
    if let Some(old) = &old {
        app.keep_history(old, "saved");
        app.sync_mastery(old);
    }
    // The excerpt editor belongs to the outgoing chapter.
    let mut editing = app.excerpt_edit;
    editing.set(false);
    if let Some(c) = app.ed_left.peek().clone() {
        if let Err(e) = c.open_checked(&app.ws.peek().mastery(slug)).await {
            app.error(&format!("Could not open that chapter; you are still in the one you were in. ({e})"));
            return false;
        }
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
    true
}

/// Mastery mode: the Topics editor above, the command line below.
async fn cmd_mastery(app: App, arg: &str) {
    let title = arg.trim();
    if title.is_empty() {
        if chapter_or_note(app).is_none() {
            return;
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
            let chapters = app.ws.peek().chapters();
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
            if let Err(e) = app.ws.peek().create_chapter(title) {
                return app.error(&format!("Could not create the chapter: {e:#}"));
            }
            app.record(Event::ChapterStatus { chapter: slug.clone(), wip: true });
        }
        if !open_chapter(app, &slug).await {
            return;
        }
    }
    app.set_layout(Layout::Mastery);
    app.focus(Pane::Mastery);
    // Land on a fresh bullet, ready to type.
    if let Some(c) = app.ed_left.peek().clone() {
        let _ = c.lua("local last = vim.fn.getline('$'); if not last:match('^%s*-%s*$') then vim.fn.append('$', '- ') end vim.cmd('normal! G') vim.cmd('startinsert!')", vec![]).await;
    }
}

/// Save the chapter as work in progress, or as finished.
async fn cmd_status(app: App, wip: bool) {
    let Some(chapter) = chapter_or_note(app) else { return };
    if let Some(c) = app.ed_left.peek().clone() {
        if let Err(e) = c.save_checked().await {
            return app.error(&format!("Could not save the topics, so nothing was changed. ({e})"));
        }
    }
    if let (true, Some(c)) = (*app.excerpt_edit.peek(), app.ed_excerpt.peek().clone()) {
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
    app.say(&match changed {
        Some(summary) => format!("Finished · {n} topics in rotation · {}", summary.trim_start_matches("Topics: ")),
        None => format!("Finished · {n} topics in rotation"),
    });
}

/// Name, once, the finished chapters that lost a half: at start and after
/// anything arrives from another computer. Their topics wait until repaired.
pub fn pair_check(app: App) {
    app.refresh_text();
    let ws = app.ws.peek().clone();
    let broken: Vec<String> = ws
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
    if let (true, Some(c)) = (open, app.ed_excerpt.peek().clone()) {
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
    let done = match (open, app.ed_excerpt.peek().clone()) {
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
        return app.note(&if doc.tags.is_empty() {
            "This chapter has no tags yet. `/tag OS::OSTEP::IO` files it under OS, then OSTEP; `/drill OS::OSTEP` then drills the whole book.".to_string()
        } else {
            format!("Tags: `{}`. `/tag <tags>` changes them; levels nest with `::`.", doc.tags.join(", "))
        });
    }
    let editor = app.ed_left.peek().clone();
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
    let mut v = app.version;
    *v.write() += 1;
    let place = mastery::chapter_path(&mastery::parse(&text)).join(" › ");
    app.say(&format!("Filed under {place} · /drill {} drills everything there", arg.split(',').next().unwrap_or("").trim()));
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
        let mut md = String::from("**Earlier versions** (`/history <number>` brings one back, topics and chapter text together; what is there now is kept first)\n\n");
        for (i, v) in versions.iter().enumerate() {
            let text = std::fs::read_to_string(&v.path).unwrap_or_default();
            md.push_str(&format!("{}. {} · {} · {} topics\n", i + 1, when(v.at), v.note, mastery::parse(&text).topics.len()));
        }
        return app.note(&md);
    };
    let Some(v) = versions.get(n.wrapping_sub(1)) else {
        return app.say(&format!("There are {} versions", versions.len()));
    };
    let Ok(text) = std::fs::read_to_string(&v.path) else {
        return app.error("That version could not be read.");
    };
    // What is there now is kept before anything is replaced.
    if let Some(c) = app.ed_left.peek().clone() {
        if let Err(e) = c.save_checked().await {
            return app.error(&format!("Could not save the current topics first, so nothing was changed. ({e})"));
        }
    }
    if let (true, Some(c)) = (*app.excerpt_edit.peek(), app.ed_excerpt.peek().clone()) {
        let _ = c.save().await;
    }
    // The chapter text as it stood with those topics, which lasted until the
    // next version of them was kept: the pair goes back together.
    let until = n.checked_sub(2).and_then(|i| versions.get(i)).map(|next| next.at).unwrap_or_else(Utc::now);
    let old_text = app
        .history()
        .list(&crate::app::text_name(&chapter))
        .into_iter()
        .find(|t| t.at < until)
        .and_then(|t| std::fs::read_to_string(&t.path).ok())
        .filter(|t| !excerpt_is_blank(t));
    app.keep_history(&chapter, "before restore");
    let done = match app.ed_left.peek().clone() {
        Some(c) => c.set_text(&text).await.map_err(|e| e.to_string()),
        None => write_atomic(&app.ws.peek().mastery(&chapter), &text).map_err(|e| format!("{e:#}")),
    };
    let done = match (done, old_text) {
        (Ok(()), Some(old)) if std::fs::read_to_string(app.ws.peek().excerpt(&chapter)).ok().as_deref() != Some(old.as_str()) => {
            match (*app.excerpt_edit.peek(), app.ed_excerpt.peek().clone()) {
                (true, Some(c)) => c.set_text(&old).await.map_err(|e| e.to_string()),
                _ => write_atomic(&app.ws.peek().excerpt(&chapter), &old).map_err(|e| format!("{e:#}")),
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
    if let Some(c) = app.ed_cards.peek().clone() {
        if let Ok(text) = c.text().await {
            return text;
        }
    }
    std::fs::read_to_string(app.ws.peek().cards()).unwrap_or_default()
}

/// Save the card file through the editor if it is open, else straight to disk.
async fn put_cards(app: App, text: &str) -> bool {
    let mut shown = app.cards_text;
    if let Some(c) = app.ed_cards.peek().clone() {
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
            let chapter = card_chapter(c).map(|slug| app.title(slug)).unwrap_or_default();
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
        pick.filter(|i| order.contains(i)).or(order.first().copied())
    } else {
        let line = *app.cards_line.peek();
        all.iter().position(|c| line < c.end_line).or(all.len().checked_sub(1))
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
        _ => match card_error(text, card) {
            Some(d) => format!("line {}: {}", d.line, d.message),
            None => return None,
        },
    })
}

/// Put the editor's cursor back on a card after its text was replaced.
async fn back_to_card(app: App, line: usize) {
    if !*app.cards_list.peek() {
        if let Some(c) = app.ed_cards.peek().clone() {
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
    let next = waiting.iter().copied().find(|&j| j > i).or(waiting.iter().copied().find(|&j| j != i));
    let new = if reject { cards::stamp_rejected(&text, &card) } else { cards::stamp_vetted(&text, &card, &chrono::Local::now().format("%Y-%m-%d").to_string()) };
    if !put_cards(app, &new).await {
        return;
    }
    back_to_card(app, *app.cards_line.peek()).await;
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
    let chapter = card_chapter(card).map(str::to_string).filter(|c| ws.mastery(c).exists()).or(app.chapter.peek().clone());
    let mut excerpt = chapter.as_ref().and_then(|c| std::fs::read_to_string(ws.excerpt(c)).ok()).unwrap_or_default();
    if excerpt_is_blank(&excerpt) {
        excerpt.clear();
    }
    Context {
        model: app.cfg.peek().model.clone(),
        excerpt,
        chapter_title: chapter.map(|c| ws.chapter_title(&c)).unwrap_or_default(),
        topic: question.to_string(),
        ..Default::default()
    }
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
    match tutor.suggest_card(&ctx, question, back, want_front, want_back, "").await {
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
    let from = |c: Card, answer: String| (Some(c.clone()), c.item.clone(), c.tags.clone(), answer);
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
        let text = match app.ed_left.peek().clone() {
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
                None => (None, topic.text.trim().to_string(), doc.tags.iter().chain(&topic.tags).cloned().collect(), String::new()),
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
        "take" => return take_suggestion(app, true).await,
        "drop" => return take_suggestion(app, false).await,
        _ => {}
    }
    let (card, front, tags, back) = match card_topic(app, arg.trim()).await {
        Ok(found) => found,
        Err(why) => return app.note(&why),
    };
    // Deck and tags are stated for every new card, so it never inherits those of the card above it.
    let mut block = format!("\n---\n\nDeck: \nTags: {}\n", tags.join(", "));
    if let Some(card) = &card {
        block.push_str(&format!("Source: {}\n", card.key));
    }
    block.push_str(&format!("\n## Front\n\n{front}\n\n## Back\n\n{back}\n"));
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
        let (editor, side) = (app.ed_cards.peek().clone(), *app.side.peek());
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

/// Send the current card, or with `all` every vetted card, to Anki over AnkiConnect.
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
        if card.note_id.is_none() && !duplicate {
            if let Ok(Some(twin)) = anki.duplicates(&card, &cfg.anki_note_type).await.map(|d| d.into_iter().next()) {
                twins += 1;
                if !everything {
                    app.note(&format!("Anki already has a note with this Front: *{}*. Reword the Front, or `/send duplicate` adds this one as a second note.", twin.front));
                }
                continue;
            }
        }
        match anki.send(&card, &cfg.anki_deck, &cfg.anki_note_type).await {
            Ok(note_id) => {
                text = cards::stamp_note_id(&text, &card, note_id);
                if card.note_id.is_some() {
                    updated += 1;
                } else {
                    added += 1;
                    app.record(Event::AnkiSent {
                        note_id,
                        deck: if card.deck.is_empty() { cfg.anki_deck.clone() } else { card.deck.clone() },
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
        back_to_card(app, *app.cards_line.peek()).await;
    }
    let mut said = match (everything, added, updated) {
        (false, 1, _) => "Card sent to Anki".to_string(),
        (false, _, 1) => "Card updated in Anki".to_string(),
        (false, ..) => "Not sent".to_string(),
        (true, a, u) => format!("{a} sent to Anki, {u} updated"),
    };
    if twins > 0 {
        said.push_str(&if everything { format!(" · {twins} skipped: Anki already has that Front") } else { ": Anki already has that Front".to_string() });
    }
    if let Some(e) = failed {
        said.push_str(&format!(" · Anki refused a card: {e}"));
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
                md.push_str(&format!("- {} lapses · {}{}\n", f.lapses, f.front, f.source.as_ref().map(|s| format!(" · `{s}`")).unwrap_or_default()));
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
        c.autosave().await;
    }
    match sync::sync(&root, &host_name()).await {
        Ok(report) => {
            // Text edited here and on another computer: this one stays, the other goes to history.
            for (path, theirs) in &report.kept {
                let _ = app.history().keep(path, theirs, "other computer", Utc::now());
            }
            if !report.kept.is_empty() {
                app.note(&format!(
                    "{} edited on this computer and on another. Yours is kept as it is; the other version is in `/history`.",
                    if report.kept.len() == 1 { "One text was".to_string() } else { format!("{} texts were", report.kept.len()) }
                ));
            }
            if report.pulled {
                app.reload();
                for c in app.editors() {
                    let _ = c.reload().await;
                }
                pair_check(app);
                let ws = app.ws.peek().clone();
                let current = app.chapter.peek().clone();
                if current.is_none_or(|c| !ws.mastery(&c).exists()) {
                    let mut chapter = app.chapter;
                    chapter.set(ws.chapters().into_iter().next());
                }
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

fn cmd_set(app: App, arg: &str) {
    let mut parts = arg.split_whitespace();
    let (name, value) = (parts.next().unwrap_or(""), parts.collect::<Vec<_>>().join(" "));
    let mut cfg = app.cfg.peek().clone();
    let result: Result<(), String> = match name {
        "" => {
            app.note(&format!(
                "**Settings** (`/set <name> <value>`)\n\n- `retention` {} (target recall when a topic comes due)\n- `pass-days` {} (unaided pass-days that prove a topic)\n- `span-days` {} (days those passes must span)\n- `partial-is-lapse` {} (a partial sends the topic back to today)\n- `model` {}\n- `deck` {}\n- `theme` {}\n- `auto-sync` {}",
                cfg.desired_retention, cfg.mastery_pass_days, cfg.mastery_span_days, cfg.partial_is_lapse, cfg.model, cfg.anki_deck, cfg.theme, cfg.auto_sync
            ));
            return;
        }
        "retention" => value.parse::<f32>().ok().filter(|r| (0.7..=0.99).contains(r)).map(|r| cfg.desired_retention = r).ok_or("a number from 0.70 to 0.99".into()),
        "pass-days" => value.parse::<usize>().ok().filter(|n| (1..=10).contains(n)).map(|n| cfg.mastery_pass_days = n as _).ok_or("a whole number from 1 to 10".into()),
        "span-days" => value.parse::<i64>().ok().filter(|n| (0..=90).contains(n)).map(|n| cfg.mastery_span_days = n as _).ok_or("a whole number from 0 to 90".into()),
        "partial-is-lapse" => value.parse::<bool>().map(|b| cfg.partial_is_lapse = b).map_err(|_| "true or false".into()),
        "auto-sync" => value.parse::<bool>().map(|b| cfg.auto_sync = b).map_err(|_| "true or false".into()),
        "model" if !value.is_empty() => {
            cfg.model = value.clone();
            Ok(())
        }
        "deck" if !value.is_empty() => {
            cfg.anki_deck = value.clone();
            Ok(())
        }
        "theme" if matches!(value.as_str(), "dark" | "light") => {
            cfg.theme = value.clone();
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

fn cmd_tags(app: App) {
    let state = app.state.peek();
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for c in state.live_cards().filter(|c| c.kind == "drill") {
        for t in &c.tags {
            *counts.entry(t.clone()).or_default() += 1;
        }
    }
    if counts.is_empty() {
        drop(state);
        app.note("No tags yet. Put a line `Tags: OS, OS::IO` at the top of the Topics pane, or `#tag` at the end of a bullet.");
        return;
    }
    let mut md = String::from("**Tags** (`/drill <tag>` pools every topic under it)\n\n");
    for (tag, n) in counts {
        md.push_str(&format!("- `{tag}` {n}\n"));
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
    go(app, async move {
        run_command(app, input, true).await;
        loop {
            let mut queued = app.queued;
            let next = if *app.phase.peek() == Phase::Busy { None } else { queued.write().take() };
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
                None => app.say("Your call: 1 fail · 2 partial · 3 pass · 4 easy"),
            },
            Phase::GoalDraft { .. } => save_goal(app),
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
        match phase {
            Phase::Elaborating(_) => elaborate(app, input).await,
            _ => {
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
                let ctx = match &card {
                    Some(c) => context(app, c),
                    None => Context { model: app.cfg.peek().model.clone(), ..Default::default() },
                };
                let (tx, rx) = unbounded_channel();
                if let Err(e) = stream(app, Kind::Tutor, "", tutor.chat(&ctx, open.as_deref(), &input, &tx), rx).await {
                    app.error(&explain(&e));
                }
            }
        }
        return;
    }

    let (cmd, arg) = input.split_once(char::is_whitespace).map_or((input.as_str(), ""), |(c, a)| (c, a.trim()));
    let cmd = cmd.to_lowercase();

    // Commands that start a question replace an unanswered one only on purpose.
    let starts_question = matches!(cmd.as_str(), "/next" | "/drill" | "/drill-code" | "/review" | "/dump" | "/retrieval-practice" | "/drill-goals");
    if starts_question {
        if let Some(c) = app.chapter.peek().clone() {
            for ed in app.editors() {
                ed.autosave().await;
            }
            app.refresh_text();
            if !app.ws.peek().has_text(&c) && matches!(cmd.as_str(), "/next" | "/dump" | "/retrieval-practice") {
                return app.note("This chapter has no text yet, so its topics cannot be checked and are not asked. `/text` adds it: paste the chapter beside your topics.");
            }
            if app.is_wip(&c) && cmd == "/next" {
                return app.note("This chapter is work in progress, so its topics are not asked yet. `/done` puts them into rotation.");
            }
            app.sync_mastery(&c);
        }
        match &phase {
            Phase::Busy => return app.say("The tutor is still working (Alt+. stops it)"),
            Phase::Awaiting(_) | Phase::Confidence(..) | Phase::Dumping { .. } | Phase::DumpPredict { .. } => {
                return app.note("A question is still open. Submit it (`Alt+Enter`), or `/skip` to drop it without a grade.");
            }
            Phase::Grading(_) => return app.note("Grade the open answer first: `1` fail · `2` partial · `3` pass · `4` easy."),
            _ => {}
        }
        let mut last = app.last_cmd;
        last.set(if matches!(cmd.as_str(), "/dump" | "/retrieval-practice") || (arg.starts_with("goals") && !goal_list(app).iter().any(|g| arg.ends_with(&g.id))) {
            String::new()
        } else {
            input.clone()
        });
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
                let Some(card) = app.state.peek().cards.get(&q.key).cloned() else { return };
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
        "/skip" => match phase {
            Phase::Awaiting(_) | Phase::Confidence(..) | Phase::Dumping { .. } | Phase::DumpPredict { .. } => {
                app.set_phase(Phase::Idle);
                app.say("Dropped without a grade");
            }
            Phase::Elaborating(_) | Phase::GoalDraft { .. } => {
                app.set_phase(Phase::Idle);
                app.say("Skipped. Enter: next question");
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
        "/anki" => open_cards(app),
        "/go" => handle_key(app, arg),
        "/mastery" | "/edit" => cmd_mastery(app, arg).await,
        // The chapter text: the other half of editing a chapter.
        "/text" => {
            if *app.layout.peek() != Layout::Mastery || !arg.trim().is_empty() {
                cmd_mastery(app, arg).await;
            }
            if *app.layout.peek() == Layout::Mastery {
                if let Some(c) = app.ed_left.peek().clone() {
                    let _ = c.command("stopinsert").await;
                }
                app.apply_layout(Layout::Mastery);
                app.focus(Pane::Excerpt);
            }
        }
        "/excerpt" if *app.layout.peek() == Layout::Mastery => {
            app.apply_layout(Layout::Mastery);
            app.focus(Pane::Excerpt);
        }
        "/study" => {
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
        "/vimrc" => {
            crate::nvim::ensure_vimrc();
            app.set_layout(Layout::Study);
            app.focus(Pane::Vimrc);
        }
        "/home" | "/chapters" => app.focus(Pane::Home),
        "/open" if arg.is_empty() => app.focus(Pane::Home),
        "/open" => {
            let chapters = app.ws.peek().chapters();
            let hit = chapters.iter().find(|c| c.as_str() == arg).or_else(|| {
                let want = arg.to_lowercase();
                let m: Vec<&String> = chapters.iter().filter(|c| c.contains(&want) || app.title(c).to_lowercase().contains(&want)).collect();
                (m.len() == 1).then(|| m[0])
            });
            match hit {
                Some(slug) => {
                    open_chapter(app, slug).await;
                }
                None => {
                    app.say(&format!("No single chapter matches “{arg}”"));
                    app.focus(Pane::Home);
                }
            }
        }
        "/new" => {
            let slug = slugify(arg);
            if slug.is_empty() {
                return app.note("`/new <title>`, for example `/new OSTEP 36 IO devices`.");
            }
            match app.ws.peek().create_chapter(arg) {
                Ok(()) => {
                    app.record(Event::ChapterStatus { chapter: slug.clone(), wip: true });
                    open_chapter(app, &slug).await;
                    app.say(&format!("{} · work in progress · /done when the topics are ready", app.title(&slug)));
                    app.focus(Pane::Mastery);
                }
                Err(e) => app.error(&format!("Could not create the chapter: {e:#}")),
            }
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
                if let Some(c) = app.ed_excerpt.peek().clone() {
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
        "/cards" => open_cards(app),
        "/today" => app.focus(Pane::Today),
        "/tag" => cmd_tag(app, arg).await,
        "/paste" => cmd_paste(app, arg).await,
        "/tags" => cmd_tags(app),
        "/sync" => do_sync(app, true).await,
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
                    for slug in ws.chapters() {
                        changed += app.sync_mastery(&slug).is_some() as usize;
                    }
                    app.note(&format!("{}. {changed} chapters had topics the old tool never registered; they are in now.", report.summary()));
                    if app.chapter.peek().is_none() {
                        if let Some(first) = ws.chapters().first() {
                            open_chapter(app, first).await;
                        }
                    }
                }
                Err(e) => app.error(&format!("Import: {e:#}")),
            }
        }
        "/set" => cmd_set(app, arg),
        "/theme" => cmd_set(app, &format!("theme {arg}")),
        "/stop" => stop(app),
        "/help" => {
            let mut md = String::from("**Commands**\n\n");
            for (name, args, what) in COMMANDS {
                md.push_str(&format!("- `{name}{}{args}` {what}\n", if args.is_empty() { "" } else { " " }));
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
            app.focus(Pane::Mastery);
        }
        "2" => {
            if editing {
                app.set_layout(Layout::Study);
            }
            app.focus(Pane::Answer);
        }
        "3" => app.focus(Pane::Tutor),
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
        "0" => app.focus(Pane::Home),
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
        "h" | "l" => {
            let at = order.iter().position(|p| *p == column(focus)).unwrap_or(0) as i32;
            let to = (at + if key == "h" { -1 } else { 1 }).clamp(0, order.len() as i32 - 1);
            app.focus(order[to as usize]);
        }
        "j" => app.focus(Pane::Tutor),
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
        "." => stop(app),
        "e" => {
            if let Some(c) = app.ed_cards.peek().clone() {
                go(app, async move {
                    let _ = c.lua("pcall(vim.diagnostic.goto_next, { float = false })", vec![]).await;
                });
                app.focus(Pane::Cards);
            }
        }
        "g" => app.say("grade: 1 fail · 2 partial · 3 pass · 4 easy · Enter accepts"),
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
