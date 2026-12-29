//! The window: three columns of flush panes, a status line and a palette.

// `#[component]` writes empty enums of its own for a component that takes props; no attribute on the component reaches them.
#![allow(clippy::empty_enums)]

use chrono::{DateTime, Datelike, Utc};
use dioxus::prelude::*;
use forge_core::events::{Event, Grade, Review};
use forge_core::goals::{self, CardProgress, GoalKind};
use forge_core::state::{local_date, Mastery};
use forge_core::cards::CardState;
use forge_core::{cards, today};

use crate::app::{App, Entry, Kind, Layout, Pane, Phase};
use crate::editor::NvimPane;
use crate::nvim::NvimClient;
use crate::session::{self, COMMANDS};

/// Version and build identity of this copy, shown in the corner so it is plain
/// which binary is running. `FORGE_BUILD` is set by build.rs.
const BUILD: &str = concat!("v", env!("CARGO_PKG_VERSION"), " · ", env!("FORGE_BUILD"));

/// Match the editor to the app theme unless the user's vimrc picked a colour scheme.
async fn theme_editor(client: NvimClient, theme: String) {
    let (bg, fg, dim) = if theme == "light" { ("#fcfcfd", "#1b1f24", "#9aa1ab") } else { ("#16181b", "#e6e8eb", "#5f6670") };
    let lua = format!(
        "if not vim.g.colors_name then\n vim.o.background = '{theme}'\n for _, g in ipairs({{'Normal','NormalNC','SignColumn','FoldColumn'}}) do vim.api.nvim_set_hl(0, g, {{ bg = '{bg}', fg = '{fg}' }}) end\n vim.api.nvim_set_hl(0, 'LineNr', {{ bg = '{bg}', fg = '{dim}' }})\n vim.api.nvim_set_hl(0, 'EndOfBuffer', {{ bg = '{bg}', fg = '{bg}' }})\nend"
    );
    let _ = client.lua(&lua, vec![]).await;
}

#[component]
fn PaneBox(pane: Pane, n: u8, title: String, right: String, class: Option<String>, children: Element) -> Element {
    let app = use_context::<App>();
    let focused = (app.focus)() == pane;
    let class = format!("pane {} {}", class.unwrap_or_default(), if focused { "focused" } else { "" });
    rsx! {
        section {
            class: "{class}",
            onfocusin: move |_| {
                let (mut focus, mut prev) = (app.focus, app.prev_focus);
                let current = *focus.peek();
                if current != pane {
                    prev.set(current);
                    focus.set(pane);
                }
            },
            div { class: "pane-head",
                if n < 10 { span { class: "n", "{n}" } }
                span { class: "name", "{title}" }
                span { class: "right", "{right}" }
            }
            {children}
        }
    }
}

#[component]
fn LeftPane() -> Element {
    let app = use_context::<App>();
    let chapter = (app.chapter)();
    let _ = (app.version)();
    let mut kept = use_signal(std::time::Instant::now);
    let state = app.state.read();
    let (title, right) = match &chapter {
        None => ("Topics".to_string(), String::new()),
        Some(c) => {
            let rule = app.rule();
            let topics: Vec<_> = state.live_cards().filter(|k| &k.chapter == c && k.kind == "drill").collect();
            let proven = topics.iter().filter(|k| k.spaced(rule)).count();
            if state.wip.contains(c) {
                let written = std::fs::read_to_string(app.ws.peek().mastery(c)).map_or(0, |t| forge_core::mastery::parse(&t).topics.len());
                let then = app.needs(c).unwrap_or("Alt+f finishes");
                (format!("Topics · {} · WIP", app.title(c)), format!("work in progress · {written} topics · {then}"))
            } else if state.no_text.contains(c) {
                (format!("Topics · {}", app.title(c)), "needs text · not asked until it is added".to_string())
            } else {
                (format!("Topics · {}", app.title(c)), format!("{proven} of {} proven", topics.len()))
            }
        }
    };
    // Open confusions are said on the chapter itself, whatever else is true of it.
    let open = chapter.as_ref().map_or(0, |c| (app.confused)().get(c).copied().unwrap_or(0));
    let right = match open {
        0 => right,
        1 => format!("1 confusion open (Alt+8) · {right}"),
        n => format!("{n} confusions open (Alt+8) · {right}"),
    };
    drop(state);
    rsx! {
        PaneBox { pane: Pane::Mastery, n: 1, title, right,
            if let Some(slug) = chapter {
                NvimPane {
                    id: "ed-mastery",
                    file: app.ws.peek().mastery(&slug),
                    on_cursor: move |l: usize| {
                        let mut line = app.mastery_line;
                        line.set(l);
                    },
                    on_ready: move |c: NvimClient| {
                        let mut ed = app.ed_left;
                        ed.set(Some(c.clone()));
                        // Enter on a bullet starts the next bullet.
                        let bullets = c.clone();
                        spawn(async move {
                            let _ = bullets.lua("local function b() vim.bo.comments = 'b:-' vim.opt_local.formatoptions:append('ro') end vim.api.nvim_create_autocmd('BufEnter', { callback = b }) b()", vec![]).await;
                        });
                        spawn(theme_editor(c, app.cfg.peek().theme.clone()));
                    },
                    on_saved: move |auto: bool| {
                        let Some(chapter) = app.chapter.peek().clone() else { return };
                        let (mut version, mut dirty) = (app.version, app.dirty);
                        *version.write() += 1;
                        *dirty.write() += 1;
                        if auto {
                            // Autosave protects the text; a version goes to history every few minutes.
                            if kept.peek().elapsed().as_secs() >= 300 {
                                kept.set(std::time::Instant::now());
                                app.keep_history(&chapter, "autosaved");
                            }
                            return;
                        }
                        // An explicit :w also registers the topics of a finished chapter.
                        app.keep_history(&chapter, "saved");
                        session::place_from_file(app, &chapter);
                        session::touched(app, &chapter);
                        match app.sync_mastery(&chapter) {
                            Some(summary) => app.say(&summary),
                            // A plain confirmation never replaces what a command just reported.
                            None if !app.message.peek().is_empty() && !app.message.peek().starts_with("Saved") => {}
                            None if app.is_wip(&chapter) => app.say("Saved · work in progress"),
                            None => app.say("Saved"),
                        }
                        // A save by hand is carried to the other computers at once, in the background.
                        session::sync_after_save(app);
                    },
                    on_recovered: move |()| app.note("Unsaved topics from last time were brought back. `:w` keeps them, `u` undoes."),
                    on_problem: move |text: String| editor_problem(app, &text),
                    on_mode: move |m: String| {
                        let mut mode = app.mode;
                        mode.set(m);
                    },
                    on_command: move |cmd: String| session::run(app, format!("/{}", cmd.trim_start_matches('/'))),
                }
            } else {
                div { class: "empty",
                    p { b { "No chapter open." } }
                    p { "Type " code { "/new <title>" } " in the tutor prompt to start one, or " code { "/import" } " to bring your BookDojo chapters over." }
                    p { "This pane is where you write the questions you want to be able to answer. One bullet is one topic." }
                }
            }
        }
    }
}

/// Tell the learner about an editor problem, once while it lasts.
fn editor_problem(app: App, text: &str) {
    if app.feed.peek().last().is_none_or(|e| e.text != text) {
        app.push(Kind::Error, "", text);
    }
}

/// Your Vim settings, edited in the app. Saving applies them everywhere at once.
#[component]
fn VimrcView() -> Element {
    let app = use_context::<App>();
    rsx! {
        NvimPane {
            id: "ed-vimrc",
            file: crate::nvim::vimrc_path(),
            on_ready: move |c: NvimClient| {
                let mut ed = app.ed_vimrc;
                ed.set(Some(c.clone()));
                spawn(theme_editor(c, app.cfg.peek().theme.clone()));
            },
            on_saved: move |_| {
                spawn(async move {
                    let mut problem = None;
                    for c in app.editors() {
                        problem = c.apply_vimrc().await.or(problem);
                    }
                    if let Some(p) = problem { editor_problem(app, &format!("Your Vim settings have a mistake, so the editors run on the built-in defaults plus whatever loaded before it.\n\n`{}`", p.lines().last().unwrap_or(&p).trim())) } else {
                        app.say("Vim settings applied to every editor");
                        // They sync like everything else.
                        let mut dirty = app.dirty;
                        *dirty.write() += 1;
                        session::sync_after_save(app);
                    }
                });
            },
            on_mode: move |m: String| {
                let mut mode = app.mode;
                mode.set(m);
            },
            on_command: move |cmd: String| session::run(app, format!("/{}", cmd.trim_start_matches('/'))),
        }
    }
}

/// The to-do list: one item a line, ticked with Enter. Saving syncs it.
#[component]
fn TodoView() -> Element {
    let app = use_context::<App>();
    rsx! {
        NvimPane {
            id: "ed-todo",
            file: app.ws.peek().todo(),
            on_ready: move |c: NvimClient| {
                let mut ed = app.ed_todo;
                ed.set(Some(c.clone()));
                let keys = c.clone();
                spawn(async move {
                    // Enter ticks or unticks the line; a new line under an item starts the next item.
                    let _ = keys.lua(session::TODO_LUA, vec![]).await;
                });
                spawn(theme_editor(c, app.cfg.peek().theme.clone()));
            },
            on_text: move |text: String| {
                let mut todo = app.todo_text;
                todo.set(text);
            },
            on_saved: move |auto: bool| {
                let mut dirty = app.dirty;
                *dirty.write() += 1;
                if !auto {
                    let (open, done) = forge_core::todo::counts(&app.todo_text.peek());
                    app.say(&format!("To-do list saved · {open} open, {done} done"));
                    session::sync_after_save(app);
                }
            },
            on_problem: move |text: String| editor_problem(app, &text),
            on_mode: move |m: String| {
                let mut mode = app.mode;
                mode.set(m);
            },
            on_command: move |cmd: String| session::run(app, format!("/{}", cmd.trim_start_matches('/'))),
        }
    }
}

/// What confuses the learner about the open chapter, written in depth. One file
/// for each chapter; the pane follows the chapter that is open.
#[component]
fn ConfusionsView() -> Element {
    let app = use_context::<App>();
    let Some(slug) = (app.chapter)() else {
        return rsx! { div { id: "ed-confusions", class: "pane-body side-body", tabindex: "0", div { class: "empty", "No chapter open. Confusions belong to a chapter: open one first." } } };
    };
    let file = app.ws.peek().confusions(&slug);
    if !file.exists() {
        let _ = forge_core::safe::write_atomic(&file, "");
    }
    // However the chapter came to change, the pane ends up holding that chapter's file.
    use_effect(use_reactive!(|slug| {
        spawn(async move {
            session::point_confusions(app, &slug).await;
        });
    }));
    rsx! {
        NvimPane {
            id: "ed-confusions",
            file,
            on_ready: move |c: NvimClient| {
                let mut ed = app.ed_confusions;
                ed.set(Some(c.clone()));
                let keys = c.clone();
                spawn(async move {
                    // Enter moves the confusion under the cursor on: open, settled, parked.
                    let _ = keys.lua(session::CONFUSIONS_LUA, vec![]).await;
                });
                spawn(theme_editor(c, app.cfg.peek().theme.clone()));
            },
            on_text: move |text: String| {
                let mut held = app.confusions_text;
                held.set(text);
            },
            on_saved: move |auto: bool| {
                let (mut dirty, mut version) = (app.dirty, app.version);
                *dirty.write() += 1;
                app.refresh_confused();
                *version.write() += 1;
                if !auto {
                    if let Ok(text) = std::fs::read_to_string(app.ws.peek().confusions(&slug)) {
                        let _ = app.history().keep(&crate::app::confusions_name(&slug), &text, "saved", chrono::Utc::now());
                    }
                    let (open, parked, settled) = forge_core::confusions::counts(&app.confusions_text.peek());
                    if *app.confusions_quiet.peek() {
                        session::sync_after_save(app);
                    } else {
                        // One settled here, with Enter, becomes a topic like one settled with /resolve.
                        let slug = slug.clone();
                        spawn(async move {
                            let made = session::settled_to_topics(app, &slug).await;
                            let more = match made {
                                0 => String::new(),
                                1 => " · the one you settled is now a topic, so it is asked again later".to_string(),
                                n => format!(" · the {n} you settled are now topics, so they are asked again later"),
                            };
                            app.say(&format!("Confusions saved · {open} open, {parked} parked, {settled} settled{more}"));
                            session::sync_after_save(app);
                        });
                    }
                }
            },
            on_problem: move |text: String| editor_problem(app, &text),
            on_mode: move |m: String| {
                let mut mode = app.mode;
                mode.set(m);
            },
            on_command: move |cmd: String| session::run(app, format!("/{}", cmd.trim_start_matches('/'))),
        }
    }
}

