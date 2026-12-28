//! A save loop to be killed at any instant, and the check that follows.
//!
//!     crash_writer write <dir>   saves version after version until killed,
//!                                printing each number once it is fully saved
//!     crash_writer check <dir> <last number printed>
//!
//! Each round does what the app does on a save: the text (atomic write), a kept
//! version with its checksum, and a history record. After a kill at any point,
//! the text must be one whole version, at least the last one reported saved;
//! every kept version must match its checksum; and the history must hold every
//! record reported, with at most the one being written torn.

use forge_core::events::{Event, Log};
use forge_core::safe::{write_atomic, History};
use std::fmt::Write as _;
use std::io::Write;

fn text(n: u64) -> String {
    // Long enough that a write takes more than one step, and every line names its version.
    (0..400).fold(String::new(), |mut text, i| {
        let _ = writeln!(text, "- version {n} line {i}: what is asked here?");
        text
    })
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(args.get(1).expect("write|check <dir>"));
    let file = dir.join("MASTERY.md");
    let history = History::new(dir.join("history"), "crash");
    if args[0] == "write" {
        let mut log = Log::open(&dir.join("log"), "crash")?;
        let start = log.events.len() as u64;
        for n in start + 1.. {
            write_atomic(&file, text(n))?;
            history.keep("chapters/crash/MASTERY.md", &text(n), "saved", chrono::Utc::now())?;
            log.append(Event::ChapterStatus { chapter: format!("v{n}"), wip: false })?;
            println!("{n}");
            std::io::stdout().flush()?;
        }
        return Ok(());
    }
    let reported: u64 = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut wrong = Vec::new();
    let on_disk = std::fs::read_to_string(&file).unwrap_or_default();
    let whole = (reported..=reported + 1).find(|n| on_disk == text(*n) || (*n == 0 && on_disk.is_empty()));
    if whole.is_none() {
        wrong.push(format!("the text is not one whole version at or after {reported} ({} bytes, starts {:?})", on_disk.len(), on_disk.lines().next()));
    }
    let checked = history.check();
    if !checked.damaged.is_empty() {
        wrong.push(format!("{} kept versions do not match their checksum", checked.damaged.len()));
    }
    let kept = history.list("chapters/crash/MASTERY.md");
    if reported > 0 && !kept.iter().any(|v| history.read(v).as_deref() == Some(text(reported).as_str())) {
        wrong.push(format!("the version reported saved ({reported}) is not among the {} kept", kept.len()));
    }
    let log = Log::open(&dir.join("log"), "crash")?;
    if (log.events.len() as u64) < reported || log.damaged > 1 {
        wrong.push(format!("history holds {} records for {reported} reported, {} unreadable", log.events.len(), log.damaged));
    }
    let leftovers: Vec<String> = std::fs::read_dir(&dir)?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.contains(".tmp-")).collect();
    println!("reported {reported} text {:?} kept {} records {} torn {} leftovers {}", whole, kept.len(), log.events.len(), log.damaged, leftovers.len());
    if wrong.is_empty() {
        return Ok(());
    }
    for w in &wrong {
        println!("WRONG: {w}");
    }
    std::process::exit(1)
}
