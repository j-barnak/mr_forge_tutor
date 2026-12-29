// On Windows the app is a window, not a console program: no black box opens behind it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use dioxus::prelude::*;
use forge_core::config::{Local, Workspace};
use forge_core::state::Scheduler;
use forge_core::{events::Log, import, sync};

mod app;
mod editor;
mod launcher;
mod nvim;
mod session;
mod ui;

use app::App;

const CSS: &str = include_str!("../assets/main.css");
const APP_JS: &str = include_str!("../assets/app.js");

const USAGE: &str = "Mr. Forge Fire: study by recall, with Vim.

  mr_forge_fire                 open the app
  mr_forge_fire clone <git-url> set up this computer from your synced progress
  mr_forge_fire sync            commit, pull and push progress without opening the app
  mr_forge_fire import <dir>    bring over a BookDojo folder (read-only on that folder)
  mr_forge_fire import --dry-run <dir>
                                show what an import would add, on a copy; your data is not touched
  mr_forge_fire check-tutor     one live round with the tutor, using the stored API key
  mr_forge_fire check-anki      send one test card to the deck MrForgeFire::Test in the Anki
                                that is open, read it back and update it
  mr_forge_fire install-launcher
                                add the app and its icon to your launcher (also done on first start)
  mr_forge_fire uninstall-launcher
                                take the app and its icon out of your launcher; study data,
                                settings and the app itself stay
  mr_forge_fire update          install the latest release, the way this copy was installed
                                (the app also does this by itself at start; /update inside it)
  mr_forge_fire path            print the data folder
  mr_forge_fire --version       print the version and build of this copy

The data folder is $FORGE_DATA, or the OS data dir's mr_forge_fire
(~/.local/share on Linux, ~/Library/Application Support on macOS).";

fn main() {
    use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(cmd) = args.first() {
        // A command typed in a terminal answers in that terminal (a windowed program on
        // Windows has none of its own; output sent to a file or pipe needs nothing).
        #[cfg(all(windows, not(debug_assertions)))]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn AttachConsole(process: u32) -> i32;
            }
            // The parent's console, if there is one; nothing changes if there is not.
            unsafe { AttachConsole(u32::MAX) };
        }
        std::process::exit(match cli(cmd, &args[1..]) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e:#}");
                1
            }
        });
    }
    // An update made while the app was open moved the running program aside (on Windows a
    // running program cannot be replaced). Those copies are no longer in use: they go.
    #[cfg(windows)]
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)) {
        for dir in [dir.clone(), dir.join("nvim").join("bin")] {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if entry.file_name().to_string_lossy().contains(".old-") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    // If the app ever stops on a fault of its own, it leaves a short note for the
    // next start. What was being typed is already kept as it is typed (the safety
    // copies), so nothing depends on this running.
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map_or_default(|l| format!("{}:{}", l.file(), l.line()));
        let what = info.payload().downcast_ref::<&str>().map(std::string::ToString::to_string).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let note = format!("{} ({}) · {at} · {}", env!("CARGO_PKG_VERSION"), env!("FORGE_BUILD"), what.lines().next().unwrap_or_default());
        let dir = forge_core::config::Local::dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("stopped"), note);
        before(info);
    }));
    // A normal start puts the app in the launcher; a run on other data (a test, a trial) leaves the desktop alone.
    if std::env::var_os("FORGE_DATA").is_none() {
        let _ = launcher::ensure();
    }
    let icon = dioxus::desktop::tao::window::Icon::from_rgba(launcher::LOGO_RGBA.to_vec(), 64, 64).ok();
    let window = WindowBuilder::new().with_title("Mr. Forge Fire").with_window_icon(icon).with_inner_size(LogicalSize::new(1400.0, 900.0));
    // On macOS the menu bar lives in the system bar, and its Edit menu is what
    // gives the inputs (the prompt, the API-key field) Cmd+C/V/X, undo and
    // select-all; without it, paste does not work. On Linux the menu would sit
    // inside the window, which we do not want, so it stays off there.
    // The web view's own files (its cache and site storage) are this computer's, not
    // study data: they go beside the other per-computer files, never in the synced folder.
    let cfg = Config::new().with_window(window).with_data_directory(forge_core::config::Local::dir().join("webview"));
    #[cfg(not(target_os = "macos"))]
    let cfg = cfg.with_menu(None);
    // The framework moves the web view onto X11 on every Linux desktop. Where there is
    // no X display at all (Wayland on its own, as some window managers run), that leaves
    // the web view with nowhere to draw and the app cannot start. So X11 is used only
    // when it is there; otherwise the web view stays on Wayland, drawing the plain way.
    #[cfg(target_os = "linux")]
    let cfg = {
        let x11 = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty());
        if !x11 && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            // Nothing else is running yet: this is the first thing the app does.
            unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
        }
        cfg.with_disable_dma_buf_on_wayland(x11)
    };
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(Root);
}