fn topic_title(app: App, key: &str) -> String {
    app.title(forge_core::state::split_key(key).0)
}

#[component]
fn AnswerPane() -> Element {
    let app = use_context::<App>();
    let phase = app.phase.read().clone();
    // The question sits above the editor; the editor holds only what you write.
    let (label, question) = match &phase {
        Phase::Awaiting(q) | Phase::Confidence(q, ..) => (format!("{} · {}{}", if q.mixed { "mixed".to_string() } else { topic_title(app, &q.key) }, q.mode, if q.aided { " · aided" } else { "" }), q.text.clone()),
        Phase::Grading(p) => (format!("{} · {}", topic_title(app, &p.q.key), p.q.mode), p.q.text.clone()),
        Phase::Elaborating(p) => ("follow-up · answer in the prompt below".to_string(), p.follow_up.clone()),
        Phase::Dumping { scope, .. } | Phase::DumpPredict { scope, .. } => {
            ("brain dump".to_string(), format!("Close the excerpt. Write everything you can recall of **{scope}**, in any order."))
        }
        _ => (String::new(), String::new()),
    };
    let html = crate::app::render_md(&question);
    let qkey = match &phase {
        Phase::Awaiting(q) | Phase::Confidence(q, ..) => q.key.clone(),
        Phase::Grading(p) => p.q.key.clone(),
        _ => String::new(),
    };
    rsx! {
        PaneBox { pane: Pane::Answer, n: 2, title: "Answer", right: "", class: "answer",
            if !question.is_empty() {
                div { class: "qcard", "data-key": "{qkey}",
                    div { class: "label", "{label}" }
                    div { class: "md", dangerous_inner_html: "{html}" }
                }
            }
            NvimPane {
                id: "ed-answer",
                file: app.ws.peek().answer(),
                on_problem: move |text: String| editor_problem(app, &text),
                on_ready: move |c: NvimClient| {
                    let mut ed = app.ed_answer;
                    ed.set(Some(c.clone()));
                    spawn(theme_editor(c, app.cfg.peek().theme.clone()));
                },
                on_mode: move |m: String| {
                    let mut mode = app.mode;
                    mode.set(m);
                },
                on_saved: move |auto: bool| {
                    // Saved is kept, not handed in: say how it gets graded.
                    let written = std::fs::read_to_string(app.ws.peek().answer()).is_ok_and(|t| !forge_core::answer::parse(&t).answer.is_empty());
                    if !auto && written && matches!(&*app.phase.peek(), Phase::Awaiting(_)) {
                        app.say("Answer saved · Alt+Enter or /next hands it in to be graded");
                    }
                },
                on_command: move |cmd: String| session::run(app, format!("/{}", cmd.trim_start_matches('/'))),
            }
        }
    }
}

fn entry_class(e: &Entry) -> String {
    match e.kind {
        Kind::User => "entry user".into(),
        Kind::Tutor => "entry tutor".into(),
        Kind::Note => "entry note".into(),
        Kind::Error => "entry error".into(),
        Kind::Question => "entry question".into(),
        Kind::Grade(g) => format!("entry grade {}", g.label()),
    }
}

#[component]
fn GradeBar() -> Element {
    let app = use_context::<App>();
    let phase = app.phase.read().clone();
    let key = move |k: &'static str| move |_| session::run_quiet(app, k.to_string());
    match phase {
        Phase::Confidence(..) => rsx! {
            div { class: "bar",
                span { "Handed in. How sure are you?" }
                for (k, word) in [("1", "guess"), ("2", "unsure"), ("3", "fairly sure"), ("4", "certain")] {
                    button { onclick: key(k), span { class: "k", "{k}" } "{word}" }
                }
                span { "Enter goes straight to the feedback" }
            }
        },
        Phase::Grading(p) => {
            // What each grade does to the schedule, so the choice is informed.
            let mut next = app.state.read().cards.get(&p.q.key).map_or_default(|c| app.sched().preview(c, Utc::now()));
            if p.elaboration {
                // A follow-up moves the topic's schedule only when it is missed.
                for kept in &mut next[1..] {
                    *kept = "kept".to_string();
                }
            }
            rsx! {
                div { class: "bar grades",
                    for (i, (k, g)) in [("1", Grade::Fail), ("2", Grade::Partial), ("3", Grade::Pass), ("4", Grade::Easy)].into_iter().enumerate() {
                        button { class: if p.suggested == Some(g) { "grade suggested {g.label()}" } else { "grade {g.label()}" }, onclick: key(k),
                            title: "{g.word()}: back in {next[i]}",
                            span { class: "top", span { class: "k", "{k}" } "{g.word()}" }
                            span { class: "next", "{next[i]}" }
                        }
                    }
                    if p.elaboration { span { "Follow-up ·" } }
                    {p.suggested.map_or_else(|| rsx! { span { "Your call" } }, |g| rsx! { span { "Tutor suggests {g.word()} · Enter accepts" } })}
                }
            }
        }
        Phase::DumpPredict { .. } => rsx! {
            div { class: "bar",
                span { "How much of it did you get down?" }
                for (k, word) in [("1", "a quarter"), ("2", "half"), ("3", "most"), ("4", "nearly all")] {
                    button { onclick: key(k), span { class: "k", "{k}" } "{word}" }
                }
                span { "Enter skips" }
            }
        },
        Phase::Elaborating(_) => rsx! { div { class: "bar", "Follow-up · answer here · /skip" } },
        Phase::Awaiting(_) | Phase::Dumping { .. } => rsx! { div { class: "bar", "Alt+Enter submits · /hint · /skip" } },
        Phase::Busy => rsx! { div { class: "bar", "Alt+. stops" } },
        Phase::GoalDraft { .. } => rsx! { div { class: "bar", "Enter saves the goal · /skip discards" } },
        Phase::AwaitKey => rsx! { div { class: "bar", "API key · masked, not logged · empty Enter cancels" } },
        Phase::Idle => rsx! {},
    }
}

#[component]
fn TutorDock() -> Element {
    let app = use_context::<App>();
    let mut input = app.input;
    let mut history = use_signal(Vec::<String>::new);
    let mut hist_at = use_signal(|| None::<usize>);
    let feed = app.feed.read().clone();
    let masked = *app.phase.read() == Phase::AwaitKey;
    let text = input();
    let rows = text.lines().count().clamp(1, 8) + usize::from(text.ends_with('\n'));

    // A new entry resets following; streamed text follows only if the reader has not scrolled away.
    use_effect(move || {
        let _ = app.feed.read().len();
        document::eval("window.forgeFollow && window.forgeFollow(true)");
    });
    use_effect(move || {
        let _ = app.feed.read().last().map(|e| e.text.len());
        document::eval("window.forgeFollow && window.forgeFollow()");
    });

    // Tab completion. While Tab is cycling, the list stays that of the text the cycle began from.
    let mut cycle = use_signal(|| None::<(String, usize)>);
    let cycling = cycle();
    let offers: Vec<(String, String, String)> = if masked {
        Vec::new()
    } else {
        session::complete(app, cycling.as_ref().map_or(text.as_str(), |c| c.0.as_str()))
    };
    let chosen = cycling.as_ref().map(|c| c.1);
    // Seven rows around the chosen one.
    let from = chosen.map_or(0, |i| i.saturating_sub(6));
    let matches: Vec<(usize, &(String, String, String))> = offers.iter().enumerate().skip(from).take(7).collect();
    let offers_tab = offers.clone();

    let mut send = move || {
        let mut text = input.peek().clone();
        cycle.set(None);
        // An unfinished command that can only be one thing is that thing.
        if *app.phase.peek() != Phase::AwaitKey {
            match session::enter(&text) {
                session::Settled::Run(line) => text = line,
                session::Settled::Fill(line) => {
                    input.set(line);
                    return;
                }
                session::Settled::Unsure(names) => {
                    app.say(&format!("{} could be {} · Tab chooses", text.trim(), names.join(", ")));
                    return;
                }
            }
        }
        input.set(String::new());
        if !text.trim().is_empty() && *app.phase.peek() != Phase::AwaitKey {
            history.write().push(text.clone());
            hist_at.set(None);
        }
        session::run(app, text);
    };
    let onkeydown = move |e: KeyboardEvent| {
        let empty = input.peek().is_empty();
        let choice = matches!(*app.phase.peek(), Phase::Confidence(..) | Phase::Grading(_) | Phase::DumpPredict { .. });
        match e.key() {
            Key::Enter if !e.modifiers().contains(Modifiers::SHIFT) => {
                e.prevent_default();
                send();
            }
            // While choosing from the list, Esc puts back what was typed.
            Key::Escape if cycle.peek().is_some() => {
                e.prevent_default();
                let base = cycle.peek().clone().map_or_default(|c| c.0);
                cycle.set(None);
                input.set(base);
            }
            Key::Escape => session::stop(app),
            Key::Character(c) if empty && choice && matches!(c.as_str(), "1" | "2" | "3" | "4") => {
                e.prevent_default();
                session::run_quiet(app, c);
            }
            // Tab, or the arrows while the list is up, moves through what it could be.
            key if matches!(key, Key::Tab) || (matches!(key, Key::ArrowUp | Key::ArrowDown) && !offers_tab.is_empty() && hist_at.peek().is_none() && input.peek().starts_with('/')) => {
                e.prevent_default();
                let n = offers_tab.len();
                if n == 0 {
                    return;
                }
                let back = e.modifiers().contains(Modifiers::SHIFT) || matches!(key, Key::ArrowUp);
                // First as far as every match agrees; from there Tab goes through them one by one.
                if matches!(key, Key::Tab) && !back && cycle.peek().is_none() && n > 1 {
                    let typed = input.peek().clone();
                    if let Some(shared) = session::common(&typed, &offers_tab) {
                        input.set(shared);
                        return;
                    }
                }
                let now = cycle.peek().clone();
                let (base, at) = match now {
                    Some((base, i)) => (base, (i + if back { n - 1 } else { 1 }) % n),
                    None if n == 1 => {
                        // Only one thing it can be: finish it, ready for what comes next.
                        input.set(offers_tab[0].0.clone());
                        return;
                    }
                    None => {
                        let base = input.peek().clone();
                        (base, 0)
                    }
                };
                cycle.set(Some((base, at)));
                input.set(offers_tab[at].0.clone());
            }
            // Line editing as in Vim's insert mode and the shell.
            Key::Character(c) if e.modifiers().contains(Modifiers::CONTROL) && c.eq_ignore_ascii_case("u") => {
                e.prevent_default();
                input.set(String::new());
            }
            Key::Character(c) if e.modifiers().contains(Modifiers::CONTROL) && c.eq_ignore_ascii_case("w") => {
                e.prevent_default();
                let now = input.peek().clone();
                let kept = now.trim_end();
                input.set(kept[..kept.rfind(char::is_whitespace).map_or(0, |i| i + 1)].to_string());
            }
            // Earlier commands: Up and Down, or Ctrl+p and Ctrl+n.
            key if matches!(key, Key::ArrowUp | Key::ArrowDown) || (e.modifiers().contains(Modifiers::CONTROL) && matches!(&key, Key::Character(c) if c.eq_ignore_ascii_case("p") || c.eq_ignore_ascii_case("n"))) => {
                let back = matches!(&key, Key::ArrowUp) || matches!(&key, Key::Character(c) if c.eq_ignore_ascii_case("p"));
                let past = history.peek().clone();
                let at = *hist_at.peek();
                if !(empty || at.is_some()) || past.is_empty() {
                    return;
                }
                e.prevent_default();
                let next = match (at, back) {
                    (None, true) => Some(past.len() - 1),
                    (Some(i), true) => Some(i.saturating_sub(1)),
                    (Some(i), false) if i + 1 < past.len() => Some(i + 1),
                    _ => None,
                };
                hist_at.set(next);
                input.set(next.map_or_default(|i| past[i].clone()));
            }
            _ => {}
        }
    };

    let (due, _) = app.today_done();
    let right = if app.api_key.read().is_some() { format!("{due} due") } else { format!("self-graded · {due} due") };
    rsx! {
        PaneBox { pane: Pane::Tutor, n: 3, title: "Tutor", right, class: "tutor",
            div { id: "log", class: "log", role: "log", aria_live: "polite",
                for (i, e) in feed.iter().enumerate() {
                    div { key: "{i}", class: entry_class(e),
                        if !e.label.is_empty() {
                            div { class: "label", "{e.label}" }
                        }
                        if e.kind == Kind::User {
                            "{e.text}"
                        } else {
                            div { class: "md", dangerous_inner_html: "{e.html}" }
                        }
                        if e.live && e.text.is_empty() {
                            span { class: "thinking", "thinking" }
                        } else if e.live {
                            span { class: "caret", aria_hidden: "true" }
                        }
                        if e.kind == Kind::Error && i + 1 == feed.len() && !app.last_cmd.read().is_empty() {
                            button { class: "retry", onclick: move |_| session::run_quiet(app, app.last_cmd.peek().clone()), "Retry" }
                        }
                    }
                }
            }
            button { class: "jump", onclick: move |_| { document::eval("window.forgeFollow && window.forgeFollow(true)"); },
                "Jump to latest"
            }
            GradeBar {}
            if let Some(q) = (app.queued)() {
                div { class: "queued",
                    span { class: "dim", "queued" }
                    span { class: "t", "{q}" }
                    button { onclick: move |_| { let mut queued = app.queued; queued.set(None); }, "remove" }
                }
            }
            if !matches.is_empty() {
                div { class: "slash",
                    for (i, (_, shown, what)) in matches.iter() {
                        div { key: "{i}", class: if chosen == Some(*i) || (chosen.is_none() && *i == 0) { "on" } else { "" },
                            onclick: { let pick = offers[*i].0.clone(); move |_| { cycle.set(None); input.set(pick.clone()); document::eval("window.forgeFocus('prompt')"); } },
                            span { class: "cmd", "{shown}" }
                            span { class: "what", "{what}" }
                        }
                    }
                    if offers.len() > 1 { div { class: "tabhint", span { class: "what", "Tab or ↓ next · Shift+Tab or ↑ back · Enter takes it · Esc puts back what you typed · {offers.len()} matches" } } }
                }
            }
            div { class: "prompt",
                span { class: "mark", "›" }
                if masked {
                    input {
                        id: "prompt",
                        r#type: "password",
                        placeholder: "API key",
                        value: "{text}",
                        oninput: move |e| input.set(e.value()),
                        onkeydown,
                    }
                } else {
                    textarea {
                        id: "prompt",
                        rows: "{rows}",
                        placeholder: if (app.layout)() == Layout::Mastery { "/wip  /done  /study  /history  /help" } else { "/next  /drill  /drill-code  /review  /help" },
                        spellcheck: "false",
                        value: "{text}",
                        oninput: move |e| { cycle.set(None); input.set(e.value()); },
                        onkeydown,
                    }
                }
            }
        }
    }
}

