//! Doubler program from `specs/doubler.md`.
//!
//! ```text
//!            Invalid
//!           ┌──────┐
//!           ▼      │                                Continue
//!        ┌───────┐ │                               ┌──────┐
//!        │ START ├─┘                               ▼      │
//!        └───┬───┘   ┌──────────┐   Done     ┌────────┐   │ Stop/Overflow ┌──────┐
//!            └──────►│ REMEMBER ├───────────►│ DOUBLE ├───┴──────────────►│ DIFF ├──► Done (end)
//!       Valid/Empty  └──────────┘            └────────┘                   └──────┘
//! ```
//!
//! START and DOUBLE reuse the counter's nodes (the `anda-shared` crate, `examples/shared`); DOUBLE is
//! a [`TickNode`] whose operation is "multiply by two". REMEMBER and DIFF
//! are doubler-only and work on the doubler-only `original` field.

mod nodes;
mod state;

use std::io;
use std::time::Duration;

use anda::{Graph, Next, Routed};
use anda_shared::env::SystemEnv;
use anda_shared::nodes::start::{StartNode, StartOutcome};
use anda_shared::nodes::tick::{TickNode, TickOutcome};
use anda_shared::ports::{Chance, Clock, Console};

use nodes::{DiffNode, DiffOutcome, RememberNode, RememberOutcome};
use state::State;

/// Chance that DOUBLE moves to DIFF after each tick.
const STOP_PROBABILITY: f64 = 0.2;
const TICK: Duration = Duration::from_secs(1);

/// Names of the nodes in the graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, anda::NodeId)]
enum Id {
    Start,
    Remember,
    Double,
    Diff,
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
            StartOutcome::Empty | StartOutcome::Valid => Next::To(Id::Remember),
            StartOutcome::Invalid => Next::To(Id::Start),
            StartOutcome::IoError => Next::End,
        }),
        Id::Remember => Routed::new(RememberNode, |RememberOutcome::Done| Next::To(Id::Double)),
        Id::Double => Routed::new(
            TickNode {
                op: |n| n.checked_mul(2),
                delay: TICK,
                stop_probability: STOP_PROBABILITY,
            },
            |o| match o {
                TickOutcome::Continue => Next::To(Id::Double),
                TickOutcome::Stop | TickOutcome::Overflow => Next::To(Id::Diff),
            },
        ),
        Id::Diff => Routed::new(DiffNode, |DiffOutcome::Done| Next::End),
    }
}

fn doubler_graph<E>() -> Graph<State, E, Id>
where
    E: Console + Clock + Chance + 'static,
{
    Graph::new(Id::Start, node)
}

fn main() {
    let mut env = SystemEnv::new(io::stdin().lock());
    doubler_graph().run(State::default(), &mut env);
}

#[cfg(test)]
mod tests {
    use super::*;
    use anda_shared::env::ScriptedEnv;

    #[test]
    fn full_program_doubles_until_stop() {
        let mut env = ScriptedEnv::new("3\n", &[false, false, true]);
        let exit = doubler_graph().run(State::default(), &mut env);
        assert_eq!(exit.last_node, Id::Diff);
        assert_eq!(exit.outcome, "Done");
        assert_eq!(
            exit.state,
            State {
                original: 3,
                current: 24
            }
        );
        assert_eq!(exit.steps, 6); // start + remember + 3 doubles + diff
        // Scripted input isn't echoed: the "3" after the prompt is the first tick.
        assert_eq!(
            env.lines(),
            vec!["Enter a starting number [0]: 3", "6", "12", "24 - 3 = 21"]
        );
    }

    #[test]
    fn negative_numbers_diverge_downwards() {
        let mut env = ScriptedEnv::new("-5\n", &[false, true]);
        let exit = doubler_graph().run(State::default(), &mut env);
        assert_eq!(exit.state.current, -20);
        assert!(env.output.ends_with("-20 - -5 = -15\n"));
    }

    #[test]
    fn overflow_goes_to_diff() {
        let start = i64::MAX / 2 + 1; // 2^62: doubling once overflows
        let mut env = ScriptedEnv::new(&format!("{start}\n"), &[]);
        let exit = doubler_graph().run(State::default(), &mut env);
        assert_eq!(exit.last_node, Id::Diff);
        assert_eq!(exit.state.current, start);
        assert!(env.output.ends_with(&format!("{start} - {start} = 0\n")));
    }
}
