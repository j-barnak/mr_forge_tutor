//! Core logic with no UI dependency: the event log, scheduling, parsing of the
//! learner's Markdown files, card rendering and lint, and the outside services.

pub mod anki;
pub mod answer;
pub mod cards;
pub mod config;
pub mod drill;
pub mod events;
pub mod export;
pub mod goals;
pub mod import;
pub mod mastery;
pub mod method;
pub mod safe;
pub mod state;
pub mod sync;
pub mod today;
pub mod tree;
pub mod tutor;
#[cfg(test)]
mod sched_props;
#[cfg(test)]
mod tree_props;