#[component]
fn ExcerptView() -> Element {
    let app = use_context::<App>();
    let _ = (app.version)();
    let chapter = (app.chapter)();
    let mut editing = app.excerpt_edit;
    let text = chapter.as_ref().map_or_default(|c| std::fs::read_to_string(app.ws.peek().excerpt(c)).unwrap_or_default());
    let html = use_memo(use_reactive!(|text| forge_core::cards::render_untrusted(&text)));
    let blank = forge_core::config::excerpt_is_blank(&text);
    let Some(slug) = chapter else {
        return rsx! { div { id: "side-excerpt", class: "pane-body side-body", tabindex: "0", div { class: "empty", "No chapter open." } } };
    };
    if editing() {
        return rsx! {
            NvimPane {
                key: "{slug}",
                id: "ed-excerpt",
                file: app.ws.peek().excerpt(&slug),
                on_ready: move |c: NvimClient| {
                    let mut ed = app.ed_excerpt;
                    ed.set(Some(c.clone()));
                    spawn(theme_editor(c, app.cfg.peek().theme.clone()));
                },
                on_saved: {
                    let slug = slug.clone();
                    move |auto: bool| {
                        let (mut version, mut dirty) = (app.version, app.dirty);
                        *version.write() += 1;
                        *dirty.write() += 1;
                        let had = !app.state.peek().no_text.contains(&slug);
                        let has = app.ws.peek().has_text(&slug);
                        // A finished chapter is never left without its text: what was there comes back.
                        if had && !has && !app.is_wip(&slug) {
                            let last = app.history().latest(&crate::app::text_name(&slug)).map(|(_, text)| text);
                            if let (Some(text), Some(c)) = (last, App::live(app.ed_excerpt)) {
                                spawn(async move {
                                    if c.set_text(&text).await.is_ok() {
                                        app.note("A chapter needs its text: its topics are checked against it. The text was put back. `/wip` first if you mean to replace it.");
                                    }
                                    app.refresh_text();
                                });
                                return;
                            }
                        }
                        app.refresh_text();
                        if !auto {
                            session::touched(app, &slug);
                            session::sync_after_save(app);
                        }
                        if has {
                            if !auto || !had {
                                app.keep_text_history(&slug, if auto { "autosaved" } else { "saved" });
                            }
                            if !had {
                                app.sync_mastery(&slug);
                                app.say("Text saved · this chapter's topics can be checked now");
                            } else if !auto && (app.message.peek().is_empty() || app.message.peek().starts_with("Text saved")) {
                                // A plain confirmation never replaces what a command just reported.
                                app.say("Text saved");
                            }
                        }
                    }
                },
                on_problem: move |text: String| editor_problem(app, &text),
                on_recovered: move |()| app.note("Unsaved excerpt text from last time was brought back. `:w` keeps it, `u` undoes."),
                on_mode: move |m: String| {
                    let mut mode = app.mode;
                    mode.set(m);
                },
                on_command: move |cmd: String| session::run(app, format!("/{}", cmd.trim_start_matches('/'))),
            }
        };
    }
    rsx! {
        div { id: "side-excerpt", class: "pane-body side-body", tabindex: "0",
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Character("e".into()) {
                    e.prevent_default();
                    editing.set(true);
                    app.focus(Pane::Excerpt);
                }
            },
            if blank {
                div { class: "empty",
                    p { b { "No excerpt yet." } }
                    p { "The excerpt is the text your answers are checked against. Press " kbd { "e" } " to edit, paste the chapter text, and save with " code { ":w" } "." }
                }
            } else {
                div { class: "pad md", dangerous_inner_html: "{html}" }
            }
        }
    }
}

