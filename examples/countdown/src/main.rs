//! Countdown program from `specs/countdown.md`.
//!
//! ```text
//!            Invalid
//!           ┌──────┐
//!           ▼      │      Continue
//!        ┌───────┐ │     ┌──────┐
//!        │ START ├─┘     ▼      │
//!        └───┬───┘   ┌──────┐   │ Done
//!            └──────►│ STEP ├───┴──────► (unbound: end)
//!       Valid/Empty  └──────┘
//! ```
//!
//! START comes from the `anda-shared` crate (`examples/shared`); STEP is
//! countdown-only.

mod nodes;
mod state;

use std::io;
use std::time::Duration;

use anda::{BuildError, Graph, GraphBuilder};
use anda_shared::env::SystemEnv;
use anda_shared::nodes::start::{StartNode, StartOutcome};
use anda_shared::ports::{Clock, Console};

use nodes::{StepNode, StepOutcome};
use state::State;

const TICK: Duration = Duration::from_secs(1);

/// Declares the program: nodes and how their outcomes connect.
fn countdown_graph<E>() -> Result<Graph<State, E>, BuildError>
where
    E: Console + Clock + 'static,
{
    let mut g = GraphBuilder::new();

    let start = g.add("start", StartNode);
    let step = g.add("step", StepNode { delay: TICK });

    g.on(start, StartOutcome::Empty, step)
        .on(start, StartOutcome::Valid, step)
        .on(start, StartOutcome::Invalid, start)
        .on(step, StepOutcome::Continue, step)
        // StartOutcome::IoError and StepOutcome::Done are unbound: the program ends.
        .entry(start);

    g.build()
}

fn main() -> Result<(), BuildError> {
    let mut env = SystemEnv::new(io::stdin().lock());
    countdown_graph()?.run(State::default(), &mut env);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anda_shared::env::ScriptedEnv;

    #[test]
    fn counts_down_to_zero_and_stops() {
        let mut env = ScriptedEnv::new("3\n", &[]);
        let exit = countdown_graph().unwrap().run(State::default(), &mut env);
        assert_eq!(exit.last_node, "step");
        assert_eq!(exit.outcome, "Done");
        assert_eq!(exit.state.remaining, 0);
        assert_eq!(exit.steps, 5); // start + steps for 3, 2, 1, 0
        // Scripted input isn't echoed: the "3" after the prompt is the first step.
        assert_eq!(
            env.lines(),
            vec!["Enter a starting number [0]: 3", "2", "1", "0"]
        );
        assert_eq!(env.slept, TICK * 3);
    }

    #[test]
    fn empty_input_starts_and_finishes_at_zero() {
        let mut env = ScriptedEnv::new("\n", &[]);
        let exit = countdown_graph().unwrap().run(State::default(), &mut env);
        assert_eq!(exit.steps, 2); // start + step(0)
        assert_eq!(env.slept, Duration::ZERO);
    }

    #[test]
    fn invalid_input_reprompts() {
        let mut env = ScriptedEnv::new("nope\n1\n", &[]);
        let exit = countdown_graph().unwrap().run(State::default(), &mut env);
        // start(invalid) -> start(valid) -> step(1) -> step(0)
        assert_eq!(exit.steps, 4);
        assert_eq!(exit.state.remaining, 0);
    }

    #[test]
    fn negative_start_stops_immediately() {
        let mut env = ScriptedEnv::new("-5\n", &[]);
        let exit = countdown_graph().unwrap().run(State::default(), &mut env);
        assert_eq!(exit.steps, 2);
        assert_eq!(exit.state.remaining, -5);
    }
}
