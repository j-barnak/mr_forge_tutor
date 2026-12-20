//! The window: three columns of flush panes, a status line and a palette.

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
                span { class: "n", "{n}" }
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
                let written = std::fs::read_to_string(app.ws.peek().mastery(c)).map(|t| forge_core::mastery::parse(&t).topics.len()).unwrap_or(0);
                let then = match app.needs(c) {
                    Some(half) => half.to_string(),
                    None => "Alt+f finishes".to_string(),
                };
                (format!("Topics · {}", app.title(c)), format!("work in progress · {written} topics · {then}"))
            } else if state.no_text.contains(c) {
                (format!("Topics · {}", app.title(c)), "needs text · not asked until it is added".to_string())
            } else {
                (format!("Topics · {}", app.title(c)), format!("{proven} of {} proven", topics.len()))
            }
        }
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
                        match app.sync_mastery(&chapter) {
                            Some(summary) => app.say(&summary),
                            // A plain confirmation never replaces what a command just reported.
                            None if !app.message.peek().is_empty() && !app.message.peek().starts_with("Saved") => {}
                            None if app.is_wip(&chapter) => app.say("Saved · work in progress"),
                            None => app.say("Saved"),
                        }
                    },
                    on_recovered: move |_| app.note("Unsaved topics from last time were brought back. `:w` keeps them, `u` undoes."),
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
                    match problem {
                        Some(p) => editor_problem(app, &format!("Your Vim settings have a mistake, so the editors run on the built-in defaults plus whatever loaded before it.\n\n`{}`", p.lines().last().unwrap_or(&p).trim())),
                        None => app.say("Vim settings applied to every editor"),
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

fn topic_title(app: App, key: &str) -> String {
    app.title(forge_core::state::split_key(key).0)
}

#[component]
fn AnswerPane() -> Element {
    let app = use_context::<App>();
    let phase = app.phase.read().clone();
    // The question sits above the editor; the editor holds only what you write.
    let (label, question) = match &phase {
        Phase::Awaiting(q) | Phase::Confidence(q, ..) => (format!("{} · {}{}", topic_title(app, &q.key), q.mode, if q.aided { " · aided" } else { "" }), q.text.clone()),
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
                span { "How sure are you?" }
                for (k, word) in [("1", "guess"), ("2", "unsure"), ("3", "fairly sure"), ("4", "certain")] {
                    button { onclick: key(k), span { class: "k", "{k}" } "{word}" }
                }
                span { "Enter skips" }
            }
        },
        Phase::Grading(p) => {
            // What each grade does to the schedule, so the choice is informed.
            let next = app.state.read().cards.get(&p.q.key).map(|c| app.sched().preview(c, Utc::now())).unwrap_or_default();
            rsx! {
                div { class: "bar grades",
                    for (i, (k, g, word)) in [("1", Grade::Fail, "Fail"), ("2", Grade::Partial, "Partial"), ("3", Grade::Pass, "Pass"), ("4", Grade::Easy, "Easy")].into_iter().enumerate() {
                        button { class: if p.suggested == Some(g) { "grade suggested {g.label()}" } else { "grade {g.label()}" }, onclick: key(k),
                            span { class: "top", span { class: "k", "{k}" } "{word}" }
                            span { class: "next", "{next[i]}" }
                        }
                    }
                    match p.suggested {
                        Some(g) => rsx! { span { "Tutor suggests {g.label()} · Enter accepts" } },
                        None => rsx! { span { "Your call" } },
                    }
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
    let feed = app.feed.read().clone();
    let masked = *app.phase.read() == Phase::AwaitKey;
    let text = input();
    let rows = text.lines().count().max(1).min(8) + text.ends_with('\n') as usize;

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
        session::complete(app, cycling.as_ref().map(|c| c.0.as_str()).unwrap_or(&text))
    };
    let chosen = cycling.as_ref().map(|c| c.1);
    // Seven rows around the chosen one.
    let from = chosen.map_or(0, |i| i.saturating_sub(6));
    let matches: Vec<(usize, &(String, String, String))> = offers.iter().enumerate().skip(from).take(7).collect();
    let offers_tab = offers.clone();

    let mut send = move || {
        let text = input.peek().clone();
        input.set(String::new());
        if !text.trim().is_empty() && *app.phase.peek() != Phase::AwaitKey {
            history.write().push(text.clone());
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
            Key::Escape => session::stop(app),
            Key::Character(c) if empty && choice && matches!(c.as_str(), "1" | "2" | "3" | "4") => {
                e.prevent_default();
                session::run_quiet(app, c);
            }
            Key::Tab => {
                e.prevent_default();
                let n = offers_tab.len();
                if n == 0 {
                    return;
                }
                let back = e.modifiers().contains(Modifiers::SHIFT);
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
            Key::ArrowUp if empty => {
                if let Some(last) = history.peek().last() {
                    input.set(last.clone());
                }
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
                    if offers.len() > 1 { div { class: "tabhint", span { class: "what", "Tab next · Shift+Tab back · {offers.len()} matches" } } }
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
    let text = chapter.as_ref().map(|c| std::fs::read_to_string(app.ws.peek().excerpt(c)).unwrap_or_default()).unwrap_or_default();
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
                            let last = app.history().list(&crate::app::text_name(&slug)).first().and_then(|v| std::fs::read_to_string(&v.path).ok());
                            if let (Some(text), Some(c)) = (last, app.ed_excerpt.peek().clone()) {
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
                on_recovered: move |_| app.note("Unsaved excerpt text from last time was brought back. `:w` keeps it, `u` undoes."),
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
    let current = if list { order.get(at).copied() } else { all.iter().position(|c| line < c.end_line).or(all.len().checked_sub(1)) };
    let shown = suggestion.as_ref().map(|s| s.card).or(current).and_then(|i| all.get(i).cloned());
    let count = |state: CardState| all.iter().filter(|c| c.state() == state && !(c.front.trim().is_empty() && c.back.trim().is_empty())).count();
    let (to_vet, ready) = (count(CardState::ToVet), count(CardState::Vetted));
    let open_title = app.chapter.read().as_ref().map(|c| app.title(c)).unwrap_or_default();

    // Whether Anki is there, asked while the pane is open.
    use_future(move || async move {
        loop {
            let up = forge_core::anki::Anki::new(&app.cfg.peek().anki_url).available().await;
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
        if let (Some(c), Some(card)) = (app.ed_cards.peek().clone(), card.and_then(|i| all.get(i).cloned())) {
            spawn(async move {
                let _ = c.command(&format!("normal! {}Gzz", card.front_line + 2)).await;
            });
        }
    };
    let rows: Vec<(usize, usize, cards::Card, CardState, Option<(String, usize)>)> = order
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
                        if let Some(&i) = order.get((at as i32 + d).clamp(0, order.len() as i32 - 1).max(0) as usize) {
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
                                let here = app.chapter.peek().as_ref().map(|c| app.title(c)).unwrap_or_default();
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
                            div { class: "face",
                                div { class: "label", "FRONT" }
                                div { class: "md", dangerous_inner_html: "{cards::render(&card.front)}" }
                            }
                            div { class: "face",
                                div { class: "label", "BACK" }
                                div { class: "md", dangerous_inner_html: "{cards::render(&card.back)}" }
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
            id: g.id.clone(),
            kind: 0,
            title: s.title.clone(),
            sub: s.outcome.clone(),
            mastered: s.mastered,
            when: s.mastered_on.map(|d| d.to_string()).unwrap_or_default(),
            cards: s.cards,
        });
    }
    for s in goals::outcome_statuses(&state, &sched, rule, now) {
        let GoalKind::Outcome { chapter } = &s.kind else { continue };
        let tags = state.cards.get(&s.id).map(|c| c.tags.join(" ")).unwrap_or_default();
        rows.push(Row {
            search: format!("{} {chapter} {tags}", s.title).to_lowercase(),
            cmd: String::new(),
            id: s.id.clone(),
            kind: 1,
            title: s.title.lines().next().unwrap_or("").to_string(),
            sub: chapter.clone(),
            mastered: s.mastered,
            when: s.mastered_on.map(|d| d.to_string()).unwrap_or_default(),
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
    match due {
        None => "never asked".to_string(),
        Some(d) => match (local_date(d) - local_date(now)).num_days() {
            n if n < 0 => format!("overdue {} d", -n),
            0 => "due today".to_string(),
            n => format!("in {n} d"),
        },
    }
}

fn mastery_word(m: Mastery) -> &'static str {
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
                        key: r.id.clone(),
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
    v.map_or("—".to_string(), |p| format!("{:.0}%", p * 100.0))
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
        e.1 += (d.overdue_days > 0) as usize;
    }
    let mut chapters: Vec<(String, (usize, usize))> = by_chapter.into_iter().collect();
    chapters.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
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
                cell.set(Some((at + step).clamp(0, days as i32 - 1) as usize));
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

/// Home: every chapter with its progress, and the selected chapter's topics.
#[component]
fn HomeView() -> Element {
    let app = use_context::<App>();
    let _ = (app.version)();
    let mut sel = use_signal(|| None::<usize>);
    let mut filter = use_signal(String::new);
    let now = Utc::now();
    let rule = app.rule();
    let current = (app.chapter)();
    let state = app.state.read();
    let needle = filter().to_lowercase();
    // (slug, title, topics, proven, due). Work in progress comes first, so picking it up is one
    // Enter; the rest is a tree by tag (OS, then OSTEP, then the chapters).
    let doc_of = |slug: &str| forge_core::mastery::parse(&std::fs::read_to_string(app.ws.peek().mastery(slug)).unwrap_or_default());
    let written = |slug: &str| doc_of(slug).topics;
    let paths: std::collections::BTreeMap<String, Vec<String>> =
        app.ws.read().chapters().into_iter().map(|slug| { let path = forge_core::mastery::chapter_path(&doc_of(&slug)); (slug, path) }).collect();
    let mut rows: Vec<(String, String, usize, usize, usize)> = app.ws.read().chapters().into_iter()
        .map(|slug| {
            let topics: Vec<_> = state.live_cards().filter(|c| c.chapter == slug && c.kind == "drill").collect();
            let proven = topics.iter().filter(|c| c.spaced(rule)).count();
            let due = topics.iter().filter(|c| c.is_due(now)).count();
            let n = if state.wip.contains(&slug) { written(&slug).len() } else { topics.len() };
            (app.title(&slug), slug, n, proven, due)
        })
        .filter(|(title, slug, ..)| needle.is_empty() || title.to_lowercase().contains(&needle) || paths[slug].join("::").to_lowercase().contains(&needle))
        .map(|(title, slug, n, p, d)| (slug, title, n, p, d))
        .collect();
    let no_text = state.no_text.clone();
    // A chapter missing a half is unfinished, and listed with the work in progress at the top.
    let wip: std::collections::BTreeSet<String> = state.wip.union(&state.no_text).cloned().collect();
    let place = |slug: &str| paths.get(slug).cloned().unwrap_or_default();
    rows.sort_by_key(|r| {
        let path = place(&r.0);
        // Untagged chapters go last.
        (!wip.contains(&r.0), path.is_empty(), path.iter().map(|p| p.to_lowercase()).collect::<Vec<_>>(), r.1.to_lowercase())
    });
    // Headings shown above a row: (text, level, proven, topics).
    let mut heads: Vec<Vec<(String, u8, usize, usize)>> = Vec::new();
    let mut before: Option<(bool, Vec<String>)> = None;
    for (slug, ..) in &rows {
        let (is_wip, path) = (wip.contains(slug), place(slug));
        let mut mine = Vec::new();
        let total = |keep: &dyn Fn(&str) -> bool| rows.iter().filter(|r| keep(&r.0)).fold((0, 0), |a, r| (a.0 + r.3, a.1 + r.2));
        if is_wip {
            if before.as_ref().is_none_or(|b| !b.0) {
                mine.push(("In progress".to_string(), 0, 0, 0));
            }
        } else {
            let top = path.first().cloned().unwrap_or_else(|| "Untagged".to_string());
            let prev = before.as_ref().filter(|b| !b.0).map(|b| b.1.clone());
            if prev.as_ref().is_none_or(|p| p.first().map(|s| s.to_lowercase()) != path.first().map(|s| s.to_lowercase())) {
                let (p, n) = total(&|s| !wip.contains(s) && place(s).first().map(|x| x.to_lowercase()) == path.first().map(|x| x.to_lowercase()));
                mine.push((top, 0, p, n));
            }
            if path.len() > 1 && prev.as_ref().is_none_or(|p| p.iter().map(|s| s.to_lowercase()).ne(path.iter().map(|s| s.to_lowercase()))) {
                let (p, n) = total(&|s| !wip.contains(s) && place(s).iter().map(|x| x.to_lowercase()).eq(path.iter().map(|x| x.to_lowercase())));
                mine.push((path[1..].join(" › "), 1, p, n));
            }
        }
        before = Some((is_wip, path));
        heads.push(mine);
    }
    let at = sel().unwrap_or_else(|| rows.iter().position(|r| Some(&r.0) == current.as_ref()).unwrap_or(0)).min(rows.len().saturating_sub(1));
    let picked = rows.get(at).cloned();
    let mut topics: Vec<(u32, String, Mastery)> = picked.as_ref().map(|(slug, ..)| {
        if state.wip.contains(slug) {
            return written(slug).iter().enumerate().map(|(i, t)| (i as u32, t.text.lines().next().unwrap_or("").to_string(), Mastery::New)).collect();
        }
        state.live_cards().filter(|c| &c.chapter == slug && c.kind == "drill")
            .map(|c| (c.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0), c.item.lines().next().unwrap_or("").to_string(), c.mastery(rule)))
            .collect()
    }).unwrap_or_default();
    topics.sort_by_key(|t| t.0);
    drop(state);
    let count = rows.len();
    let open_slug = picked.as_ref().map(|r| r.0.clone());
    let made: Vec<usize> = {
        let all = cards::parse(&app.cards_text.read());
        rows.iter().map(|r| all.iter().filter(|c| session::card_chapter(c) == Some(r.0.as_str())).count()).collect()
    };
    let picked_title = picked.as_ref().map(|r| r.1.clone());
    let open = move |slug: Option<String>| {
        if let Some(slug) = slug {
            session::go(app, async move {
                if session::open_chapter(app, &slug).await {
                    app.close_side();
                    app.focus(Pane::Mastery);
                }
            });
        }
    };
    rsx! {
        div { id: "side-home", class: "pane-body pad side-body", tabindex: "0",
            onkeydown: move |e: KeyboardEvent| {
                let mut step = |d: i32| { sel.set(Some((at as i32 + d).clamp(0, count as i32 - 1).max(0) as usize)); document::eval("window.forgeReveal && window.forgeReveal()"); };
                match e.key() {
                    Key::Enter => open(open_slug.clone()),
                    Key::Character(c) => match c.as_str() {
                        "j" => step(1),
                        "k" => step(-1),
                        "l" => open(open_slug.clone()),
                        "n" => { e.prevent_default(); let mut input = app.input; input.set("/new ".into()); app.focus(Pane::Tutor); }
                        // The Anki cards made from this chapter.
                        "c" => {
                            if let Some(title) = picked_title.clone() {
                                let (mut filter, mut list, mut pick) = (app.cards_filter, app.cards_list, app.cards_pick);
                                filter.set(title);
                                list.set(true);
                                pick.set(None);
                                app.focus(Pane::Cards);
                            }
                        }
                        "/" => { e.prevent_default(); document::eval("window.forgeFocus('home-filter')"); }
                        _ => {}
                    },
                    Key::ArrowDown => step(1),
                    Key::ArrowUp => step(-1),
                    _ => {}
                }
            },
            div { class: "seg",
                span { class: "dim", "{count} chapters" }
                input { id: "home-filter", placeholder: "/ filter", value: "{filter}",
                    oninput: move |e| { filter.set(e.value()); sel.set(Some(0)); },
                    onkeydown: move |e: KeyboardEvent| {
                        e.stop_propagation();
                        if matches!(e.key(), Key::Enter | Key::Escape) { document::eval("window.forgeFocus('side-home')"); }
                    },
                }
            }
            if rows.is_empty() {
                div { class: "empty", p { b { "No chapters yet." } } p { kbd { "n" } " starts one." } }
            }
            div { class: "home-list",
                for (i, (slug, title, n, proven, due)) in rows.iter().enumerate() {
                  Fragment { key: "{slug}",
                    for (text, level, p, total) in heads[i].iter() {
                        div { class: if *level == 0 { "branch" } else { "branch sub" },
                            span { class: "t", "{text}" }
                            if *total > 0 { span { class: "w", "{p}/{total}" } }
                        }
                    }
                    div { class: if i == at { "row sel leaf" } else { "row leaf" },
                        onclick: { let slug = slug.clone(); move |_| { sel.set(Some(i)); if i == at { open(Some(slug.clone())); } } },
                        span { class: "t", "{title}" }
                        if Some(slug) == current.as_ref() { span { class: "w", "open" } }
                        if no_text.contains(slug) {
                            span { class: "w wip", "needs text" }
                        } else if wip.contains(slug) && *n == 0 {
                            span { class: "w wip", "needs topics" }
                        } else if wip.contains(slug) {
                            span { class: "w wip", "in progress · {n} topics" }
                        } else {
                            if made[i] > 0 { span { class: "w", if made[i] == 1 { "1 card" } else { "{made[i]} cards" } } }
                            if *due > 0 { span { class: "w", "{due} due" } }
                            span { class: "w", "{proven}/{n}" }
                            span { class: "meter", i { width: "{(*proven * 100).checked_div(*n).unwrap_or(0)}%" } }
                        }
                    }
                  }
                }
            }
            if let Some((_, title, n, ..)) = &picked {
                div { class: "group", "{title} · {n} topics" }
                for (id, text, m) in topics.iter() {
                    div { key: "{id}", class: "row",
                        if !picked.as_ref().is_some_and(|p| wip.contains(&p.0)) {
                            span { class: "state {mastery_word(*m)}", {mastery_word(*m)} }
                        }
                        span { class: "t", "{text}" }
                    }
                }
            }
            div { class: "hints",
                span { kbd { "j" } kbd { "k" } " move" }
                span { kbd { "Enter" } " open" }
                span { kbd { "n" } " new" }
                span { kbd { "c" } " its cards" }
                span { code { "/tag" } " files the open chapter" }
                span { kbd { "/" } " filter" }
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
        Pane::Vimrc => 8,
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
        Pane::Excerpt if (app.layout)() == Layout::Mastery => "what your topics are checked against".to_string(),
        Pane::Excerpt if (app.excerpt_edit)() => "editing · :w saves · /excerpt shows it".to_string(),
        Pane::Excerpt => "e edits".to_string(),
        Pane::Vimrc => ":w applies to every editor".to_string(),
        _ => String::new(),
    };
    let title = match pane {
        p => p.name().to_string(),
    };
    rsx! {
        PaneBox { pane, n, title, right,
            match pane {
                Pane::Excerpt => rsx! { ExcerptView {} },
                Pane::Cards => rsx! { CardsView {} },
                Pane::Goals => rsx! { GoalsView {} },
                Pane::Home => rsx! { HomeView {} },
                Pane::Vimrc => rsx! { VimrcView {} },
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
    let mode = if editing_excerpt || matches!(focus, Pane::Mastery | Pane::Answer | Pane::Cards | Pane::Vimrc) {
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
    let chapter = (app.chapter)().map_or("no chapter".to_string(), |c| app.title(&c));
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
        .chain(app.ws.peek().chapters().into_iter().map(|c| (format!("/open {c}"), String::new(), app.title(&c))))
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
    let cfg = app.cfg.read().clone();
    let mastery = (app.layout)() == Layout::Mastery;
    let class = format!("app {} {}", if (app.zoom)() { "zoom" } else { "" }, if mastery { "mastery" } else { "" });
    let cols = if side.is_some() { "cols three" } else { "cols" };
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
                div { class: "{cols}",
                    div { class: "col left", LeftPane {} div { class: "divider v", "data-size": "0" } }
                    div { class: "col right",
                        AnswerPane {}
                        div { class: "divider h", "data-size": "2" }
                        TutorDock {}
                    }
                    if let Some(pane) = side {
                        div { class: "col side", div { class: "divider v start", "data-size": "1" } SidePane { key: "{pane:?}", pane } }
                    }
                }
            if (app.leader)() {
                WhichKey {}
            }
            StatusLine {}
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