#[component]
fn CardsView() -> Element {
    let app = use_context::<App>();
    let text = (app.cards_text)();
    let line = (app.cards_line)();
    let list = (app.cards_list)();
    let walk = (app.vetting)();
    let filter = (app.cards_filter)();
    let pick = (app.cards_pick)();
    let suggestion = (app.suggestion)();
    let anki_up = (app.anki_up)();
    let diags = use_memo(move || cards::lint(&app.cards_text.read()));
    let all = cards::parse(&text);
    let order = session::card_order(app, &all, &filter, walk);
    let at = pick.and_then(|i| order.iter().position(|&j| j == i)).unwrap_or(0);
    let current = if list { order.get(at).copied() } else { all.iter().position(|c| line < c.end_line).or_else(|| all.len().checked_sub(1)) };
    let shown = suggestion.as_ref().map(|s| s.card).or(current).and_then(|i| all.get(i).cloned());
    let count = |state: CardState| all.iter().filter(|c| c.state() == state && !(c.front.trim().is_empty() && c.back.trim().is_empty())).count();
    let (to_vet, ready) = (count(CardState::ToVet), count(CardState::Vetted));
    let open_title = app.chapter.read().as_ref().map_or_default(|c| app.title(c));

    // Whether Anki is there, asked while the pane is open.
    use_future(move || async move {
        loop {
            let url = app.cfg.peek().anki_url.clone();
            let up = forge_core::anki::Anki::new(&url).available().await;
            let mut known = app.anki_up;
            if *known.peek() != Some(up) {
                known.set(Some(up));
            }
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        }
    });

    // Show lint results inside the editor as signs and end-of-line text.
    use_effect(move || {
        let found: Vec<serde_json::Value> = diags
            .read()
            .iter()
            .map(|d| {
                serde_json::json!({
                    "lnum": d.line.saturating_sub(1), "col": 0, "message": d.message, "source": d.code,
                    "severity": match d.severity { cards::Severity::Error => 1, cards::Severity::Warning => 2, cards::Severity::Info => 3 },
                })
            })
            .collect();
        let json = serde_json::Value::Array(found).to_string().replace("]==]", "] ==]");
        if let Some(c) = app.ed_cards.read().clone() {
            spawn(async move {
                let lua = format!("local ns = vim.api.nvim_create_namespace('forge_lint')\nvim.diagnostic.set(ns, 0, vim.json.decode([==[{json}]==]))");
                let _ = c.lua(&lua, vec![]).await;
            });
        }
    });

    let order_keys = order.clone();
    // Close the pane and go back to the pane that was in use before it.
    let leave = move || {
        let before = *app.prev_focus.peek();
        app.close_side();
        app.focus(if before.is_side() { Pane::Tutor } else { before });
    };
    let edit = move |card: Option<usize>| {
        let all = cards::parse(&app.cards_text.peek());
        let (mut list, mut vetting) = (app.cards_list, app.vetting);
        list.set(false);
        vetting.set(false);
        app.focus(Pane::Cards);
        if let (Some(c), Some(card)) = (App::live(app.ed_cards), card.and_then(|i| all.get(i).cloned())) {
            spawn(async move {
                let _ = c.command(&format!("normal! {}Gzz", card.front_line + 2)).await;
            });
        }
    };
    let rows: Vec<_> = order
        .iter()
        .enumerate()
        .map(|(n, &i)| {
            let state = all[i].state();
            let head = (n == 0 || all[order[n - 1]].state() != state).then(|| (state.label().to_string(), order.iter().filter(|&&j| all[j].state() == state).count()));
            (n, i, all[i].clone(), state, head)
        })
        .collect();

    rsx! {
        div { class: if list { "cards list" } else { "cards edit" },
            div { id: "cards-list", class: "pane-body pad side-body cards-list", tabindex: "0",
                onkeydown: move |e: KeyboardEvent| {
                    let order = order_keys.clone();
                    let go = |d: i32| {
                        if let Some(&i) = order.get((at as i32 + d).clamp(0, (order.len() as i32 - 1).max(0)) as usize) {
                            let mut pick = app.cards_pick;
                            pick.set(Some(i));
                        }
                        document::eval("window.forgeReveal && window.forgeReveal()");
                    };
                    let here = order.get(at).copied();
                    match e.key() {
                        Key::Enter if walk => session::run_quiet(app, "/vet this".into()),
                        Key::Enter => edit(here),
                        Key::Escape if walk => session::run_quiet(app, "/vet stop".into()),
                        // Out of the pane in one key, back where you were.
                        Key::Escape => leave(),
                        Key::ArrowDown => go(1),
                        Key::ArrowUp => go(-1),
                        Key::Character(c) => match c.as_str() {
                            "j" => go(1),
                            "k" => go(-1),
                            "g" => go(-(order.len() as i32)),
                            "G" => go(order.len() as i32),
                            "e" | "l" => edit(here),
                            "v" => session::run_quiet(app, "/vet this".into()),
                            "x" => session::run_quiet(app, "/vet reject".into()),
                            "s" => session::run_quiet(app, "/send".into()),
                            "S" => session::run_quiet(app, "/send all".into()),
                            "a" => session::run_quiet(app, "/card suggest".into()),
                            "w" => session::run_quiet(app, if walk { "/vet stop".into() } else { "/vet".into() }),
                            "q" if walk => session::run_quiet(app, "/vet stop".into()),
                            "q" => leave(),
                            "n" => session::run_quiet(app, "/card".into()),
                            // Only the open chapter's cards, and back.
                            "c" => {
                                let mut filter = app.cards_filter;
                                let here = app.chapter.peek().as_ref().map_or_default(|c| app.title(c));
                                let now = if *filter.peek() == here { String::new() } else { here };
                                filter.set(now);
                            }
                            "/" => { e.prevent_default(); document::eval("window.forgeFocus('cards-filter')"); }
                            _ => {}
                        },
                        _ => {}
                    }
                },
                div { class: "seg",
                    if walk {
                        span { class: "dim", "vetting · {order.len()} left" }
                    } else {
                        span { class: "dim", "{order.len()} cards" }
                        if !filter.is_empty() && filter == open_title { span { class: "dim", "· this chapter" } }
                    }
                    input { id: "cards-filter", placeholder: "/ filter", value: "{filter}",
                        oninput: move |e| {
                            let (mut filter, mut pick) = (app.cards_filter, app.cards_pick);
                            filter.set(e.value());
                            pick.set(None);
                        },
                        onkeydown: move |e: KeyboardEvent| {
                            e.stop_propagation();
                            if matches!(e.key(), Key::Enter | Key::Escape) { document::eval("window.forgeFocus('cards-list')"); }
                        },
                    }
                }
                if rows.is_empty() {
                    div { class: "empty",
                        if filter.is_empty() && !walk {
                            p { b { "No cards yet." } }
                            p { "Put the cursor on a topic and press " kbd { "Alt" } kbd { "c" } ": the topic becomes the Front of a card." }
                        } else {
                            p { "No card matches." }
                        }
                    }
                }
                div { class: "card-rows",
                    for (n, i, card, state, head) in rows.iter() {
                        Fragment { key: "{i}",
                            if let Some((label, k)) = head {
                                div { class: "branch", span { class: "t", "{label}" } span { class: "w", "{k}" } }
                            }
                            div { class: if *n == at { "row sel leaf" } else { "row leaf" },
                                onclick: { let (i, n) = (*i, *n); move |_| { if n == at { edit(Some(i)); } else { let mut pick = app.cards_pick; pick.set(Some(i)); } } },
                                span { class: "cstate {state.label().replace(' ', \"-\")}", "{state.label()}" }
                                span { class: "t", {card.front.trim().lines().next().unwrap_or("(no Front yet)").to_string()} }
                                if let Some(chapter) = session::card_chapter(card) { span { class: "w", {app.title(chapter)} } }
                                if !card.deck.is_empty() { span { class: "w", "{card.deck}" } }
                            }
                        }
                    }
                }
                div { class: "hints",
                    if walk {
                        span { kbd { "Enter" } " vets, next" }
                        span { kbd { "e" } " edit" }
                        span { kbd { "x" } " reject" }
                        span { kbd { "q" } " stop" }
                    } else {
                        span { kbd { "j" } kbd { "k" } " move" }
                        span { kbd { "Enter" } " change" }
                        span { kbd { "v" } " vet" }
                        span { kbd { "s" } " send" }
                        span { kbd { "a" } " ask tutor" }
                        span { kbd { "c" } " this chapter" }
                        span { kbd { "/" } " filter" }
                        span { kbd { "q" } " close" }
                    }
                }
            }
            div { class: "cards-editor",
                NvimPane {
                    id: "ed-cards",
                    file: app.ws.peek().cards(),
                    on_problem: move |text: String| editor_problem(app, &text),
                    on_ready: move |c: NvimClient| {
                        let mut ed = app.ed_cards;
                        ed.set(Some(c.clone()));
                        spawn(theme_editor(c, app.cfg.peek().theme.clone()));
                    },
                    on_text: move |t: String| {
                        let mut text = app.cards_text;
                        if *text.peek() != t {
                            text.set(t);
                        }
                    },
                    on_cursor: move |l: usize| {
                        let mut line = app.cards_line;
                        line.set(l);
                    },
                    on_mode: move |m: String| {
                        let mut mode = app.mode;
                        mode.set(m);
                    },
                    on_command: move |cmd: String| session::run(app, format!("/{}", cmd.trim_start_matches('/'))),
                }
                if !diags.read().is_empty() {
                    div { class: "diags",
                        for d in diags.read().iter() {
                            div {
                                span { class: match d.severity { cards::Severity::Error => "E", cards::Severity::Warning => "W", cards::Severity::Info => "I" },
                                    match d.severity { cards::Severity::Error => "E", cards::Severity::Warning => "W", cards::Severity::Info => "I" }
                                }
                                span { class: "dim", "{d.line}" }
                                span { class: "m", "{d.message}" }
                            }
                        }
                    }
                }
            }
            if let Some(s) = suggestion {
                // The tutor's words are shown beside the card, never in it, until they are taken.
                div { id: "card-suggestion", class: "preview suggestion", tabindex: "0",
                    onkeydown: move |e: KeyboardEvent| match e.key() {
                        Key::Enter => { e.prevent_default(); session::run_quiet(app, "/card take".into()); }
                        Key::Escape => { e.prevent_default(); session::run_quiet(app, "/card drop".into()); }
                        _ => {}
                    },
                    div { class: "label2", "Tutor suggests" }
                    div { class: "card",
                        if !s.front.is_empty() {
                            div { class: "face",
                                div { class: "label", "FRONT" }
                                div { class: "md", dangerous_inner_html: "{cards::render_untrusted(&s.front)}" }
                            }
                        }
                        if !s.back.is_empty() {
                            div { class: "face",
                                div { class: "label", "BACK" }
                                div { class: "md", dangerous_inner_html: "{cards::render_untrusted(&s.back)}" }
                            }
                        }
                    }
                    if !s.quote.is_empty() { div { class: "quote", span { class: "dim", "from the chapter  " } "{s.quote}" } }
                    if let Some(card) = &shown {
                        div { class: "label2", "Your card now" }
                        div { class: "card",
                            div { class: "face", div { class: "label", "FRONT" } div { class: "md", dangerous_inner_html: "{cards::render(&card.front)}" } }
                            div { class: "face", div { class: "label", "BACK" } div { class: "md", dangerous_inner_html: "{cards::render(&card.back)}" } }
                        }
                    }
                    div { class: "hints",
                        span { kbd { "Enter" } " takes it" }
                        span { kbd { "Esc" } " drops it" }
                        span { "it is vetted like any other card" }
                    }
                }
            } else {
                div { class: "preview",
                    if let Some(card) = &shown {
                        div { class: "card",
                            // A sentence with gaps is shown the way Anki asks it, then filled in.
                            if card.is_cloze() {
                                div { class: "face",
                                    div { class: "label", "CLOZE · AS ASKED" }
                                    div { class: "md", dangerous_inner_html: "{cards::render(&cards::cloze_asked(&card.front))}" }
                                }
                                div { class: "face",
                                    div { class: "label", "FILLED IN" }
                                    div { class: "md", dangerous_inner_html: "{cards::render(&cards::cloze_filled(&card.front))}" }
                                    if !card.back.trim().is_empty() { div { class: "md", dangerous_inner_html: "{cards::render(&card.back)}" } }
                                }
                            } else {
                                div { class: "face",
                                    div { class: "label", "FRONT" }
                                    div { class: "md", dangerous_inner_html: "{cards::render(&card.front)}" }
                                }
                                div { class: "face",
                                    div { class: "label", "BACK" }
                                    div { class: "md", dangerous_inner_html: "{cards::render(&card.back)}" }
                                }
                            }
                        }
                        if let Some(quote) = &card.quote { div { class: "quote", span { class: "dim", "from the chapter  " } "{quote}" } }
                        div { class: "hints",
                            span { class: "cstate {card.state().label().replace(' ', \"-\")}", "{card.state().label()}" }
                            match card.state() {
                                CardState::Draft => rsx! { span { kbd { "Alt" } kbd { "a" } " asks the tutor for a suggestion" } },
                                CardState::ToVet => rsx! { span { "read it, then " kbd { "Alt" } kbd { "v" } " vets it" } },
                                CardState::Vetted => rsx! { span { kbd { "Alt" } kbd { "Enter" } if card.note_id.is_some() { " updates it in Anki" } else { " sends it to Anki" } } },
                                CardState::Sent => rsx! { span { "in Anki as it stands" } },
                                CardState::Rejected => rsx! { span { "kept here, never sent · " kbd { "Alt" } kbd { "v" } " vets it after all" } },
                            }
                            if !card.deck.is_empty() { span { "deck {card.deck}" } }
                            if !card.tags.is_empty() { span { "tags {card.tags.join(\", \")}" } }
                        }
                    } else {
                        div { class: "empty", "A card is " code { "## Front" } " then " code { "## Back" } ". Fenced code with a language tag is highlighted. " code { "/card" } " starts one from the topic you are on." }
                    }
                    div { class: "hints",
                        if to_vet > 0 { span { "{to_vet} to vet" } }
                        if ready > 0 { span { "{ready} vetted, not sent" } }
                        match anki_up {
                            Some(true) => rsx! { span { "Anki connected" } },
                            Some(false) => rsx! { span { "Anki is not open: vetted cards wait" } },
                            None => rsx! {},
                        }
                        span { kbd { "Alt" } kbd { "5" } if list { " editor" } else { " list" } }
                        if !list { span { kbd { "Alt" } kbd { "q" } " close" } }
                    }
                }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct Row {
    id: String,
    /// 0 drill goal, 1 chapter outcome, 2 chapter.
    kind: u8,
    title: String,
    sub: String,
    cards: Vec<CardProgress>,
    mastered: bool,
    when: String,
    cmd: String,
    search: String,
}

fn goal_rows(app: App) -> Vec<Row> {
    let _ = (app.version)();
    let state = app.state.read();
    let (sched, rule, now) = (app.sched(), app.rule(), Utc::now());
    let ws = app.ws.peek().clone();
    let mut rows = Vec::new();
    for g in goals::parse(&std::fs::read_to_string(ws.goals()).unwrap_or_default()) {
        let s = goals::drill_goal_status(&g, &state, &sched, rule, now);
        rows.push(Row {
            search: format!("{} {} {}", s.title, s.outcome, g.scope.clone().unwrap_or_default()).to_lowercase(),
            cmd: format!("/drill goals {}", g.id),
            id: g.id,
            kind: 0,
            title: s.title.clone(),
            sub: s.outcome.clone(),
            mastered: s.mastered,
            when: s.mastered_on.map_or_default(|d| d.to_string()),
            cards: s.cards,
        });
    }
    for s in goals::outcome_statuses(&state, &sched, rule, now) {
        let GoalKind::Outcome { chapter } = &s.kind else { continue };
        let tags = state.cards.get(&s.id).map_or_default(|c| c.tags.join(" "));
        rows.push(Row {
            search: format!("{} {chapter} {tags}", s.title).to_lowercase(),
            cmd: String::new(),
            id: s.id.clone(),
            kind: 1,
            title: s.title.lines().next().unwrap_or("").to_string(),
            sub: chapter.clone(),
            mastered: s.mastered,
            when: s.mastered_on.map_or_default(|d| d.to_string()),
            cards: s.cards,
        });
    }
    for slug in ws.chapters() {
        let topics: Vec<_> = state.live_cards().filter(|c| c.chapter == slug && c.kind == "drill").collect();
        if topics.is_empty() {
            continue;
        }
        let mut tags: Vec<&str> = topics.iter().flat_map(|c| c.tags.iter().map(String::as_str)).collect();
        tags.sort_unstable();
        tags.dedup();
        let cards: Vec<CardProgress> = topics.iter().map(|c| goals::card_progress(c, &sched, rule, now)).collect();
        rows.push(Row {
            search: format!("{slug} {}", tags.join(" ")).to_lowercase(),
            cmd: format!("/drill {slug}"),
            id: format!("chapter:{slug}"),
            kind: 2,
            title: ws.chapter_title(&slug),
            sub: tags.iter().filter(|t| !t.contains("::")).copied().collect::<Vec<_>>().join(" "),
            mastered: cards.iter().all(|c| c.spaced),
            when: String::new(),
            cards,
        });
    }
    rows
}

fn rel_due(due: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    due.map_or_else(
        || "never asked".to_string(),
        |d| match (local_date(d) - local_date(now)).num_days() {
            n if n < 0 => format!("overdue {} d", -n),
            0 => "due today".to_string(),
            n => format!("in {n} d"),
        },
    )
}

const fn mastery_word(m: Mastery) -> &'static str {
    match m {
        Mastery::New => "new",
        Mastery::Shaky => "shaky",
        Mastery::Solid => "solid",
        Mastery::Mastered => "mastered",
    }
}

#[component]
fn GoalsView() -> Element {
    let app = use_context::<App>();
    let mut filter = use_signal(|| 2u8);
    let mut query = use_signal(String::new);
    let mut sel = use_signal(|| 0usize);
    let mut open = app.goal_open;
    let mut typing = use_signal(|| false);
    let rows = goal_rows(app);
    // Predicted recall against what happened, so the schedule's numbers can be trusted or doubted.
    let honest = use_memo(move || {
        let c = forge_core::fit::calibration(&app.state.read(), &app.cfg.read().fsrs_parameters);
        (c.reviews, (c.predicted * 100.0).round() as u32, (c.recalled * 100.0).round() as u32)
    });
    let (cal_n, cal_expected, cal_recalled) = honest();
    let q = query().to_lowercase();
    let counts = [rows.iter().filter(|r| !r.mastered).count(), rows.iter().filter(|r| r.mastered).count(), rows.len()];
    let shown: Vec<Row> = rows
        .iter()
        .filter(|r| match filter() {
            0 => !r.mastered,
            1 => r.mastered,
            _ => true,
        })
        .filter(|r| q.is_empty() || q.split_whitespace().all(|w| r.search.contains(w)))
        .cloned()
        .collect();
    let at = sel().min(shown.len().saturating_sub(1));
    let detail = open().and_then(|id| rows.iter().find(|r| r.id == id).cloned());
    let rule = app.rule();
    let now = Utc::now();

    let shown_keys = shown.clone();
    let detail_key = detail.clone();
    let onkeydown = move |e: KeyboardEvent| {
        if typing() {
            if matches!(e.key(), Key::Escape | Key::Enter) {
                e.prevent_default();
                typing.set(false);
                document::eval("window.forgeFocus('side-goals')");
            }
            return;
        }
        let Key::Character(c) = e.key() else {
            match e.key() {
                Key::Enter if detail_key.is_none() => open.set(shown_keys.get(at).map(|r| r.id.clone())),
                Key::Backspace | Key::Escape => open.set(None),
                Key::ArrowDown => sel.set((at + 1).min(shown_keys.len().saturating_sub(1))),
                Key::ArrowUp => sel.set(at.saturating_sub(1)),
                _ => {}
            }
            document::eval("window.forgeReveal()");
            return;
        };
        let row = detail_key.clone().or_else(|| shown_keys.get(at).cloned());
        match c.as_str() {
            "j" => sel.set((at + 1).min(shown_keys.len().saturating_sub(1))),
            "k" => sel.set(at.saturating_sub(1)),
            "g" => sel.set(0),
            "G" => sel.set(shown_keys.len().saturating_sub(1)),
            "l" if detail_key.is_none() => open.set(shown_keys.get(at).map(|r| r.id.clone())),
            "h" => open.set(None),
            "a" => filter.set(0),
            "m" if detail_key.is_none() => filter.set(1),
            "*" => filter.set(2),
            "/" => {
                e.prevent_default();
                typing.set(true);
                document::eval("window.forgeFocus('goal-filter')");
            }
            "d" => {
                if let Some(r) = row.filter(|r| !r.cmd.is_empty()) {
                    session::run(app, r.cmd);
                }
            }
            "x" => {
                // A chapter outcome is shown by doing it; the learner reports that.
                if let Some(r) = row.filter(|r| r.kind == 1) {
                    app.record(Event::Review(Review {
                        key: r.id,
                        grade: Some(Grade::Pass),
                        mode: "goal".into(),
                        form: Some("demonstrated".into()),
                        self_reported: true,
                        ..Default::default()
                    }));
                    app.say("Recorded as demonstrated today (self-reported)");
                }
            }
            _ => {}
        }
        document::eval("window.forgeReveal()");
    };

    rsx! {
        div { id: "side-goals", class: "pane-body pad side-body", tabindex: "0", onkeydown,
            if let Some(r) = detail {
                {
                    let mut cards = r.cards.clone();
                    cards.sort_by(|a, b| a.recall.unwrap_or(-1.0).total_cmp(&b.recall.unwrap_or(-1.0)));
                    let proven = cards.iter().filter(|c| c.spaced).count();
                    let kind = ["drill goal", "chapter goal", "chapter"][r.kind as usize];
                    let span = if rule.span_days > 0 { format!(" spanning {} days or more", rule.span_days) } else { String::new() };
                    rsx! {
                        div { class: "crumb", "Goals › {kind}" }
                        h2 { class: "title", "{r.title}" }
                        if !r.sub.is_empty() && r.sub != r.title {
                            div { class: "dim", "{r.sub}" }
                        }
                        div { class: "dim",
                            if r.mastered { "Mastered {r.when}. " } else { "Active. " }
                            "{proven} of {cards.len()} proven. "
                            if r.kind == 1 {
                                "Proven when you have demonstrated it on {rule.pass_days} different days{span}; you report that yourself."
                            } else {
                                "A topic is proven by an unaided pass on {rule.pass_days} different days{span}."
                            }
                        }
                        div { class: "hints",
                            if !r.cmd.is_empty() { span { kbd { "d" } " drill this, worst first" } }
                            if r.kind == 1 { span { kbd { "x" } " I demonstrated this today" } }
                            span { kbd { "h" } " back" }
                        }
                        for c in cards.iter() {
                            div { key: "{c.key}", class: "crow", title: "{c.key}",
                                div { class: "q", {c.item.lines().next().unwrap_or("").to_string()} }
                                div { class: "meta",
                                    span { class: "{mastery_word(c.mastery)}", "{mastery_word(c.mastery)}" }
                                    if let Some(p) = c.recall { span { {format!("recall {:.0}%", p * 100.0)} } }
                                    if c.due.is_some() { span { {rel_due(c.due, now)} } }
                                    span { {c.blocker.clone().unwrap_or_else(|| if c.clean_today { "clean today".into() } else { "proven".into() })} }
                                    span { "{c.key}" }
                                }
                            }
                        }
                    }
                }
            } else {
                div { class: "seg",
                    for (i, word) in ["Active", "Mastered", "All"].into_iter().enumerate() {
                        button { class: if filter() == i as u8 { "on" }, onclick: move |_| filter.set(i as u8), "{word} {counts[i]}" }
                    }
                    input {
                        id: "goal-filter",
                        placeholder: "/ filter by name or tag",
                        value: "{query}",
                        oninput: move |e| {
                            query.set(e.value());
                            sel.set(0);
                        },
                        onfocus: move |_| typing.set(true),
                        onblur: move |_| typing.set(false),
                    }
                }
                if !rows.is_empty() && shown.is_empty() {
                    div { class: "empty",
                        if filter() == 1 { "Nothing is mastered yet. A topic counts once you pass it unaided on {rule.pass_days} different days." } else { "Nothing matches." }
                    }
                }
                if rows.is_empty() {
                    div { class: "empty",
                        p { b { "Nothing to show yet." } }
                        p { "Topics are the bullets you write in the Topics pane. " code { "/goal <outcome>" } " declares a goal across chapters." }
                    }
                }
                for (kind, heading) in [(0u8, "Drill goals"), (1, "Chapter goals"), (2, "Chapters")] {
                    if shown.iter().any(|r| r.kind == kind) {
                        div { class: "group", "{heading}" }
                    }
                    for (i, r) in shown.iter().enumerate().filter(|(_, r)| r.kind == kind) {
                        {
                            let proven = r.cards.iter().filter(|c| c.spaced).count();
                            let total = r.cards.len().max(1);
                            let due = r.cards.iter().filter(|c| c.due.is_some_and(|d| d <= now)).count();
                            let id = r.id.clone();
                            rsx! {
                                div { key: "{r.id}", class: if i == at { "row sel" } else { "row" },
                                    onclick: move |_| sel.set(i),
                                    ondoubleclick: move |_| open.set(Some(id.clone())),
                                    span { class: if r.mastered { "state mastered" } else { "state" }, if r.mastered { "✓ mastered" } else { "· active" } }
                                    span { class: "t", "{r.title}" }
                                    span { class: "w", "{r.sub}" }
                                    if due > 0 { span { class: "w", "{due} due" } }
                                    span { class: "w", if r.kind == 1 { "{r.cards[0].pass_days}/{rule.pass_days} days" } else { "{proven}/{r.cards.len()}" } }
                                    span { class: "meter", i { width: "{proven * 100 / total}%" } }
                                }
                            }
                        }
                    }
                }
                div { id: "calibration", class: "dim", style: "margin-top: 10px; font-size: 12px",
                    if cal_n == 0 {
                        "Schedule: no review a day or more after the one before yet, so its predictions are untested"
                    } else {
                        "Schedule: expected {cal_expected}% recall, you recalled {cal_recalled}% over {cal_n} reviews · " code { "/fit check" } " for more, " code { "/fit" } " fits it to you"
                    }
                }
                div { class: "hints",
                    span { kbd { "j" } kbd { "k" } " move" }
                    span { kbd { "Enter" } " open" }
                span { kbd { "Alt+b" } " previous chapter" }
                    span { kbd { "d" } " drill" }
                    span { kbd { "a" } " active " kbd { "m" } " mastered " kbd { "*" } " all" }
                    span { kbd { "/" } " filter" }
                }
            }
        }
    }
}

fn pct(v: Option<f32>) -> String {
    v.map_or_else(|| "—".to_string(), |p| format!("{:.0}%", p * 100.0))
}

#[component]
fn TodayView() -> Element {
    let app = use_context::<App>();
    let now = Utc::now();
    let t = {
        let log = app.log.read();
        let state = app.state.read();
        today::compute(&log.events, &state, &app.sched(), app.rule(), now)
    };
    let date = now.with_timezone(&chrono::Local).format("%A %-d %B").to_string();
    let mut cell = use_signal(|| None::<usize>);
    let days = t.grid.len().max(1);
    let sentence = match (t.due.len(), t.topics) {
        (_, 0) => "No topics yet.".to_string(),
        (0, _) => "Nothing due.".to_string(),
        (n, _) => format!("{n} due, about {} min.", t.est_minutes.max(1)),
    };
    let mut by_chapter = std::collections::BTreeMap::<String, (usize, usize)>::new();
    for d in &t.due {
        let e = by_chapter.entry(d.chapter.clone()).or_default();
        e.0 += 1;
        e.1 += usize::from(d.overdue_days > 0);
    }
    let mut chapters: Vec<(String, (usize, usize))> = by_chapter.into_iter().collect();
    chapters.sort_by_key(|c| std::cmp::Reverse(c.1 .0));
    let heat = |n: u32| match n {
        0 => "",
        1..=9 => "h1",
        10..=24 => "h2",
        25..=49 => "h3",
        _ => "h4",
    };
    let cal = match t.calibration_gap {
        Some(g) if g.abs() < 5.0 => "well calibrated".to_string(),
        Some(g) if g > 0.0 => format!("overconfident by {g:.0} points"),
        Some(g) => format!("underconfident by {:.0} points", -g),
        None => "not enough rated answers yet".to_string(),
    };
    let forms = t.elaboration_forms.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(" · ");
    let retention_note = if t.true_retention.is_some() {
        format!("target {:.0}%, from {} spaced reviews", t.desired_retention * 100.0, t.retention_sample)
    } else {
        format!("shown after 30 spaced reviews ({} so far)", t.retention_sample)
    };
    rsx! {
        div { id: "side-today", class: "pane-body pad side-body", tabindex: "0",
            onkeydown: move |e: KeyboardEvent| {
                // h j k l walk the days of the grid; the line under it reads the day out.
                let step: i32 = match e.key() {
                    Key::Enter => return session::run_quiet(app, "/review".into()),
                    Key::Character(c) => match c.as_str() { "h" => -7, "l" => 7, "k" => -1, "j" => 1, _ => return },
                    _ => return,
                };
                let at = cell().unwrap_or(days - 1) as i32;
                cell.set(Some((at + step).clamp(0, (days as i32 - 1).max(0)) as usize));
            },
            div { class: "crumb", "{date}" }
            h2 { class: "title", "{sentence}" }
            if !t.due.is_empty() {
                div { class: "hints",
                    button { class: "primary", onclick: move |_| session::run(app, "/review".into()), "Start review" }
                    span { kbd { "Enter" } " or " kbd { "Alt+r" } " · questions switch chapter as you go" }
                }
                for (chapter, (n, overdue)) in chapters.iter().take(12) {
                    div { class: "row",
                        span { class: "t", {app.title(chapter)} }
                        if *overdue > 0 { span { class: "w", "{overdue} overdue" } }
                        span { class: "w", "{n} due" }
                    }
                }
            } else if t.topics > 0 {
                div { class: "dim", "/next continues this chapter; /drill all practises anyway." }
            } else {
                div { class: "dim", "Write questions as bullets in the Topics pane (Alt+1), then /next asks the first one." }
            }
            div { class: "stats",
                div { class: "stat", div { class: "v", "{t.recalls_today}" } div { class: "l", "recalls today · {t.passes_today} passed" } }
                div { class: "stat", div { class: "v", "{t.elaborations_today}" } div { class: "l", "elaborations today" } }
                div { class: "stat", div { class: "v", {pct(t.true_retention)} } div { class: "l", "true retention · {retention_note}" } }
                div { class: "stat", div { class: "v", "{t.days_this_week}" small { " / 7" } } div { class: "l", "days studied this week" } }
            }
            div { class: "group", "Last 12 weeks · recall attempts per day" }
            div { class: "heat", role: "img", aria_label: "Recall attempts per day for the last twelve weeks",
                for (i, (day, n)) in t.grid.iter().enumerate() {
                    i { class: if cell() == Some(i) { format!("{} cur", heat(*n)) } else { heat(*n).to_string() }, title: "{day}: {n}" }
                }
            }
            div { class: "dim heat-read",
                match cell().and_then(|i| t.grid.get(i)) {
                    Some((day, n)) => rsx! { {day.format("%a %-d %b").to_string()} " · {n} recall attempts" },
                    None => rsx! { kbd { "h" } kbd { "j" } kbd { "k" } kbd { "l" } " read a day" },
                }
            }
            div { class: "group", "Recall and elaboration" }
            div { class: "kv",
                span { class: "k", "Elaborated after a pass (7 days)" } span { {pct(t.elaboration_rate)} if !forms.is_empty() { span { class: "dim", "  {forms}" } } }
                span { class: "k", "Unaided passes (30 days)" } span { {pct(t.unaided_share)} }
                span { class: "k", "Chapter switches between questions" } span { {pct(t.interleave_mix)} }
                span { class: "k", "Confidence" } span { "{cal}" if t.confident_errors > 0 { span { class: "dim", "  {t.confident_errors} confident misses this week" } } }
                span { class: "k", "Minutes today" } span { "{t.minutes_today}" }
                if t.self_reported_passes > 0 {
                    span { class: "k", "Self-graded passes (30 days)" } span { "{t.self_reported_passes}" }
                }
            }
            div { class: "group", "Topics · {t.topics} in all" }
            div { class: "kv",
                span { class: "k", "Proven on spaced days" } span { "{t.mastered}" }
                span { class: "k", "Pass-days 0 · 1 · 2 · 3+" } span { "{t.pass_day_spread[0]} · {t.pass_day_spread[1]} · {t.pass_day_spread[2]} · {t.pass_day_spread[3]}" }
                span { class: "k", "Never asked" } span { "{t.new_cards}" }
                if t.overdue_week > 0 {
                    span { class: "k", "Overdue more than a week" } span { "{t.overdue_week}" }
                }
            }
            if !t.leeches.is_empty() {
                div { class: "group", "Missed four times or more: rewrite or split these" }
                for (key, item, n) in t.leeches.iter().take(8) {
                    div { class: "row", title: "{item}",
                        span { class: "t", {item.lines().next().unwrap_or("").to_string()} }
                        span { class: "w", "{key}" }
                        span { class: "w", "{n} misses" }
                    }
                }
            }
        }
    }
}

/// One line of Home: the row to continue with, a book, a section or a chapter.
#[derive(Clone, PartialEq)]
struct HomeRow {
    /// 0 continue, 1 book, 2 section, 3 chapter, 4 the heading over chapters in no book,
    /// 5 the heading over chapters in progress, 6 a chapter listed under it.
    kind: u8,
    /// Still being written: its topics are not asked yet.
    wip: bool,
    /// A book or section that is not finished: it is empty, or a chapter in it is still in progress.
    unfinished: bool,
    /// `c:<chapter>` or `s:<path>`: how a move names it. Empty for rows that cannot move.
    item: String,
    /// A book or section: its path. A chapter: what it sits under.
    path: String,
    slug: String,
    name: String,
    depth: usize,
    n: usize,
    proven: usize,
    due: usize,
    made: usize,
    badge: String,
    /// Confusions still open in this chapter.
    confused: usize,
}

/// A name being typed on Home.
#[derive(Clone, PartialEq)]
enum Ask {
    Book,
    Section(String),
    Chapter(String),
    RenameShelf(String),
    RenameChapter(String),
    Label(String),
}

#[derive(Clone, Copy)]
struct HomeUi {
    ask: Signal<Option<Ask>>,
    ask_text: Signal<String>,
    carry: Signal<Option<String>>,
    menu: Signal<Option<(f64, f64, Option<usize>)>>,
}

/// What the menu offers for a row: (label, key, action).
fn home_menu(row: Option<&HomeRow>) -> Vec<(&'static str, &'static str, &'static str)> {
    match row.map(|r| r.kind) {
        Some(0) => vec![
            ("Continue", "Enter", "open"),
            ("Edit", "e", "edit"),
            ("Quiz", "q", "quiz"),
            ("Move to…", "m", "move"),
            ("Rename", "r", "rename"),
            ("Add a label", "t", "label"),
            ("Delete", "d", "delete"),
            ("New book", "B", "book"),
        ],
        Some(1 | 2) => vec![
            ("New chapter here", "a", "chapter"),
            ("New section", "s", "section"),
            ("Quiz", "q", "quiz"),
            ("Rename", "r", "rename"),
            ("Move", "m", "move"),
            ("Delete", "d", "delete"),
            ("New book", "B", "book"),
        ],
        Some(3 | 6) => vec![
            // Opening a chapter is opening its topics, so there is no separate "Edit".
            ("Open", "Enter", "open"),
            ("Quiz", "q", "quiz"),
            ("Move to…", "m", "move"),
            ("Rename", "r", "rename"),
            ("Add a label", "t", "label"),
            ("Delete", "d", "delete"),
            ("New chapter here", "a", "chapter"),
        ],
        Some(_) => vec![("New chapter here", "a", "chapter"), ("New book", "B", "book")],
        None => vec![("New book", "B", "book"), ("Take back the last move", "u", "undo")],
    }
}

/// One action on Home, whether it came from a key, the menu or a click.
fn home_act(app: App, ui: HomeUi, what: &str, row: Option<&HomeRow>) {
    let HomeUi { mut ask, mut ask_text, mut carry, mut menu } = ui;
    menu.set(None);
    let kind = row.map_or(9, |r| r.kind);
    // The arrangement is held while history from a later version is on disk: said
    // before a name is asked for, not after it was typed.
    let arranges = matches!(what, "book" | "section" | "move" | "up" | "down" | "undo") || (matches!(what, "rename" | "delete") && matches!(kind, 1 | 2));
    if arranges && app.tree_refused() {
        return;
    }
    let mut name_it = move |a: Ask, text: &str| {
        ask.set(Some(a));
        ask_text.set(text.to_string());
        document::eval("window.forgeFocus('home-ask')");
    };
    match (what, row) {
        ("open", Some(r)) if kind == 0 => {
            let _ = r;
            session::go(app, session::resume(app));
        }
        ("open", Some(r)) if kind == 3 || kind == 6 => {
            let slug = r.slug.clone();
            // Opening a chapter shows its topics (the Mastery pane), not the study view.
            session::go(app, async move { session::open_from_home(app, &slug, true).await });
        }
        ("edit", Some(r)) if matches!(kind, 0 | 3 | 6) => {
            let slug = r.slug.clone();
            session::go(app, async move { session::open_from_home(app, &slug, true).await });
        }
        ("book", _) => name_it(Ask::Book, ""),
        ("section", Some(r)) if matches!(kind, 1..=3) && !r.path.is_empty() => name_it(Ask::Section(r.path.clone()), ""),
        ("section", _) => app.say("A section goes in a book: pick a book first, or B makes one"),
        ("chapter", r) => name_it(Ask::Chapter(r.filter(|r| matches!(r.kind, 1..=3)).map_or_default(|r| r.path.clone())), ""),
        ("rename", Some(r)) if kind == 1 || kind == 2 => name_it(Ask::RenameShelf(r.path.clone()), &r.name),
        // The chapter you were in, shown first, is that chapter: everything works on it there too.
        ("rename", Some(r)) if matches!(kind, 0 | 3 | 6) => name_it(Ask::RenameChapter(r.slug.clone()), &r.name),
        ("label", Some(r)) if matches!(kind, 0 | 3 | 6) => name_it(Ask::Label(r.slug.clone()), ""),
        ("label", Some(_)) => app.say("A label goes on a chapter · pick one, then t"),
        ("move", Some(r)) if matches!(kind, 0..=3 | 6) => {
            carry.set(Some(if kind == 0 || kind == 6 { format!("c:{}", r.slug) } else { r.item.clone() }));
            app.say(&format!("Moving {} · j k choose a book or section · Enter puts it there · Esc cancels", r.name));
        }
        ("delete", Some(r)) if matches!(kind, 0 | 3 | 6) => {
            // At once, and one key takes it back: no "are you sure?" to answer every time.
            let slug = r.slug.clone();
            session::go(app, async move { session::remove_chapter(app, &slug).await });
        }
        ("delete", Some(r)) if kind == 1 || kind == 2 => {
            let path = r.path.clone();
            session::go(app, async move { session::remove_shelf(app, &path).await });
        }
        ("quiz", Some(r)) if kind == 1 || kind == 2 => {
            let path = r.path.clone();
            session::go(app, async move { session::quiz(app, &path).await });
        }
        ("quiz", Some(r)) if matches!(kind, 0 | 3 | 6) => {
            let slug = r.slug.clone();
            session::go(app, async move {
                if session::open_chapter(app, &slug).await {
                    app.close_side();
                    session::run_command(app, "/drill".to_string(), false).await;
                }
            });
        }
        ("undo", _) => session::go(app, session::undo_tree(app)),
        ("up" | "down", Some(r)) if matches!(kind, 0..=3 | 6) => {
            let (item, by) = (if kind == 0 || kind == 6 { format!("c:{}", r.slug) } else { r.item.clone() }, if what == "up" { -1 } else { 1 });
            session::go(app, async move { session::nudge(app, &item, by).await });
        }
        ("cards", Some(r)) if matches!(kind, 0 | 3 | 6) => {
            let (mut filter, mut list, mut pick) = (app.cards_filter, app.cards_list, app.cards_pick);
            filter.set(r.name.clone());
            list.set(true);
            pick.set(None);
            app.focus(Pane::Cards);
        }
        // Never silent: a key that has nothing to act on says what it needs.
        ("delete" | "rename" | "label" | "move" | "quiz" | "open" | "edit" | "up" | "down" | "cards", _) => app.say("Pick a chapter, a book or a section first · j k move"),
        _ => {}
    }
}

/// Home: books, their sections and chapters as one tree, and the selected chapter's topics.
#[component]
fn HomeView() -> Element {
    let app = use_context::<App>();
    // On the full Home page the top pane is only the chapters list; the
    // per-chapter topics preview below is for the narrow side pane.
    let home = (app.home)();
    let _ = (app.version)();
    let mut sel = use_signal(|| None::<usize>);
    let mut filter = use_signal(String::new);
    let ui = HomeUi { ask: use_signal(|| None), ask_text: use_signal(String::new), carry: use_signal(|| None), menu: use_signal(|| None) };
    let HomeUi { mut ask, mut ask_text, mut carry, mut menu } = ui;
    let now = Utc::now();
    let rule = app.rule();
    let current = (app.chapter)();
    let titled = app.titled();
    let state = app.state.read();
    let needle = filter().to_lowercase();
    let written = |slug: &str| forge_core::mastery::parse(&std::fs::read_to_string(app.ws.peek().mastery(slug)).unwrap_or_default()).topics;
    let all_cards = cards::parse(&app.cards_text.read());
    let graph = forge_core::method::Graph::build(&state);
    // What is known about one chapter: (topics, proven, due, cards made, what it still needs).
    let stat = |slug: &str| {
        let topics: Vec<_> = state.live_cards().filter(|c| c.chapter == slug && c.kind == "drill").collect();
        let proven = topics.iter().filter(|c| c.spaced(rule)).count();
        let due = topics.iter().filter(|c| graph.is_due(&state, c, now)).count();
        let wip = state.wip.contains(slug);
        let n = if wip { written(slug).len() } else { topics.len() };
        let badge = if state.no_text.contains(slug) {
            "needs text".to_string()
        } else if wip && n == 0 {
            "needs topics".to_string()
        } else if wip {
            format!("in progress · {n} topics")
        } else {
            String::new()
        };
        let made = all_cards.iter().filter(|c| session::card_chapter(c) == Some(slug)).count();
        (n, proven, due, made, badge)
    };
    let confused = (app.confused)();
    let mut rows: Vec<HomeRow> = forge_core::tree::rows(&state, &titled)
        .into_iter()
        .map(|r| {
            use forge_core::tree::Kind;
            let (n, proven, due, made, badge) = if r.kind == Kind::Chapter { stat(&r.slug) } else { (0, 0, 0, 0, String::new()) };
            HomeRow {
                kind: match r.kind { Kind::Book => 1, Kind::Section => 2, Kind::Chapter => 3, Kind::Unfiled => 4 },
                item: if r.kind == Kind::Unfiled { String::new() } else { r.item() },
                wip: r.kind == Kind::Chapter && state.wip.contains(&r.slug),
                unfinished: false,
                path: r.path,
                name: r.name,
                depth: r.depth,
                confused: confused.get(&r.slug).copied().unwrap_or(0),
                slug: r.slug,
                n, proven, due, made, badge,
            }
        })
        .collect();
    // A book or section shows what is proven of everything finished inside it.
    for i in 0..rows.len() {
        if rows[i].kind == 1 || rows[i].kind == 2 {
            let (mut n, mut proven, mut due) = (0, 0, 0);
            for r in rows.iter().filter(|r| r.kind == 3 && r.badge.is_empty() && forge_core::tree::under(&r.path, &rows[i].path)) {
                n += r.n;
                proven += r.proven;
                due += r.due;
            }
            (rows[i].n, rows[i].proven, rows[i].due) = (n, proven, due);
            // In progress until every chapter in it is finished with /done; a new, empty one is in progress too.
            let mut inside = rows.iter().filter(|r| r.kind == 3 && forge_core::tree::under(&r.path, &rows[i].path)).map(|r| r.wip).peekable();
            rows[i].unfinished = inside.peek().is_none() || inside.any(|wip| wip);
        }
    }
    if !needle.is_empty() {
        let hit: Vec<bool> = rows.iter().map(|r| r.kind != 4 && (r.name.to_lowercase().contains(&needle) || (r.kind == 3 && r.path.to_lowercase().contains(&needle)))).collect();
        let keep: Vec<bool> = (0..rows.len())
            .map(|i| match rows[i].kind {
                3 => hit[i] || rows.iter().enumerate().any(|(j, s)| hit[j] && matches!(s.kind, 1 | 2) && forge_core::tree::under(&rows[i].path, &s.path)),
                1 | 2 => hit[i] || rows.iter().enumerate().any(|(j, c)| hit[j] && c.kind != 4 && forge_core::tree::under(&c.path, &rows[i].path)),
                _ => rows.iter().enumerate().any(|(j, c)| hit[j] && c.kind == 3 && c.path.is_empty()),
            })
            .collect();
        let mut at = 0;
        rows.retain(|_| {
            at += 1;
            keep[at - 1]
        });
    } else if let Some(c) = current.as_ref().filter(|c| titled.iter().any(|(s, _)| s == *c)) {
        // The chapter you were in, first: one Enter picks it up.
        let (n, proven, due, made, badge) = stat(c);
        rows.insert(0, HomeRow { kind: 0, unfinished: false, wip: state.wip.contains(c), item: String::new(), path: state.place_of(c).to_string(), slug: c.clone(), name: app.title(c), depth: 0, n, proven, due, made, badge, confused: confused.get(c).copied().unwrap_or(0) });
    }
    if needle.is_empty() {
        // Chapters still being written, together in one place near the top: each is also where it belongs in its book.
        let mut writing: Vec<HomeRow> = rows.iter().filter(|r| r.kind == 3 && r.wip).cloned().map(|r| HomeRow { kind: 6, item: String::new(), depth: 1, ..r }).collect();
        if !writing.is_empty() {
            let at = usize::from(rows.first().is_some_and(|r| r.kind == 0));
            let head = HomeRow { kind: 5, unfinished: false, wip: false, item: String::new(), path: String::new(), slug: String::new(), name: "In progress".to_string(), depth: 0, n: writing.len(), proven: 0, due: 0, made: 0, badge: String::new(), confused: 0 };
            writing.insert(0, head);
            rows.splice(at..at, writing);
        }
    }
    let count = rows.iter().filter(|r| r.kind == 3).count();
    // A filter lands on its first chapter, so Enter opens what was searched for.
    let first = if needle.is_empty() { 0 } else { rows.iter().position(|r| r.kind == 3).unwrap_or(0) };
    let at = sel().unwrap_or(first).min(rows.len().saturating_sub(1));
    let picked = rows.get(at).cloned();
    let chapter_picked = picked.filter(|r| matches!(r.kind, 0 | 3 | 6));
    let mut topics: Vec<(u32, String, Mastery)> = chapter_picked.as_ref().map_or_default(|r| {
        if state.wip.contains(&r.slug) {
            return written(&r.slug).iter().enumerate().map(|(i, t)| (i as u32, t.text.lines().next().unwrap_or("").to_string(), Mastery::New)).collect();
        }
        state.live_cards().filter(|c| c.chapter == r.slug && c.kind == "drill")
            .map(|c| (c.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0), c.item.lines().next().unwrap_or("").to_string(), c.mastery(rule)))
            .collect()
    });
    topics.sort_by_key(|t| t.0);
    let picked_wip = chapter_picked.as_ref().is_some_and(|r| state.wip.contains(&r.slug));
    drop(state);
    let total = rows.len();
    let carried = carry().and_then(|item| rows.iter().find(|r| r.item == item).map(|r| r.name.clone()));
    let asking = ask();
    let ask_label = match &asking {
        Some(Ask::Book) => "New book".to_string(),
        Some(Ask::Section(p)) => format!("New section in {}", p.replace("::", " › ")),
        Some(Ask::Chapter(p)) if p.is_empty() => "New chapter".to_string(),
        Some(Ask::Chapter(p)) => format!("New chapter in {}", p.replace("::", " › ")),
        Some(Ask::Label(_)) => "Labels to add (commas between; -name takes one off)".to_string(),
        Some(_) => "Rename to".to_string(),
        None => String::new(),
    };
    let menu_now = menu().map(|(x, y, i)| (x, y, i.and_then(|i| rows.get(i).cloned())));
    let rows_for_keys = rows.clone();
    rsx! {
        div { id: "side-home", class: "pane-body pad side-body", tabindex: "0",
            onclick: move |_| menu.set(None),
            oncontextmenu: move |e: MouseEvent| {
                e.prevent_default();
                let c = e.client_coordinates();
                menu.set(Some((c.x, c.y, None)));
            },
            onkeydown: move |e: KeyboardEvent| {
                let row = rows_for_keys.get(at);
                // With nothing in the list there is nowhere to go: the range must never be empty.
                let mut step = |d: i32| { sel.set(Some((at as i32 + d).clamp(0, (total as i32 - 1).max(0)) as usize)); document::eval("window.forgeReveal && window.forgeReveal()"); };
                let moving = carry.peek().clone();
                match e.key() {
                    Key::Escape => {
                        if moving.is_some() { app.say("Move cancelled"); }
                        carry.set(None);
                        menu.set(None);
                    }
                    Key::Enter => match (moving, row) {
                        (Some(item), Some(r)) => {
                            carry.set(None);
                            if matches!(r.kind, 1..=3) {
                                let to = r.path.clone();
                                session::go(app, async move { session::move_to(app, &item, &to, None).await });
                            } else {
                                app.say("Put it on a book or a section");
                            }
                        }
                        _ => home_act(app, ui, "open", row),
                    },
                    Key::Character(c) if e.modifiers().alt() => match c.as_str() {
                        "j" => { e.prevent_default(); home_act(app, ui, "down", row); step(1); }
                        "k" => { e.prevent_default(); home_act(app, ui, "up", row); step(-1); }
                        _ => {}
                    },
                    Key::Character(c) => match c.as_str() {
                        "j" => step(1),
                        "k" => step(-1),
                        "/" => { e.prevent_default(); document::eval("window.forgeFocus('home-filter')"); }
                        _ if moving.is_some() => {}
                        "l" => home_act(app, ui, "open", row),
                        "e" => home_act(app, ui, "edit", row),
                        "a" | "n" => { e.prevent_default(); home_act(app, ui, "chapter", row) }
                        "s" => { e.prevent_default(); home_act(app, ui, "section", row) }
                        "B" => { e.prevent_default(); home_act(app, ui, "book", row) }
                        "r" => { e.prevent_default(); home_act(app, ui, "rename", row) }
                        "t" => { e.prevent_default(); home_act(app, ui, "label", row) }
                        "m" => home_act(app, ui, "move", row),
                        "d" => home_act(app, ui, "delete", row),
                        "q" => home_act(app, ui, "quiz", row),
                        "u" => home_act(app, ui, "undo", row),
                        "c" => home_act(app, ui, "cards", row),
                        _ => {}
                    },
                    Key::ArrowDown => step(1),
                    Key::ArrowUp => step(-1),
                    _ => {}
                }
            },
            div { class: "seg",
                span { class: "dim", if count == 1 { "1 chapter" } else { "{count} chapters" } }
                input { id: "home-filter", placeholder: "/ filter", value: "{filter}",
                    oninput: move |e| { filter.set(e.value()); sel.set(None); },
                    onkeydown: move |e: KeyboardEvent| {
                        e.stop_propagation();
                        if matches!(e.key(), Key::Enter | Key::Escape) { document::eval("window.forgeFocus('side-home')"); }
                    },
                }
            }
            if let Some(what) = asking {
                div { class: "home-ask",
                    span { class: "dim", "{ask_label}" }
                    input { id: "home-ask", value: "{ask_text}", spellcheck: "false",
                        oninput: move |e| ask_text.set(e.value()),
                        onclick: move |e| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            e.stop_propagation();
                            match e.key() {
                                Key::Enter => {
                                    let (what, text) = (what.clone(), ask_text.peek().trim().to_string());
                                    ask.set(None);
                                    document::eval("window.forgeFocus('side-home')");
                                    if text.is_empty() {
                                        return;
                                    }
                                    session::go(app, async move {
                                        match what {
                                            Ask::Book => session::new_shelf(app, "", &text).await,
                                            Ask::Section(p) => session::new_shelf(app, &p, &text).await,
                                            Ask::Chapter(p) => session::new_chapter(app, &text, Some(&p)).await,
                                            Ask::RenameShelf(p) => session::rename_shelf(app, &p, &text).await,
                                            Ask::RenameChapter(c) => session::rename_chapter(app, &c, &text).await,
                                            Ask::Label(c) => session::label_chapter(app, &c, &text).await,
                                        }
                                    });
                                }
                                Key::Escape => {
                                    ask.set(None);
                                    document::eval("window.forgeFocus('side-home')");
                                }
                                _ => {}
                            }
                        },
                    }
                    span { class: "dim", kbd { "Enter" } " keeps · " kbd { "Esc" } " cancels" }
                }
            }
            if rows.is_empty() {
                div { class: "empty",
                    if needle.is_empty() {
                        p { b { "No chapters yet." } }
                        p { kbd { "B" } " makes a book, " kbd { "a" } " starts a chapter. Right-click does the same." }
                    } else {
                        p { "Nothing matches." }
                    }
                }
            }
            div { class: if carried.is_some() { "home-list carrying" } else { "home-list" },
                for (i, row) in rows.iter().enumerate() {
                    div {
                        key: "{row.kind}:{row.item}:{row.slug}",
                        class: match (row.kind, i == at) {
                            (0, true) => "row sel continue", (0, false) => "row continue",
                            (1, true) => "row sel shelf book", (1, false) => "row shelf book",
                            (2, true) => "row sel shelf", (2, false) => "row shelf",
                            (4, true) => "row sel shelf loose", (4, false) => "row shelf loose",
                            (5, true) => "row sel shelf loose wip-sec", (5, false) => "row shelf loose wip-sec",
                            (6, true) => "row sel leaf wip-sec", (6, false) => "row leaf wip-sec",
                            (_, true) => "row sel leaf", (_, false) => "row leaf",
                        },
                        "data-item": if row.kind == 0 { "" } else { "{row.item}" },
                        "data-kind": match row.kind { 1 | 2 => "shelf", 3 => "chapter", _ => "" },
                        style: "padding-left: {8 + row.depth * 14}px",
                        onclick: { let row = row.clone(); move |_| {
                            menu.set(None);
                            sel.set(Some(i));
                            // One click opens a chapter (or the Continue row); a book or section just gets selected.
                            if carry.peek().is_none() && matches!(row.kind, 0 | 3 | 6) {
                                home_act(app, ui, "open", Some(&row));
                            }
                        } },
                        oncontextmenu: move |e: MouseEvent| {
                            e.prevent_default();
                            e.stop_propagation();
                            let c = e.client_coordinates();
                            sel.set(Some(i));
                            menu.set(Some((c.x, c.y, Some(i))));
                            document::eval("window.forgeFocus('side-home')");
                        },
                        if row.kind == 0 { span { class: "w", "Continue" } }
                        if row.wip { span { class: "emblem", title: "Work in progress: its topics are not asked yet", "WIP" } }
                        if row.unfinished { span { class: "emblem", title: "In progress: it has no chapters yet, or one in it is not finished with /done", "WIP" } }
                        if row.confused > 0 { span { class: "confused", title: "Confusions you wrote down that are still open (Alt+8)", if row.confused == 1 { "1 CONFUSION" } else { "{row.confused} CONFUSIONS" } } }
                        span { class: "t", "{row.name}" }
                        if row.kind == 5 { span { class: "w", "{row.n}" } }
                        if row.kind == 3 && Some(&row.slug) == current.as_ref() { span { class: "w", "open" } }
                        if !row.badge.is_empty() {
                            span { class: "w wip", "{row.badge}" }
                        } else if matches!(row.kind, 0 | 3 | 6) {
                            if row.made > 0 { span { class: "w", if row.made == 1 { "1 card" } else { "{row.made} cards" } } }
                            if row.due > 0 { span { class: "w", "{row.due} due" } }
                            span { class: "w", "{row.proven}/{row.n}" }
                            span { class: "meter", i { width: "{(row.proven * 100).checked_div(row.n).unwrap_or(0)}%" } }
                        } else if row.n > 0 && row.kind != 5 {
                            if row.due > 0 { span { class: "w", "{row.due} due" } }
                            span { class: "w", "{row.proven}/{row.n}" }
                        }
                    }
                }
            }
            if let Some((x, y, row)) = menu_now {
                div { class: "menu", style: "left: {x}px; top: {y}px",
                    for (label, key, what) in home_menu(row.as_ref()) {
                        div { class: "item",
                            onclick: { let row = row.clone(); move |e: MouseEvent| { e.stop_propagation(); home_act(app, ui, what, row.as_ref()); if !matches!(what, "book" | "section" | "chapter" | "rename") { document::eval("window.forgeFocus('side-home')"); } } },
                            span { class: "t", "{label}" }
                            kbd { "{key}" }
                        }
                    }
                }
            }
            if let (false, Some(r)) = (home, &chapter_picked) {
                div { class: "group", "{r.name} · {r.n} topics" }
                for (id, text, m) in topics.iter() {
                    div { key: "{id}", class: "row",
                        if !picked_wip {
                            span { class: "state {mastery_word(*m)}", {mastery_word(*m)} }
                        }
                        span { class: "t", "{text}" }
                    }
                }
            }
            div { class: "hints",
                if let Some(name) = &carried {
                    span { "Moving {name}: " kbd { "j" } kbd { "k" } " choose a book or section" }
                    span { kbd { "Enter" } " puts it there" }
                    span { kbd { "Esc" } " cancels" }
                } else {
                    span { kbd { "j" } kbd { "k" } " move" }
                    span { kbd { "Enter" } " open" }
                    span { kbd { "e" } " edit" }
                    span { kbd { "a" } " chapter" }
                    span { kbd { "s" } " section" }
                    span { kbd { "B" } " book" }
                    span { kbd { "q" } " quiz" }
                    span { kbd { "m" } " move" }
                    span { kbd { "r" } " rename" }
                    span { kbd { "d" } " delete" }
                    span { kbd { "u" } " take back" }
                    span { kbd { "c" } " its cards" }
                    span { kbd { "/" } " filter" }
                    span { "right-click or drag works too" }
                }
            }
        }
    }
}

#[component]
fn SidePane(pane: Pane) -> Element {
    let app = use_context::<App>();
    let n = match pane {
        Pane::Excerpt => 4,
        Pane::Cards => 5,
        Pane::Goals => 6,
        Pane::Home => 0,
        Pane::Confusions => 8,
        Pane::Vimrc => u8::MAX,
        Pane::Todo => 9,
        _ => 7,
    };
    let right = match pane {
        Pane::Cards if (app.cards_list)() => "your cards".to_string(),
        Pane::Cards => {
            let d = cards::lint(&app.cards_text.read());
            let e = d.iter().filter(|x| x.severity == cards::Severity::Error).count();
            let w = d.iter().filter(|x| x.severity == cards::Severity::Warning).count();
            if e + w == 0 { "lint clean".to_string() } else { format!("E{e} W{w}") }
        }
        Pane::Excerpt if (app.layout)() == Layout::Mastery => "what your topics are checked against · /mastery shows the topics".to_string(),
        Pane::Excerpt if (app.excerpt_edit)() => "editing · :w saves · /excerpt shows it".to_string(),
        Pane::Excerpt => "e edits".to_string(),
        Pane::Vimrc => ":w applies to every editor".to_string(),
        Pane::Todo => {
            let (open, done) = forge_core::todo::counts(&app.todo_text.read());
            format!("{open} open · {done} done · Enter ticks · :w saves")
        }
        Pane::Confusions => {
            let (open, parked, settled) = forge_core::confusions::counts(&app.confusions_text.read());
            format!("{open} open · {parked} parked · {settled} settled · Enter moves one on · :w saves")
        }
        _ => String::new(),
    };
    let title = pane.name().to_string();
    rsx! {
        PaneBox { pane, n, title, right,
            match pane {
                Pane::Excerpt => rsx! { ExcerptView {} },
                Pane::Cards => rsx! { CardsView {} },
                Pane::Goals => rsx! { GoalsView {} },
                Pane::Home => rsx! { HomeView {} },
                Pane::Vimrc => rsx! { VimrcView {} },
                Pane::Todo => rsx! { TodoView {} },
                Pane::Confusions => rsx! { ConfusionsView {} },
                _ => rsx! { TodayView {} },
            }
        }
    }
}

#[component]
fn StatusLine() -> Element {
    let app = use_context::<App>();
    let focus = (app.focus)();
    let editing_excerpt = focus == Pane::Excerpt && (app.excerpt_edit)();
    let mode = if editing_excerpt || matches!(focus, Pane::Mastery | Pane::Answer | Pane::Cards | Pane::Vimrc | Pane::Todo | Pane::Confusions) {
        match (app.mode)().as_str() {
            "insert" => "INSERT".to_string(),
            "visual" => "VISUAL".to_string(),
            "replace" => "REPLACE".to_string(),
            "cmdline_normal" | "cmdline_insert" | "cmdline_replace" => "COMMAND".to_string(),
            "operator" => "PENDING".to_string(),
            _ => "NORMAL".to_string(),
        }
    } else {
        focus.name().to_uppercase()
    };
    let tutor = match &*app.phase.read() {
        Phase::Busy => "tutor thinking",
        Phase::Awaiting(_) | Phase::Dumping { .. } => "question open",
        Phase::Confidence(..) | Phase::DumpPredict { .. } => "how sure?",
        Phase::Grading(_) => "grade it",
        Phase::Elaborating(_) => "follow-up open",
        _ => "idle",
    };
    let (due, done) = app.today_done();
    let sync = (app.sync_state)();
    let chapter = (app.chapter)().map_or_else(|| "no chapter".to_string(), |c| app.title(&c));
    rsx! {
        footer { class: "status",
            span { class: "mode", "{mode}" }
            span { "{chapter}" }
            span { class: "msg", "{app.message}" }
            span { "{tutor}" }
            span { "due {due} · done {done}" }
            span { class: if sync == "sync failed" { "bad" }, "{sync}" }
            if (app.zoom)() { span { "ZOOM" } }
        }
    }
}

#[component]
fn Palette() -> Element {
    let app = use_context::<App>();
    let mut query = use_signal(String::new);
    let mut sel = use_signal(|| 0usize);
    let mut palette = app.palette;
    let q = query().to_lowercase();
    let items: Vec<(String, String, String)> = COMMANDS
        .iter()
        .map(|(n, a, w)| (n.to_string(), a.to_string(), w.to_string()))
        .chain(app.chapters().into_iter().map(|c| (format!("/open {c}"), String::new(), app.title(&c))))
        .filter(|(n, _, w)| q.split_whitespace().all(|part| n.contains(part) || w.to_lowercase().contains(part)))
        .take(10)
        .collect();
    let at = sel().min(items.len().saturating_sub(1));
    let pick = items.get(at).cloned();
    let mut close = move || {
        palette.set(false);
        app.focus(*app.focus.peek());
    };
    rsx! {
        div { class: "scrim", onclick: move |_| close() }
        div { class: "palette", role: "dialog", aria_label: "Command palette",
            input {
                id: "palette-input",
                placeholder: "Run a command",
                value: "{query}",
                onmounted: move |_| {
                    document::eval("window.forgeFocus('palette-input')");
                },
                oninput: move |e| {
                    query.set(e.value());
                    sel.set(0);
                },
                onkeydown: move |e: KeyboardEvent| match e.key() {
                    Key::Escape => close(),
                    Key::ArrowDown => {
                        e.prevent_default();
                        sel.set(at + 1);
                    }
                    Key::ArrowUp => {
                        e.prevent_default();
                        sel.set(at.saturating_sub(1));
                    }
                    Key::Enter => {
                        palette.set(false);
                        if let Some((name, args, _)) = pick.clone() {
                            if args.starts_with('<') {
                                // Needs an argument: finish it in the prompt.
                                let mut input = app.input;
                                input.set(format!("{name} "));
                                app.focus(Pane::Tutor);
                            } else {
                                session::run(app, name);
                            }
                        }
                    }
                    _ => {}
                },
            }
            for (i, (name, args, what)) in items.iter().enumerate() {
                div { key: "{name}", class: if i == at { "item sel" } else { "item" },
                    span { class: "cmd", "{name} {args}" }
                    span { class: "what", "{what}" }
                }
            }
        }
    }
}

#[component]
pub fn Shell() -> Element {
    let app = use_context::<App>();
    let side = (app.side)();
    // Whatever closed a side pane, the keyboard does not stay behind in it.
    use_effect(move || {
        let _ = ((app.focus)(), (app.side)(), (app.layout)(), (app.excerpt_edit)());
        app.mend_focus();
    });
    let cfg = app.cfg.read().clone();
    let home = (app.home)();
    let mastery = (app.layout)() == Layout::Mastery;
    // Editing shows one half of the chapter above the tutor: the topics, or (`texting`) its text.
    let texting = mastery && side == Some(Pane::Excerpt) && (app.excerpt_edit)();
    // The Home page is its own layout, so it does not take the mastery grid.
    let class = if home {
        format!("app home {}", if (app.zoom)() { "zoom" } else { "" })
    } else {
        format!("app {} {} {}", if (app.zoom)() { "zoom" } else { "" }, if mastery { "mastery" } else { "" }, if texting { "texting" } else { "" })
    };
    let cols = if side.is_some() && !home { "cols three" } else { "cols" };
    let [left, side_w, tutor] = (app.sizes)();
    // With a side pane open the left column gives up a third of its width.
    let left = if side.is_some() && !mastery { left * 0.67 } else { left };
    // The fonts travel inside the executable, so the app looks the same everywhere.
    let fonts = use_hook(|| {
        use base64::Engine;
        let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        format!(
            "@font-face {{ font-family: 'Forge Sans'; src: url(data:font/ttf;base64,{}); font-weight: 100 900; }}\n@font-face {{ font-family: 'Forge Mono'; src: url(data:font/ttf;base64,{}); font-weight: 100 800; }}",
            b64(include_bytes!("../assets/fonts/Inter.ttf")),
            b64(include_bytes!("../assets/fonts/JetBrainsMono.ttf"))
        )
    });
    let _ = today_tick();
    rsx! {
        document::Style { {fonts} }
        div { class: "{class}", "data-theme": "{cfg.theme}", "data-motion": if cfg.reduce_motion { "off" } else { "on" },
            style: "--w-left: {left:.2}%; --w-side: {side_w:.2}%; --h-tutor: {tutor:.2}%;",
                // One tree in every view, so the editors and the prompt keep what they hold:
                // the Home page shows the chapters in place of the working panes, which stay
                // alive out of sight.
                div { class: "{cols}",
                    div { class: "col left", LeftPane {} div { class: "divider v", "data-size": "0" } }
                    div { class: "col right",
                        if home {
                            PaneBox { pane: Pane::Home, n: 0, title: "Chapters".to_string(), right: String::new(), class: "home-page", HomeView {} }
                        }
                        AnswerPane {}
                        div { class: "divider h", "data-size": "2" }
                        TutorDock {}
                    }
                    if let (false, Some(pane)) = (home, side) {
                        div { class: "col side", div { class: "divider v start", "data-size": "1" } SidePane { key: "{pane:?}", pane } }
                    }
                }
            if (app.leader)() {
                WhichKey {}
            }
            StatusLine {}
            div { class: "build-stamp", title: "version and build of this copy", "{BUILD}" }
            if (app.palette)() {
                Palette {}
            }
        }
    }
}

/// The leader's keys, in named groups, above the status line.
#[component]
fn WhichKey() -> Element {
    rsx! {
        div { class: "whichkey", role: "menu",
            for (group, keys) in session::LEADER.iter() {
                div { class: "wk-group",
                    div { class: "wk-name", "{group}" }
                    for (key, what, _) in keys.iter() {
                        div { class: "wk-item", kbd { "{key}" } span { "{what}" } }
                    }
                }
            }
        }
    }
}

/// Re-render once a minute so "due" counts and relative dates stay true.
fn today_tick() -> u32 {
    let mut tick = use_signal(|| 0u32);
    use_hook(move || {
        spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                tick += 1;
            }
        });
    });
    let _ = Utc::now().day();
    tick()
}
