//! The async countdown program from `SPECS.md`, as a library:
//! the graph lives in [`graph`], the entry point in `main.rs`.

pub mod env;
mod graph;
mod nodes;
pub mod ports;
mod state;

pub use graph::{Id, TICK, countdown_graph, save};
pub use state::State;
