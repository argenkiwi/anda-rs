//! Countdown program from `specs/countdown.md`.
//!
//! Run with `--diagram` to print the graph as a Mermaid flowchart generated
//! from the real routing (see [`Graph::describe`]).
//!
//! START comes from the `anda-shared` crate (`examples/shared`); STEP is
//! countdown-only.

mod nodes;
mod state;

use std::io;
use std::time::Duration;

use anda::{Graph, Next, Routed};
use anda_shared::env::SystemEnv;
use anda_shared::nodes::start::{StartNode, StartOutcome};
use anda_shared::ports::{Clock, Console};

use nodes::{StepNode, StepOutcome};
use state::State;

const TICK: Duration = Duration::from_secs(1);

/// Names of the nodes in the graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, anda::NodeId)]
enum Id {
    Start,
    Step,
}

/// Declares the program: each node and where each of its outcomes leads. Both
/// `match`es are exhaustive, so the compiler rejects an unrouted outcome or an
/// undefined node. Nodes are built on first use.
fn node<E>(id: Id) -> Routed<State, E, Id>
where
    E: Console + Clock + 'static,
{
    match id {
        Id::Start => Routed::new(StartNode, |o| match o {
            StartOutcome::Empty | StartOutcome::Valid => Next::To(Id::Step),
            StartOutcome::Invalid => Next::To(Id::Start),
            StartOutcome::IoError => Next::End,
        }),
        Id::Step => Routed::new(StepNode { delay: TICK }, |o| match o {
            StepOutcome::Continue => Next::To(Id::Step),
            StepOutcome::Done => Next::End,
        }),
    }
}

fn countdown_graph<E>() -> Graph<State, E, Id>
where
    E: Console + Clock + 'static,
{
    Graph::new(Id::Start, node)
}

fn main() {
    if std::env::args().any(|a| a == "--diagram") {
        print!(
            "{}",
            countdown_graph::<SystemEnv<io::StdinLock<'static>>>()
                .describe()
                .to_mermaid()
        );
        return;
    }
    let mut env = SystemEnv::new(io::stdin().lock());
    countdown_graph().run(State::default(), &mut env);
}

#[cfg(test)]
mod tests {
    use super::*;
    use anda_shared::env::ScriptedEnv;

    #[test]
    fn diagram_matches_routing_and_graph_is_valid() {
        let description = countdown_graph::<ScriptedEnv>().describe();
        assert_eq!(description.validate(), vec![]);
        assert_eq!(
            description.to_mermaid(),
            "flowchart TD\n\
             \x20   anda_entry(( )) --> n0\n\
             \x20   n0[\"Start\"]\n\
             \x20   n1[\"Step\"]\n\
             \x20   n0 -->|\"Empty / Valid\"| n1\n\
             \x20   n0 -->|\"Invalid\"| n0\n\
             \x20   n0 -->|\"IoError\"| anda_end\n\
             \x20   n1 -->|\"Continue\"| n1\n\
             \x20   n1 -->|\"Done\"| anda_end\n\
             \x20   anda_end([end])\n"
        );
    }

    #[test]
    fn counts_down_to_zero_and_stops() {
        let mut env = ScriptedEnv::new("3\n", &[]);
        let exit = countdown_graph().run(State::default(), &mut env);
        assert_eq!(exit.last_node, Id::Step);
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
    fn interrupted_run_resumes_on_a_new_graph() {
        use anda::Resumed;
        use std::ops::ControlFlow;
        let go = |_: &_, _: &mut _| ControlFlow::Continue(());

        let mut env = ScriptedEnv::new("3\n", &[]);
        let mut g = countdown_graph();
        // start + step(3), then the worker is evicted.
        let Resumed::Paused(saved) = g.resume(g.cursor(State::default()), &mut env, Some(2), go)
        else {
            panic!("expected a pause");
        };
        assert_eq!(
            (saved.node, saved.state.remaining, saved.steps),
            (Id::Step, 2, 2)
        );

        let Resumed::Done(exit) = countdown_graph().resume(saved, &mut env, None, go) else {
            panic!("expected Done");
        };
        let mut fresh = ScriptedEnv::new("3\n", &[]);
        assert_eq!(exit, countdown_graph().run(State::default(), &mut fresh));
        assert_eq!(env.lines(), fresh.lines());
        assert_eq!(env.slept, fresh.slept);
    }

    #[test]
    fn empty_input_starts_and_finishes_at_zero() {
        let mut env = ScriptedEnv::new("\n", &[]);
        let exit = countdown_graph().run(State::default(), &mut env);
        assert_eq!(exit.steps, 2); // start + step(0)
        assert_eq!(env.slept, Duration::ZERO);
    }

    #[test]
    fn invalid_input_reprompts() {
        let mut env = ScriptedEnv::new("nope\n1\n", &[]);
        let exit = countdown_graph().run(State::default(), &mut env);
        // start(invalid) -> start(valid) -> step(1) -> step(0)
        assert_eq!(exit.steps, 4);
        assert_eq!(exit.state.remaining, 0);
    }

    #[test]
    fn negative_start_stops_immediately() {
        let mut env = ScriptedEnv::new("-5\n", &[]);
        let exit = countdown_graph().run(State::default(), &mut env);
        assert_eq!(exit.steps, 2);
        assert_eq!(exit.state.remaining, -5);
    }
}
