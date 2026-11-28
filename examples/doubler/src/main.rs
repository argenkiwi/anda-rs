//! Doubler program from `specs/doubler.md`.
//!
//! ```text
//!            Invalid
//!           ┌──────┐
//!           ▼      │                                Continue
//!        ┌───────┐ │                               ┌──────┐
//!        │ START ├─┘                               ▼      │
//!        └───┬───┘   ┌──────────┐   Done     ┌────────┐   │ Stop/Overflow ┌──────┐
//!            └──────►│ REMEMBER ├───────────►│ DOUBLE ├───┴──────────────►│ DIFF ├──► Done (unbound: end)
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

use anda::{BuildError, Graph, GraphBuilder};
use anda_shared::env::SystemEnv;
use anda_shared::nodes::start::{StartNode, StartOutcome};
use anda_shared::nodes::tick::{TickNode, TickOutcome};
use anda_shared::ports::{Chance, Clock, Console};

use nodes::{DiffNode, RememberNode, RememberOutcome};
use state::State;

/// Chance that DOUBLE moves to DIFF after each tick.
const STOP_PROBABILITY: f64 = 0.2;
const TICK: Duration = Duration::from_secs(1);

/// Declares the program: nodes and how their outcomes connect.
fn doubler_graph<E>() -> Result<Graph<State, E>, BuildError>
where
    E: Console + Clock + Chance + 'static,
{
    let mut g = GraphBuilder::new();

    let start = g.add("start", StartNode);
    let remember = g.add("remember", RememberNode);
    let double = g.add(
        "double",
        TickNode {
            op: |n| n.checked_mul(2),
            delay: TICK,
            stop_probability: STOP_PROBABILITY,
        },
    );
    let diff = g.add("diff", DiffNode);

    g.on(start, StartOutcome::Empty, remember)
        .on(start, StartOutcome::Valid, remember)
        .on(start, StartOutcome::Invalid, start)
        .on(remember, RememberOutcome::Done, double)
        .on(double, TickOutcome::Continue, double)
        .on(double, TickOutcome::Stop, diff)
        .on(double, TickOutcome::Overflow, diff)
        // StartOutcome::IoError and DiffOutcome::Done are unbound: the program ends.
        .entry(start);

    g.build()
}

fn main() -> Result<(), BuildError> {
    let mut env = SystemEnv::new(io::stdin().lock());
    doubler_graph()?.run(State::default(), &mut env);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anda_shared::env::ScriptedEnv;

    #[test]
    fn full_program_doubles_until_stop() {
        let mut env = ScriptedEnv::new("3\n", &[false, false, true]);
        let exit = doubler_graph().unwrap().run(State::default(), &mut env);
        assert_eq!(exit.last_node, "diff");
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
        let exit = doubler_graph().unwrap().run(State::default(), &mut env);
        assert_eq!(exit.state.current, -20);
        assert!(env.output.ends_with("-20 - -5 = -15\n"));
    }

    #[test]
    fn overflow_goes_to_diff() {
        let start = i64::MAX / 2 + 1; // 2^62: doubling once overflows
        let mut env = ScriptedEnv::new(&format!("{start}\n"), &[]);
        let exit = doubler_graph().unwrap().run(State::default(), &mut env);
        assert_eq!(exit.last_node, "diff");
        assert_eq!(exit.state.current, start);
        assert!(env.output.ends_with(&format!("{start} - {start} = 0\n")));
    }
}
