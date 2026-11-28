//! Counter program from `specs/counter.md`.
//!
//! ```text
//!            Invalid
//!           ┌──────┐
//!           ▼      │      Continue
//!        ┌───────┐ │     ┌──────┐
//!        │ START ├─┘     ▼      │
//!        └───┬───┘   ┌───────┐  │ Stop/Overflow ┌──────┐
//!            └──────►│ COUNT ├──┴──────────────►│ STOP ├──► Done (unbound: end)
//!       Valid/Empty  └───────┘                  └──────┘
//! ```
//!
//! START and COUNT are shared with the doubler example (`examples/shared`);
//! COUNT is a [`TickNode`] whose operation is "add one".

#[path = "../shared/mod.rs"]
mod shared;
mod nodes;
mod state;

use std::io;
use std::time::Duration;

use anda::{BuildError, Graph, GraphBuilder};

use nodes::StopNode;
use shared::env::SystemEnv;
use shared::nodes::start::{StartNode, StartOutcome};
use shared::nodes::tick::{TickNode, TickOutcome};
use shared::ports::{Chance, Clock, Console};
use state::State;

/// Chance that COUNT moves to STOP after each tick.
const STOP_PROBABILITY: f64 = 0.2;
const TICK: Duration = Duration::from_secs(1);

/// Declares the program: nodes and how their outcomes connect.
fn counter_graph<E>() -> Result<Graph<State, E>, BuildError>
where
    E: Console + Clock + Chance + 'static,
{
    let mut g = GraphBuilder::new();

    let start = g.add("start", StartNode);
    let count = g.add(
        "count",
        TickNode {
            op: |n| n.checked_add(1),
            delay: TICK,
            stop_probability: STOP_PROBABILITY,
        },
    );
    let stop = g.add("stop", StopNode);

    g.on(start, StartOutcome::Empty, count)
        .on(start, StartOutcome::Valid, count)
        .on(start, StartOutcome::Invalid, start)
        .on(count, TickOutcome::Continue, count)
        .on(count, TickOutcome::Stop, stop)
        .on(count, TickOutcome::Overflow, stop)
        // StartOutcome::IoError and StopOutcome::Done are unbound: the program ends.
        .entry(start);

    g.build()
}

fn main() -> Result<(), BuildError> {
    let mut env = SystemEnv::new(io::stdin().lock());
    counter_graph()?.run(State::default(), &mut env);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::env::ScriptedEnv;
    use shared::nodes::start::DEFAULT_START;

    #[test]
    fn full_program_counts_until_stop() {
        let mut env = ScriptedEnv::new("3\n", &[false, false, true]);
        let exit = counter_graph().unwrap().run(State::default(), &mut env);
        assert_eq!(exit.last_node, "stop");
        assert_eq!(exit.outcome, "Done");
        assert_eq!(exit.state.count, 6);
        assert_eq!(exit.steps, 5); // start + 3 counts + stop
        // Scripted input isn't echoed: the "3" after the prompt is the first tick.
        assert_eq!(
            env.lines(),
            vec!["Enter a starting number [0]: 3", "4", "5", "Final count: 6"]
        );
        assert_eq!(env.slept, TICK * 3);
    }

    #[test]
    fn invalid_then_empty_starts_from_default() {
        let mut env = ScriptedEnv::new("nope\n\n", &[true]);
        let exit = counter_graph().unwrap().run(State::default(), &mut env);
        // start(invalid) -> start(empty) -> count -> stop
        assert_eq!(exit.steps, 4);
        assert_eq!(exit.state.count, DEFAULT_START + 1);
    }

    #[test]
    fn overflow_goes_to_stop() {
        let mut env = ScriptedEnv::new(&format!("{}\n", i64::MAX), &[]);
        let exit = counter_graph().unwrap().run(State::default(), &mut env);
        assert_eq!(exit.last_node, "stop");
        assert_eq!(exit.state.count, i64::MAX);
    }
}
