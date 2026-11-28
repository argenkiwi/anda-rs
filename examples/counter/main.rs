//! Counter program from `specs/counter.md`.
//!
//! ```text
//!            Invalid
//!           ┌──────┐
//!           ▼      │      Continue
//!        ┌───────┐ │     ┌──────┐
//!        │ START ├─┘     ▼      │
//!        └───┬───┘   ┌───────┐  │   Stop    ┌──────┐
//!            └──────►│ COUNT ├──┴──────────►│ STOP ├──► Done (unbound: end)
//!       Valid/Empty  └───────┘              └──────┘
//! ```

mod count;
mod start;
mod state;
mod stop;

use std::io;
use std::time::Duration;

use nodo::{BuildError, Graph, GraphBuilder};

use count::{CountNode, CountOutcome};
use start::{StartNode, StartOutcome};
use state::State;
use stop::StopNode;

/// Chance that COUNT moves to STOP after each tick.
const STOP_PROBABILITY: f64 = 0.2;
const TICK: Duration = Duration::from_secs(1);

/// Declares the program: nodes and how their outcomes connect.
fn counter_graph(start: StartNode, count: CountNode) -> Result<Graph<State>, BuildError> {
    let mut g = GraphBuilder::new();

    let start = g.add("start", start);
    let count = g.add("count", count);
    let stop = g.add("stop", StopNode);

    g.on(start, StartOutcome::Empty, count)
        .on(start, StartOutcome::Valid, count)
        .on(start, StartOutcome::Invalid, start)
        .on(count, CountOutcome::Continue, count)
        .on(count, CountOutcome::Stop, stop)
        // StartOutcome::IoError and StopOutcome::Done are unbound: the program ends.
        .entry(start);

    g.build()
}

fn main() -> Result<(), BuildError> {
    let start = StartNode::new(io::stdin().lock());
    let count = CountNode {
        delay: TICK,
        stop_probability: STOP_PROBABILITY,
    };
    counter_graph(start, count)?.run(State::default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn full_program_ends_at_stop() {
        let start = StartNode::new(Cursor::new("3\n"));
        let count = CountNode {
            delay: Duration::ZERO,
            stop_probability: 0.5,
        };
        let exit = counter_graph(start, count).unwrap().run(State::default());
        assert_eq!(exit.last_node, "stop");
        assert_eq!(exit.outcome, "Done");
        // start + stop + one count step per increment
        assert_eq!(exit.state.count - 3, exit.steps as i64 - 2);
    }

    #[test]
    fn invalid_then_empty_starts_from_default() {
        let start = StartNode::new(Cursor::new("nope\n\n"));
        let count = CountNode {
            delay: Duration::ZERO,
            stop_probability: 1.0,
        };
        let exit = counter_graph(start, count).unwrap().run(State::default());
        // start(invalid) -> start(empty) -> count -> stop
        assert_eq!(exit.steps, 4);
        assert_eq!(exit.state.count, start::DEFAULT_START + 1);
    }
}
