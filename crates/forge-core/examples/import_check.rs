//! Dry run of the `BookDojo` import into a throwaway folder:
//! `cargo run -p forge-core --example import_check -- <bookdojo> <out>`
use forge_core::{
    config::Workspace,
    events::{Event, Log},
    import, mastery,
    state::{Scheduler, State},
};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let ws = Workspace::open(std::path::Path::new(&args[2]))?;
    let mut log = Log::open(&ws.log_dir(), "check")?;
    let sched = Scheduler::new(&ws.config())?;
    let report = import::import_bookdojo(std::path::Path::new(&args[1]), &ws, &mut log, &sched)?;
    println!("{}", report.summary());
    let sched = Scheduler::new(&ws.config())?;
    let state = State::replay(&log.events, &sched);
    let (mut add, mut edit, mut retire) = (0, 0, 0);
    for slug in ws.chapters() {
        let doc = mastery::parse(&std::fs::read_to_string(ws.mastery(&slug))?);
        for e in mastery::sync_events(&state, &slug, &doc) {
            match e {
                Event::CardAdded { key, item, .. } => {
                    add += 1;
                    if add <= 5 {
                        println!("  add    {key}: {item:.80}");
                    }
                }
                Event::CardEdited { key, item, tags } => {
                    edit += 1;
                    if edit <= 5 {
                        let old = &state.cards[&key];
                        println!("  edit   {key}: {item:.70} {tags:?}\n     was: {:.70} {:?}", old.item, old.tags);
                    }
                }
                Event::CardRetired { key } => {
                    retire += 1;
                    if retire <= 5 {
                        println!("  retire {key}: {:.80}", state.cards[&key].item);
                    }
                }
                _ => {}
            }
        }
    }
    println!("first sync would add {add}, edit {edit}, retire {retire} of {} cards", state.cards.len());
    Ok(())
}
