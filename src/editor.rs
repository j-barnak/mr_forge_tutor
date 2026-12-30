//! The editor pane component: a real Neovim drawn into a webview element.

// `#[component]` writes empty enums of its own for a component that takes props; no attribute on the component reaches them.
#![allow(clippy::empty_enums)]

use std::path::PathBuf;

use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::nvim::{self, NvimClient, NvimEvent};

const RENDERER_JS: &str = include_str!("../assets/nvim.js");

/// Where the safety copy of a file's unsaved text is kept (this computer only).
pub fn draft_path(file: &std::path::Path) -> PathBuf {
    let name: String = file.to_string_lossy().chars().map(|c| if c.is_alphanumeric() || c == '.' { c } else { '_' }).collect();
    forge_core::config::Local::dir().join("drafts").join(name)
}

/// An embedded Neovim editing `file`.
///
/// `on_ready` fires with a fresh [`NvimClient`] each time the process starts
/// (it is restarted if the user quits it). `on_text` gets the full buffer text
/// on every change; `on_saved` fires after each write.
#[component]
pub fn NvimPane(
    id: String,
    file: PathBuf,
    on_ready: EventHandler<NvimClient>,
    on_text: Option<EventHandler<String>>,
    /// After each write; `true` when the editor saved by itself (autosave).
    on_saved: Option<EventHandler<bool>>,
    /// Unsaved text from a session that ended badly was put back in the buffer.
    on_recovered: Option<EventHandler<()>>,
    /// Something the learner should know, ready to show: a mistake in their Vim settings, a save that failed.
    on_problem: Option<EventHandler<String>>,
    on_focused: Option<EventHandler<()>>,
    on_mode: Option<EventHandler<String>>,
    on_cursor: Option<EventHandler<usize>>,
    on_command: Option<EventHandler<String>>,
) -> Element {
    let app = use_context::<crate::app::App>();
    let mut error = use_signal(|| None::<String>);
    // The running editor, so it can be told to quit when the pane goes away.
    let mut running = use_signal(|| None::<NvimClient>);
    use_drop(move || {
        if let Some(client) = running.peek().clone() {
            tokio::spawn(async move {
                let saved = client.save_checked().await.is_ok();
                client.retire();
                let _ = client.command("qall!").await;
                // Everything is on disk, so the safety copy has done its job.
                if saved {
                    let _ = std::fs::remove_file(draft_path(&client.file()));
                }
            });
        }
    });
    let dom_id = id.clone();
    // The pane may be shown another file later; a restart continues with that one.
    let mut file = file;

    use_hook(move || {
        spawn(async move {
            // The renderer lives as long as the pane; Neovim may be restarted under it.
            let js = format!(
                r"{RENDERER_JS}
                let el = null;
                while (!(el = document.getElementById({dom_id:?}))) await new Promise(r => setTimeout(r, 15));
                const pane = window.ForgeNvim.create(el, (m) => dioxus.send(m));
                while (true) pane.handle(await dioxus.recv());"
            );
            let mut eval = document::eval(&js);
            let (mut cols, mut rows) = (80i64, 24i64);
            loop {
                // An editor that does not come up (a busy computer, a start that hangs) is
                // started again, a few times, before the pane gives up and says why.
                let mut started = None;
                let mut why = String::new();
                for _ in 0..4 {
                    match tokio::time::timeout(std::time::Duration::from_secs(20), nvim::spawn(&file, cols, rows)).await {
                        Ok(Ok(pair)) => {
                            started = Some(pair);
                            break;
                        }
                        Ok(Err(e)) => why = format!("{e:#}"),
                        Err(_) => why = "the editor (Neovim) did not start in time".to_string(),
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                }
                let Some((client, mut rx)) = started else {
                    error.set(Some(why));
                    return;
                };
                running.set(Some(client.clone()));
                // Unsaved text from a session that ended badly (crash, power cut) comes back.
                let on_disk = std::fs::read_to_string(&file).unwrap_or_default();
                if let Ok(lost) = std::fs::read_to_string(draft_path(&file)) {
                    if lost.trim_end() != on_disk.trim_end() && !lost.trim().is_empty() && client.restore_unsaved(&lost).await.is_ok() {
                        if let Some(h) = on_recovered { h.call(()) }
                    }
                }
                on_ready.call(client.clone());
                // The newest unsaved text, written to a safety copy at most every second.
                let mut unsaved: Option<(String, PathBuf)> = None;
                let mut tick = tokio::time::interval(std::time::Duration::from_millis(1000));
                loop {
                    tokio::select! {
                        _ = tick.tick() => {
                            if let Some((text, of)) = unsaved.take() {
                                if !of.as_os_str().is_empty() {
                                    let _ = forge_core::safe::write_atomic(&draft_path(&of), text);
                                }
                            }
                        }
                        event = rx.recv() => match event {
                            Some(NvimEvent::Redraw(ev)) => {
                                let _ = eval.send(json!({ "t": "redraw", "ev": ev }));
                            }
                            Some(NvimEvent::Text(text, of)) => {
                                unsaved = Some((text.clone(), of));
                                if let Some(h) = on_text { h.call(text) }
                            }
                            Some(NvimEvent::Saved(auto, of)) => {
                                if unsaved.as_ref().is_some_and(|(_, f)| *f == of) {
                                    unsaved = None;
                                }
                                let _ = std::fs::remove_file(draft_path(&of));
                                if let Some(h) = on_saved { h.call(auto) }
                            }
                            Some(NvimEvent::VimrcError(problem)) => {
                                let line = problem.lines().last().unwrap_or(&problem).trim().to_string();
                                if let Some(h) = on_problem {
                                    h.call(format!("Your Vim settings have a mistake, so the editors run on the built-in defaults plus whatever loaded before it. `/vimrc` opens them.\n\n`{line}`"));
                                }
                            }
                            Some(NvimEvent::SaveFailed(why)) => {
                                // The quiet save could not; the thorough one (which can write the file itself) tries before anything is said.
                                if client.save_checked().await.is_err() {
                                    let line = why.lines().last().unwrap_or(&why).trim().to_string();
                                    if let Some(h) = on_problem {
                                        h.call(format!("Could not save what you are typing. It is still in the editor, and nothing saved earlier was lost. Free some disk space, then `:w`.\n\n`{line}`"));
                                    }
                                }
                            }
                            Some(NvimEvent::Cursor(line)) => {
                                if let Some(h) = on_cursor { h.call(line) }
                            }
                            Some(NvimEvent::Command(cmd)) => {
                                if let Some(h) = on_command { h.call(cmd) }
                            }
                            Some(NvimEvent::Say(text)) => app.say(&text),
                            Some(NvimEvent::Stray(text)) => {
                                if let Some(h) = on_problem {
                                    h.call(format!("Something was typed outside this pane's text, so it was not saved anywhere. Here it is:\n\n```\n{text}\n```"));
                                }
                            }
                            Some(NvimEvent::Exited) | None => {
                                file = client.file();
                                break;
                            }
                        },
                        msg = eval.recv::<Value>() => {
                            let Ok(msg) = msg else { return };
                            let s = |k: &str| msg[k].as_str().unwrap_or_default().to_string();
                            let n = |k: &str| msg[k].as_i64().unwrap_or(0);
                            match msg["t"].as_str().unwrap_or_default() {
                                "key" => client.input(&s("k")).await,
                                "paste" => client.paste(&s("text")).await,
                                "mouse" => client.mouse(&s("button"), &s("action"), n("row"), n("col")).await,
                                "resize" => {
                                    cols = n("cols").max(10);
                                    rows = n("rows").max(3);
                                    client.resize(cols, rows).await;
                                }
                                // Leaving the pane saves, like Vim's FocusLost autosave.
                                "blur" => client.autosave().await,
                                "focused" => {
                                    let _ = client.lua("ForgeClipIn()", vec![]).await;
                                    if let Some(h) = on_focused { h.call(()) }
                                }
                                "mode" => {
                                    if let Some(h) = on_mode { h.call(s("mode")) }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        });
    });

    rsx! {
        if let Some(e) = error() {
            div { class: "nv-error", "Editor failed to start: {e}" }
        } else {
            div { id: "{id}", class: "nv" }
        }
    }
}
