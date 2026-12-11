//! The counter program from `SPECS.md`, as a library: the graph lives
//! in [`graph`], the entry point in `main.rs`.

mod graph;
mod nodes;
mod state;

pub use graph::{Id, STOP_PROBABILITY, TICK, counter_graph};
pub use state::State;
