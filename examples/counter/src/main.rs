//! Counter program from `specs/counter.md`.
//!
//! ```text
//!            Invalid
//!           ┌──────┐
//!           ▼      │      Continue
//!        ┌───────┐ │     ┌──────┐
//!        │ START ├─┘     ▼      │
//!        └───┬───┘   ┌───────┐  │ Stop/Overflow ┌──────┐
//!            └──────►│ COUNT ├──┴──────────────►│ STOP ├──► Done (end)
//!       Valid/Empty  └───────┘                  └──────┘
//! ```
//!
//! START and COUNT come from the `anda-shared` crate (`examples/shared`);
//! COUNT is a [`TickNode`] whose operation is "add one".

mod nodes;
mod state;

use std::io;
use std::time::Duration;

use anda::{Graph, Next, Routed};
use anda_shared::env::SystemEnv;
use anda_shared::nodes::start::{StartNode, StartOutcome};
use anda_shared::nodes::tick::{TickNode, TickOutcome};
use anda_shared::ports::{Chance, Clock, Console};

use nodes::{StopNode, StopOutcome};
use state::State;

/// Chance that COUNT moves to STOP after each tick.
const STOP_PROBABILITY: f64 = 0.2;
const TICK: Duration = Duration::from_secs(1);

/// Names of the nodes in the graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, anda::NodeId)]
enum Id {
    Start,
    Count,
    Stop,
}

/// Declares the program: each node and where each of its outcomes leads. Both
/// `match`es are exhaustive, so the compiler rejects an unrouted outcome or an
/// undefined node. Nodes are built on first use.
fn node<E>(id: Id) -> Routed<State, E, Id>
where
    E: Console + Clock + Chance + 'static,
{
    match id {
        Id::Start => Routed::new(StartNode, |o| match o {
            StartOutcome::Empty | StartOutcome::Valid => Next::To(Id::Count),
            StartOutcome::Invalid => Next::To(Id::Start),
            StartOutcome::IoError => Next::End,
        }),
        Id::Count => Routed::new(
            TickNode {
                op: |n| n.checked_add(1),
                delay: TICK,
                stop_probability: STOP_PROBABILITY,
            },
            |o| match o {
                TickOutcome::Continue => Next::To(Id::Count),
                TickOutcome::Stop | TickOutcome::Overflow => Next::To(Id::Stop),
            },
        ),
        Id::Stop => Routed::new(StopNode, |StopOutcome::Done| Next::End),
    }
}

fn counter_graph<E>() -> Graph<State, E, Id>
where
    E: Console + Clock + Chance + 'static,
{
    Graph::new(Id::Start, node)
}

fn main() {
    let mut env = SystemEnv::new(io::stdin().lock());
    counter_graph().run(State::default(), &mut env);
}

#[cfg(test)]
mod tests {
    use super::*;
    use anda_shared::env::ScriptedEnv;
    use anda_shared::nodes::start::DEFAULT_START;

    #[test]
    fn full_program_counts_until_stop() {
        let mut env = ScriptedEnv::new("3\n", &[false, false, true]);
        let exit = counter_graph().run(State::default(), &mut env);
        assert_eq!(exit.last_node, Id::Stop);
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
        let exit = counter_graph().run(State::default(), &mut env);
        // start(invalid) -> start(empty) -> count -> stop
        assert_eq!(exit.steps, 4);
        assert_eq!(exit.state.count, DEFAULT_START + 1);
    }

    #[test]
    fn overflow_goes_to_stop() {
        let mut env = ScriptedEnv::new(&format!("{}\n", i64::MAX), &[]);
        let exit = counter_graph().run(State::default(), &mut env);
        assert_eq!(exit.last_node, Id::Stop);
        assert_eq!(exit.state.count, i64::MAX);
    }
}