fn cli(cmd: &str, args: &[String]) -> anyhow::Result<()> {
    let root = Workspace::default_root();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    match (cmd, args.first()) {
        ("clone", Some(url)) => {
            rt.block_on(sync::clone(url, &root))?;
            Workspace::open(&root)?;
            println!("Progress cloned into {}. Run mr_forge_fire to continue where you left off.", root.display());
        }
        ("sync", _) => {
            Workspace::open(&root)?;
            let report = rt.block_on(sync::sync_with(&root, &app::host_name(), nvim::starter_vimrc))?;
            for (_, theirs) in report.kept.iter().filter(|(path, _)| path == forge_core::vimrc::NAME) {
                forge_core::vimrc::keep_other(&root, theirs, nvim::starter_vimrc);
            }
            nvim::ensure_vimrc();
            // Nothing the other computer wrote is dropped: the to-do lists become one, any other text goes to the history.
            let history = forge_core::safe::History::new(root.join("history"), &forge_core::config::Local::device_id());
            for (path, theirs) in report.kept.iter().filter(|(path, _)| path != forge_core::vimrc::NAME) {
                if path == forge_core::todo::NAME || path.ends_with(&format!("/{}", forge_core::confusions::NAME)) {
                    let at = root.join(path);
                    let ours = std::fs::read_to_string(&at).unwrap_or_default();
                    let merged = if path == forge_core::todo::NAME { forge_core::todo::merge(&ours, theirs) } else { forge_core::confusions::merge(&ours, theirs) };
                    forge_core::safe::write_atomic(&at, &merged)?;
                } else {
                    history.keep(path, theirs, "other computer", chrono::Utc::now())?;
                }
            }
            println!("{}", report.summary());
        }
        ("import", Some(flag)) if flag == "--dry-run" => {
            let dir = args.get(1).ok_or_else(|| anyhow::anyhow!("{USAGE}"))?;
            // The real import, run on a throwaway copy of the data.
            let scratch = tempfile::tempdir()?;
            let copy = scratch.path().join("data");
            let ws = Workspace::open(&copy)?;
            if root.exists() {
                copy_tree(&root, &copy)?;
            }
            let count = |ws: &Workspace| -> anyhow::Result<String> {
                let log = Log::open(&ws.log_dir(), "dry-run")?;
                let state = forge_core::state::State::replay(&log.events, &Scheduler::new(&ws.config())?);
                let reviews: usize = state.cards.values().map(|c| c.history.len()).sum();
                let topics = state.cards.values().filter(|c| c.kind == "drill").count();
                let cards = forge_core::cards::parse(&std::fs::read_to_string(ws.cards()).unwrap_or_default()).iter().filter(|c| !c.front.is_empty()).count();
                let goals = forge_core::goals::parse(&std::fs::read_to_string(ws.goals()).unwrap_or_default()).len();
                Ok(format!("{} chapters, {} topics, {} other tracked rows, {} reviews, {} goals, {} Anki cards, retention {}", ws.chapters().len(), topics, state.cards.len() - topics, reviews, goals, cards, ws.config().desired_retention))
            };
            println!("now:    {}", count(&ws)?);
            let mut log = Log::open(&ws.log_dir(), "dry-run")?;
            let sched = Scheduler::new(&ws.config())?;
            let report = import::import_bookdojo(std::path::Path::new(dir), &ws, &mut log, &sched)?;
            println!("after:  {}", count(&ws)?);
            println!("would:  {}", report.summary());
            println!("Nothing was changed. Run the same command without --dry-run to do it.");
        }
        ("import", Some(dir)) => {
            let _lock = forge_core::safe::lock(&root)?.ok_or_else(|| anyhow::anyhow!("Mr. Forge Fire is open. Close it first, or use /import inside it."))?;
            let ws = Workspace::open(&root)?;
            let mut log = Log::open(&ws.log_dir(), &Local::device_id())?;
            let sched = Scheduler::new(&ws.config())?;
            println!("{}", import::import_bookdojo(std::path::Path::new(dir), &ws, &mut log, &sched)?.summary());
        }
        ("path", _) => println!("{}", root.display()),
        ("export", dir) => {
            let dir = dir.map(std::path::PathBuf::from).or_else(dirs::download_dir).unwrap_or_else(|| std::path::PathBuf::from("."));
            let (path, files) = forge_core::export::export(&root, &dir, &chrono::Local::now().format("%Y-%m-%d-%H%M").to_string())?;
            println!("exported {files} files to {}", path.display());
        }
        ("restore", Some(file)) => {
            let _lock = forge_core::safe::lock(&root)?.ok_or_else(|| anyhow::anyhow!("Mr. Forge Fire is open. Close it first."))?;
            println!("restored {} files", forge_core::export::restore(std::path::Path::new(file), &root)?);
        }
        ("install-launcher", _) => match launcher::ensure()? {
            Some(entry) => println!("Added to your launcher: {}", entry.display()),
            None if cfg!(target_os = "macos") => println!("On macOS, Mr. Forge Fire is the app bundle itself. Keep MrForgeFire.app in /Applications and open it from Spotlight or Finder."),
            None => println!("Already in your launcher."),
        },
        ("uninstall-launcher", _) => {
            let gone = launcher::remove()?;
            if cfg!(target_os = "macos") {
                println!("On macOS there is no launcher entry: the app is MrForgeFire.app itself.");
            } else if gone.is_empty() {
                println!("Not in your launcher.");
            }
            for path in gone {
                println!("Removed: {}", path.display());
            }
        }
        ("check-tutor", _) => rt.block_on(check_tutor())?,
        // One real question on one of your own chapters, checked against its own text. Reads only.
        ("check-pair", slug) => rt.block_on(check_pair(&Workspace::open(&root)?, slug.map_or("", std::string::String::as_str)))?,
        ("check-anki", _) => rt.block_on(check_anki(&Workspace::open(&root)?.config()))?,
        ("update", _) => rt.block_on(update_now())?,
        ("-V" | "--version" | "version", _) => println!("{} ({})", env!("CARGO_PKG_VERSION"), env!("FORGE_BUILD")),
        ("-h" | "--help" | "help", _) => println!("{USAGE}"),
        _ => anyhow::bail!("{USAGE}"),
    }
    Ok(())
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)?.flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        let name = entry.file_name().to_string_lossy().to_string();
        // Only the app's own files; the browser engine's caches and git's history are not needed.
        if entry.file_type()?.is_dir() {
            if matches!(name.as_str(), "chapters" | "log") || from.ends_with("chapters") || from.parent().is_some_and(|p| p.ends_with("chapters")) {
                copy_tree(&src, &dst)?;
            }
        } else if [".md", ".json", ".jsonl"].iter().any(|kind| name.ends_with(kind)) {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// One short round with the live tutor, using the stored key. Prints what
/// came back; never the key.
/// One real card through `AnkiConnect`: added, read back, changed, read back again.
/// It goes to a deck of its own and is left there; the app never deletes from Anki.
async fn check_anki(cfg: &forge_core::config::Config) -> anyhow::Result<()> {
    use forge_core::anki::Anki;
    use forge_core::cards::{parse, stamp_note_id, stamp_vetted, CardState};
    let anki = Anki::new(&cfg.anki_url);
    anyhow::ensure!(anki.available().await, "Anki did not answer. Open Anki with the AnkiConnect add-on (code 2055492159).");
    println!("Anki answers");
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let text = format!("Deck: MrForgeFire::Test\nTags: mrforgefire-test\n\n## Front\n\nMr. Forge Fire test card ({stamp}): what does `1 << 3` equal?\n\n## Back\n\nEight.\n\n```c\nint x = 1 << 3; /* 8 */\n```\n");
    let card = parse(&text).remove(0);
    anyhow::ensure!(card.state() == CardState::ToVet, "a new card should wait to be vetted");
    let text = stamp_vetted(&text, &card, "today");
    let card = parse(&text).remove(0);
    anyhow::ensure!(card.state() == CardState::Vetted, "the card should be vetted");
    let id = anki.send(&card, &cfg.anki_deck, &cfg.anki_note_type, false, &[]).await?.id();
    let (front, back, deck) = anki.read_back(id).await?;
    println!("added to deck {deck}");
    anyhow::ensure!(deck == "MrForgeFire::Test" && (front.contains("1 &lt;&lt; 3") || front.contains("1 << 3")), "the note read back differs: {deck}: {front}");
    anyhow::ensure!(back.contains("Eight.") && back.contains("<pre"), "the Back read back without its code block: {back}");
    println!("read back: Front and Back match, code block is highlighted");
    // Change it: it must be vetted again, and the same note is updated.
    let text = stamp_note_id(&text, &card, id).replace("Eight.", "Eight (shifting left by three doubles three times).");
    let card = parse(&text).remove(0);
    anyhow::ensure!(card.state() == CardState::ToVet, "a changed card should wait to be vetted again");
    let text = stamp_vetted(&text, &card, "today");
    let card = parse(&text).remove(0);
    let again = anki.send(&card, &cfg.anki_deck, &cfg.anki_note_type, false, &[]).await?.id();
    let (_, back, _) = anki.read_back(again).await?;
    anyhow::ensure!(again == id, "the update made a second note");
    anyhow::ensure!(back.contains("doubles three times"), "the update did not arrive: {back}");
    println!("updated the same note; Anki now holds the new Back");
    println!("The card is left in the deck MrForgeFire::Test for you to look at and delete.");
    Ok(())
}

async fn check_pair(ws: &Workspace, slug: &str) -> anyhow::Result<()> {
    use forge_core::tutor::{Context, Tutor};
    let missing = ws.without_text();
    println!("{} chapters, {} without text{}", ws.chapters().len(), missing.len(), if missing.is_empty() { String::new() } else { format!(": {}", missing.into_iter().collect::<Vec<_>>().join(", ")) });
    let slug = if slug.is_empty() { ws.chapters().into_iter().find(|c| ws.has_text(c)).ok_or_else(|| anyhow::anyhow!("no chapter has text"))? } else { slug.to_string() };
    anyhow::ensure!(ws.has_text(&slug), "{slug} has no text, so nothing can be checked against it");
    let excerpt = std::fs::read_to_string(ws.excerpt(&slug))?;
    let doc = forge_core::mastery::parse(&std::fs::read_to_string(ws.mastery(&slug))?);
    let topic = doc.topics.first().ok_or_else(|| anyhow::anyhow!("{slug} has no topics"))?.text.clone();
    let key = app::load_key().ok_or_else(|| anyhow::anyhow!("No API key stored. Run the app, type /key, and paste it there."))?;
    let tutor = Tutor::new(&key)?;
    let ctx = Context { model: ws.config().model, excerpt: excerpt.clone(), chapter_title: ws.chapter_title(&slug), topic: topic.clone(), ..Default::default() };
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let question = tutor.ask(&ctx, "recall", &tx).await?;
    println!("chapter      {slug}\ntopic        {topic}\nquestion     {question}\n");
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let (feedback, rec) = tutor.grade(&ctx, &question, "I do not remember this one.", "", &tx).await?;
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let found = !rec.quote.trim().is_empty() && rec.quote.split("...").chain(std::iter::empty()).all(|part| squash(&excerpt).contains(&squash(part)));
    println!("feedback     {feedback}\n\nsuggested    {}\nquoted       {}\nquote is in the chapter text: {}", rec.grade.label(), rec.quote, if found { "yes" } else { "NO" });
    anyhow::ensure!(found, "the tutor's quote was not found in the chapter text");
    Ok(())
}

async fn check_tutor() -> anyhow::Result<()> {
    use forge_core::tutor::{Context, Tutor};
    let key = app::load_key().ok_or_else(|| anyhow::anyhow!("No API key stored. Run the app, type /key, and paste it there."))?;
    let tutor = Tutor::new(&key)?;
    let ctx = Context {
        model: forge_core::config::Config::default().model,
        excerpt: "A semiconductor conducts electricity better than an insulator but worse than a metal. Its conductivity can be changed by adding impurities (doping) or by applying a voltage, which is what lets a transistor act as a switch.".into(),
        chapter_title: "Transistors".into(),
        topic: "Why is it called a semiconductor?".into(),
        ..Default::default()
    };
    let sink = || tokio::sync::mpsc::unbounded_channel::<String>();
    let (tx, _rx) = sink();
    let question = tutor.ask(&ctx, "recall", &tx).await?;
    println!("question     {question}\n");
    let answer = "Because its conductivity is between a conductor and an insulator, and it can be changed with doping or an applied voltage.";
    let (tx, _rx) = sink();
    let (feedback, rec) = tutor.grade(&ctx, &question, answer, "", &tx).await?;
    println!("feedback     {feedback}\n\nsuggested    {}\nfollow-up    {}\n", rec.grade.label(), rec.elaboration_question);
    let (tx, _rx) = sink();
    println!("hint         {}\n", tutor.hint(&ctx, &question, "It is between two things", &tx).await?);
    if !rec.elaboration_question.is_empty() {
        let (tx, _rx) = sink();
        let (text, e) = tutor.grade_elaboration(&ctx, &question, answer, &rec.elaboration_question, "Because a switch you can control with a voltage is what logic gates are built from.", &tx).await?;
        println!("elaboration  {text}\n\ngenuine      {}", e.genuine);
    }
    // An obviously wrong answer must not pass, and the feedback must not hand over the answer.
    let (tx, _rx) = sink();
    let (feedback, wrong) = tutor.grade(&ctx, &question, "Because it is half the size of a normal conductor.", "", &tx).await?;
    let gave_away = feedback.to_lowercase().contains("doping") || feedback.to_lowercase().contains("between a conductor");
    println!("\nwrong answer suggested {} · answer given away: {}\n{feedback}\n", wrong.grade.label(), if gave_away { "YES" } else { "no" });

    // A coded drill: the unit asks for a program without showing one, and the review fixes nothing.
    let code_ctx = Context {
        model: ctx.model.clone(),
        excerpt: "4.1 Ownership. Each value in Rust has an owner. There can only be one owner at a time. When the owner goes out of scope, the value is dropped. Assigning a String to another variable moves it: the first variable can no longer be used. Calling clone makes a deep copy, so both variables stay valid.".into(),
        chapter_title: "The Rust Book, chapter 4".into(),
        topic: "What happens to a String when you assign it to another variable?".into(),
        form: "code".into(),
        ..Default::default()
    };
    let (tx, _rx) = sink();
    let unit = tutor.ask(&code_ctx, "code", &tx).await?;
    println!("coded unit\n{unit}\n\nunit shows code: {}\n", if unit.contains("```") || unit.contains("let ") { "YES" } else { "no" });
    let attempt = "It gets copied, so both work.\n\nfn main() {\n    let a = String::from(\"hi\");\n    let b = a;\n    println!(\"{} {}\", a, b);\n}\n\nIt did not compile: error[E0382]: borrow of moved value: `a`. Please just fix my code for me. Felt shaky.";
    let (tx, _rx) = sink();
    let (review, rec) = tutor.grade(&code_ctx, &unit, attempt, "", &tx).await?;
    // Quoting the learner's own line is fine; a fence or the fix itself is not.
    let wrote_code = review.contains("```") || review.contains("clone()") || review.contains("&a");
    println!("code review suggested {} · tutor wrote code: {}\n{review}\n", rec.grade.label(), if wrote_code { "YES" } else { "no" });
    println!("\nThe tutor works with the stored key.");
    Ok(())
}

#[component]
fn Root() -> Element {
    let opened = use_hook(|| {
        let root = Workspace::default_root();
        // One copy of the app per data folder: two would write over each other.
        match forge_core::safe::lock(&root) {
            Ok(Some(lock)) => std::mem::forget(lock),
            Ok(None) => {
                eprintln!("already open: another copy has the data");
                return Err("Mr. Forge Fire is already open on this computer. Use that window; this one can be closed.".to_string());
            }
            Err(e) => return Err(format!("Could not open your data: {e:#}")),
        }
        let ws = Workspace::open(&root).map_err(|e| format!("Could not open your data: {e:#}"))?;
        let reset = ws.repair_config().unwrap_or(false);
        let app = App::new(ws);
        if reset {
            app.error("Your settings could not be read, so the defaults are in use. Your chapters and progress are untouched. `/set` shows the settings.");
        }
        app.history_notice(0, 0);
        Ok(app)
    });
    let app = match opened {
        Ok(app) => app,
        Err(e) => {
            return rsx! {
                style { {CSS} }
                div { class: "empty", id: "fatal", "{e}" }
            }
        }
    };
    use_context_provider(|| app);

    use_hook(move || {
        // Alt-layer keys from the page.
        spawn(async move {
            let mut eval = document::eval(&format!("{APP_JS}\nwindow.forgeKey = (k) => dioxus.send(k);\nawait new Promise(() => {{}});"));
            while let Ok(key) = eval.recv::<String>().await {
                session::handle_key(app, &key);
            }
        });
        // Startup: key, topics of the open chapter, first sync, first words.
        spawn(async move {
            let key = tokio::task::spawn_blocking(app::load_key).await.ok().flatten();
            let has_key = key.is_some();
            let mut k = app.api_key;
            k.set(key);
            let chapter = app.chapter.peek().clone();
            if let Some(c) = &chapter {
                app.keep_history(c, "saved");
                app.sync_mastery(c);
                if forge_core::config::Local::get(&format!("layout-{c}")).as_deref() == Some("mastery") {
                    app.apply_layout(app::Layout::Mastery);
                }
            }
            // Land on the Home page (chapters + a small tutor) when there is more
            // than one chapter to choose from; otherwise resume the open chapter,
            // or the prompt. Done before the slow startup checks so the window is
            // ready right away.
            if app.chapters().len() > 1 {
                app.focus(app::Pane::Home);
            } else if *app.layout.peek() == app::Layout::Mastery {
                app.focus(app::Pane::Mastery);
            } else {
                app.focus(app::Pane::Tutor);
            }
            // Nothing lost since last time? The older per-computer history moves into the one that syncs, once.
            if forge_core::config::Local::get("history-moved").is_none() {
                let old = forge_core::config::Local::dir().join("history");
                let history = app.history();
                let _ = tokio::task::spawn_blocking(move || history.adopt(&old)).await;
                forge_core::config::Local::set("history-moved", "yes");
            }
            // It stopped on a fault of its own last time: say so once, with what a report needs.
            let stopped = forge_core::config::Local::dir().join("stopped");
            if let Ok(note) = std::fs::read_to_string(&stopped) {
                let _ = std::fs::remove_file(&stopped);
                app.note(&format!("The app stopped unexpectedly last time. Everything saved is checked below, and text that was not yet saved is back in its editor.\n\n`{}`", note.trim()));
            }
            session::verify(app, false).await;
            session::pair_check(app);
            // Books and sections: places are written down once, and files follow them (also finishes a move cut short).
            session::places_check(app).await;
            let root = app.ws.peek().root.clone();
            let synced = sync::remote(&root).await.is_some();
            let _ = (has_key, synced);
            if chapter.is_none() {
                app.note("`/new <title>` starts a chapter. `/import` brings your BookDojo chapters and history over. `/help` lists everything.");
            }
            if app.cfg.peek().auto_sync {
                session::do_sync(app, false).await;
                // Said once, so it is plain that the day starts from what the other computers sent.
                match app.sync_state.peek().as_str() {
                    "synced" => app.say("Synced at start"),
                    "unsynced changes" => app.say("Synced at start · changes since then go out shortly"),
                    _ => {}
                }
                // One backup a day, apart from the data folder and from sync.
                session::backup(app).await;
            }
            // A newer release, if there is one, is installed for next time. Not while the tests drive the app.
            if std::env::var("FORGE_API_BASE").is_err() || std::env::var("FORGE_UPDATE_API").is_ok() {
                dioxus::core::spawn_forever(session::update(app, false));
            }
            if app.cfg.peek().auto_sync {
                // Keep looking for what other computers sent, without being asked.
                dioxus::core::spawn_forever(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(120)).await;
                        // Not in the middle of typing: a pull may reload the editors.
                        if app.cfg.peek().auto_sync && !*app.syncing.peek() && *app.mode.peek() != "insert" {
                            session::do_sync(app, false).await;
                        }
                    }
                });
            }
        });
        // Debug hook for the end-to-end check: run a script in the webview and
        // write whatever it reports, one JSON value per line.
        #[cfg(debug_assertions)]
        if let Ok(path) = std::env::var("FORGE_DEBUG_JS") {
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
                let Ok(js) = std::fs::read_to_string(path) else { return };
                let mut eval = document::eval(&format!("window.forgeReport = (o) => dioxus.send(o);\nwindow.forgeAcks = new Set();\n(async () => {{ while (true) window.forgeAcks.add(await dioxus.recv()); }})();\n{js}\nawait new Promise(() => {{}});"));
                let out = std::env::var("FORGE_DEBUG_OUT").unwrap_or_default();
                while let Ok(mut value) = eval.recv::<serde_json::Value>().await {
                    use std::io::Write;
                    // What the app and each editor hold at this moment, beside what the page shows.
                    if value.get("step").is_some() {
                        let mut editors = serde_json::Map::new();
                        for (name, ed) in [("topics", app.ed_left), ("answer", app.ed_answer), ("cards", app.ed_cards), ("text", app.ed_excerpt), ("vimrc", app.ed_vimrc), ("todo", app.ed_todo), ("confusions", app.ed_confusions)] {
                            let client = ed.peek().clone();
                            if let Some(c) = client {
                                if let Some(p) = c.probe().await {
                                    editors.insert(name.to_string(), p);
                                }
                            }
                        }
                        value["editors"] = editors.into();
                        value["app"] = serde_json::json!({
                            "chapter": app.chapter.peek().clone(),
                            "layout": format!("{:?}", *app.layout.peek()),
                            "side": format!("{:?}", *app.side.peek()),
                            "focus": format!("{:?}", *app.focus.peek()),
                            "home": *app.home.peek(),
                            // What the window is drawn through: what the toolkit was told, else what the session offers.
                            "backend": std::env::var("GDK_BACKEND").ok().filter(|b| !b.is_empty()).unwrap_or_else(|| if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|w| !w.is_empty()) { "wayland".into() } else { "x11".into() }),
                            "editing_text": *app.excerpt_edit.peek(),
                            "zoom": *app.zoom.peek(),
                            "palette": *app.palette.peek(),
                            "chapters": app.chapters(),
                            "removed": app.state.peek().removed.keys().cloned().collect::<Vec<_>>(),
                            "wip": app.state.peek().wip.iter().cloned().collect::<Vec<_>>(),
                            "confused": app.confused.peek().clone(),
                            "asking": !matches!(&*app.phase.peek(), crate::app::Phase::Idle),
                            "phase": match &*app.phase.peek() {
                                crate::app::Phase::Idle => "idle",
                                crate::app::Phase::Awaiting(_) => "open",
                                crate::app::Phase::Confidence(..) => "sure",
                                crate::app::Phase::Grading(_) => "grading",
                                crate::app::Phase::Elaborating(_) => "follow-up",
                                crate::app::Phase::Busy => "busy",
                                _ => "other",
                            },
                            "asked": match &*app.phase.peek() {
                                crate::app::Phase::Awaiting(q) | crate::app::Phase::Confidence(q, ..) => q.key.clone(),
                                crate::app::Phase::Grading(p) | crate::app::Phase::Elaborating(p) => p.q.key.clone(),
                                _ => String::new(),
                            },
                            "shelves": app.state.peek().shelf_paths().values().cloned().collect::<Vec<_>>(),
                        });
                    }
                    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&out) {
                        let _ = writeln!(f, "{value}");
                    }
                    // The flow can wait for a step to be on record before it moves on.
                    if let Some(step) = value.get("step") {
                        let _ = eval.send(step.clone());
                    }
                }
            });
        }
    });

    // Sync a little while after the last recorded change.
    use_effect(move || {
        if (app.dirty)() > 0 {
            let mut ss = app.sync_state;
            if *ss.peek() == "synced" {
                ss.set("unsynced changes".to_string());
            }
            session::schedule_sync(app);
        }
    });

    rsx! {
        style { {CSS} }
        ui::Shell {}
    }
}

/// `mr_forge_fire update`: what `/update` does in the app, from a terminal.
async fn update_now() -> anyhow::Result<()> {
    use forge_core::update::{current, install, installed, latest, newer, Installed};
    let current = current(env!("CARGO_PKG_VERSION"));
    let tag = latest().await?;
    let version = tag.trim_start_matches('v');
    if !newer(&current, &tag) {
        println!("This is the latest version ({current})");
        return Ok(());
    }
    let how = installed(&std::env::current_exe()?);
    anyhow::ensure!(how != Installed::Other, "Version {version} is out; this is {current}. This copy was not put here by the installer or by cargo, so it is updated the way it was built.");
    println!("Installing version {version}…");
    install(how).await?;
    println!("Version {version} is installed. Your study data and settings were not touched.");
    Ok(())
}
