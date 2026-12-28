//! Writes one of every kind of record, or counts what a folder of logs holds.
//! Run at a released tag to make the fixtures in `tests/fixtures`, and to see
//! how that release reads history written by this one.
//!
//!     cargo run -p forge-core --example log_fixture -- write <dir>
//!     cargo run -p forge-core --example log_fixture -- read <dir>

use chrono::{TimeZone, Utc};
use forge_core::events::{Event, Grade, Log, Review};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(args.get(1).expect("write|read <dir>"));
    if args[0] == "read" {
        let log = Log::open(&dir, "reader")?;
        println!("events {} damaged {}", log.events.len(), log.damaged);
        return Ok(());
    }
    let mut log = Log::open(&dir, "fixture")?;
    let t0 = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap();
    let mut n = 0;
    let mut put = |log: &mut Log, e: Event| {
        n += 1;
        log.append_at(e, t0 + chrono::Duration::minutes(n)).map(|_| ())
    };
    put(&mut log, Event::CardAdded { key: "io/D1".into(), kind: "drill".into(), item: "What is a bus? “quoted” \\ é 日本".into(), tags: vec!["os".into()], source: Some("p. 4".into()) })?;
    put(&mut log, Event::CardAdded { key: "io/D2".into(), kind: "outcome".into(), item: "Explain polling".into(), tags: vec![], source: None })?;
    put(&mut log, Event::CardEdited { key: "io/D1".into(), item: "What is a bus?\nTwo lines".into(), tags: vec!["os".into(), "io".into()] })?;
    put(&mut log, Event::CardSeeded { key: "io/D2".into(), stability: 3.5, difficulty: 6.25, last_review: Some(t0), due: None })?;
    for grade in [Grade::Fail, Grade::Partial, Grade::Pass, Grade::Easy] {
        put(&mut log, Event::Review(Review { key: "io/D1".into(), grade: Some(grade), mode: "drill".into(), ..Default::default() }))?;
    }
    put(
        &mut log,
        Event::Review(Review {
            key: "io/D2".into(),
            grade: None,
            mode: "goal".into(),
            form: Some("why".into()),
            elaboration: true,
            self_reported: true,
            aided: true,
            confidence: Some(80),
            seconds: Some(42),
            question: "Why poll?".into(),
            answer: "Because…".into(),
            feedback: "Close.".into(),
            imported: true,
            ..Default::default()
        }),
    )?;
    put(&mut log, Event::Dump { chapter: "io".into(), scope: "all".into(), predicted: Some(70), stuck: 1, missing: 2, wrong: 0 })?;
    put(&mut log, Event::Time { mode: "drill".into(), seconds: 300 })?;
    put(&mut log, Event::GoalMastered { goal: "g1".into() })?;
    put(&mut log, Event::ChapterStatus { chapter: "io".into(), wip: true })?;
    put(&mut log, Event::AnkiSent { note_id: 1_700_000_000_000, deck: "Forge".into(), front: "Front".into(), card_key: Some("io/D1".into()) })?;
    put(&mut log, Event::CardRetired { key: "io/D2".into() })?;
    // TREE: the kinds that arrived in 0.1.5
    put(&mut log, Event::Shelf { path: "OS".into(), gone: false })?;
    put(&mut log, Event::Shelf { path: "OS::Old".into(), gone: true })?;
    put(&mut log, Event::ShelfMoved { from: "OS".into(), to: "Operating Systems".into() })?;
    put(&mut log, Event::ChapterPlaced { chapter: "io".into(), path: "Operating Systems".into() })?;
    put(&mut log, Event::ChapterRemoved { chapter: "io".into(), removed: true })?;
    put(&mut log, Event::Ordered { parent: "Operating Systems".into(), items: vec!["c:io".into()] })?;
    // END TREE
    // AMENDS: a grade taken back, which arrived in 0.1.7 as a field of the review record
    put(&mut log, Event::Review(Review { key: "io/D1".into(), mode: "drill".into(), amends: Some("some-earlier-record".into()), ..Default::default() }))?;
    // END AMENDS
    Ok(())
}
