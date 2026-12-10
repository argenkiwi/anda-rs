//! Async countdown program from `specs/async-countdown.md`: the countdown
//! graph with an async STEP node, checkpointed to a file after every node so
//! an interrupted run (Ctrl-C) carries on where it left off.
//!
//! Run with `--diagram` to print the graph as a Mermaid flowchart.
//!
//! START is the sync node from `anda-shared`, joined through
//! [`AsyncRouted::sync`]. The graph's futures aren't `Send`, so it runs on a
//! current-thread tokio runtime.

mod env;
mod nodes;
mod ports;
mod state;

use std::io;
use std::ops::ControlFlow;
use std::time::Duration;

use anda::{AsyncGraph, AsyncRouted, Interrupted, Next, Resumed, StepResult};
use anda_shared::nodes::start::{StartNode, StartOutcome};
use anda_shared::ports::Console;
use serde::{Deserialize, Serialize};

use env::TokioEnv;
use nodes::{StepNode, StepOutcome};
use ports::{AsyncClock, Checkpoints};
use state::State;

const TICK: Duration = Duration::from_secs(1);

/// Names of the nodes in the graph. Serialisable, as part of a checkpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, anda::NodeId, Serialize, Deserialize)]
pub enum Id {
    Start,
    Step,
}

/// Declares the program, exactly like the sync countdown's.
fn node<E>(id: Id) -> AsyncRouted<State, E, Id>
where
    E: Console + AsyncClock + 'static,
{
    match id {
        Id::Start => AsyncRouted::sync(StartNode, |o| match o {
            StartOutcome::Empty | StartOutcome::Valid => Next::To(Id::Step),
            StartOutcome::Invalid => Next::To(Id::Start),
            StartOutcome::IoError => Next::End,
        }),
        Id::Step => AsyncRouted::new(StepNode { delay: TICK }, |o| match o {
            StepOutcome::Continue => Next::To(Id::Step),
            StepOutcome::Done => Next::End,
        }),
    }
}

fn countdown_graph<E>() -> AsyncGraph<State, E, Id>
where
    E: Console + AsyncClock + 'static,
{
    AsyncGraph::new(Id::Start, node)
}

/// `resume`'s `on_step`: awaits the checkpoint write, and stops the run if it
/// fails.
async fn save<E: Checkpoints>(
    result: &StepResult<State, Id>,
    env: &mut E,
) -> io::Result<ControlFlow<()>> {
    env.save(result).await?;
    Ok(ControlFlow::Continue(()))
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if std::env::args().any(|a| a == "--diagram") {
        print!("{}", countdown_graph::<TokioEnv>().describe().to_mermaid());
        return;
    }
    let path = std::env::temp_dir().join("anda-async-countdown.json");
    let mut env = TokioEnv::new(path.clone());
    let mut graph = countdown_graph();
    let start = match env.load().await {
        Ok(Some(cursor)) => {
            println!(
                "Resuming at {} (delete {} to start over)",
                cursor.state.remaining,
                path.display()
            );
            cursor
        }
        Ok(None) => graph.cursor(State::default()),
        Err(e) => {
            eprintln!("Ignoring an unreadable checkpoint: {e}");
            graph.cursor(State::default())
        }
    };
    match graph.resume(start, &mut env, None, save).await {
        Ok(Resumed::Done(_)) => {}
        Ok(Resumed::Paused(_)) => unreachable!("no max_steps, and save never breaks"),
        Err(Interrupted { result, error }) => {
            eprintln!("Couldn't save a checkpoint ({error}) after {result:?}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use env::TestEnv;

    #[test]
    fn diagram_matches_routing_and_graph_is_valid() {
        let description = countdown_graph::<TestEnv>().describe();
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

    #[tokio::test]
    async fn counts_down_saving_a_checkpoint_after_every_node() {
        let mut env = TestEnv::new("3\n");
        let mut g = countdown_graph();
        let start = g.cursor(State::default());
        let Ok(Resumed::Done(exit)) = g.resume(start, &mut env, None, save).await else {
            panic!("expected Done");
        };
        assert_eq!((exit.outcome.as_str(), exit.state.remaining), ("Done", 0));
        assert_eq!(exit.steps, 5); // start + steps for 3, 2, 1, 0
        assert_eq!(
            env.scripted.lines(),
            vec!["Enter a starting number [0]: 3", "2", "1", "0"]
        );
        assert_eq!(env.scripted.slept, TICK * 3);
        assert_eq!(env.saved, None, "the checkpoint is cleared at the end");
    }

    #[tokio::test]
    async fn a_killed_run_resumes_from_its_checkpoint() {
        let mut env = TestEnv::new("3\n");
        let mut g = countdown_graph();
        let start = g.cursor(State::default());
        // start + step(3), then the process is killed.
        let Ok(Resumed::Paused(_)) = g.resume(start, &mut env, Some(2), save).await else {
            panic!("expected a pause");
        };
        drop(g);
        let saved = env.saved.clone().expect("a checkpoint");
        assert_eq!((saved.node, saved.state.remaining), (Id::Step, 2));

        let Ok(Resumed::Done(exit)) = countdown_graph().resume(saved, &mut env, None, save).await
        else {
            panic!("expected Done");
        };
        let mut fresh = TestEnv::new("3\n");
        assert_eq!(
            exit,
            countdown_graph().run(State::default(), &mut fresh).await
        );
        assert_eq!(env.scripted.lines(), fresh.scripted.lines());
    }

    #[tokio::test]
    async fn a_failed_checkpoint_stops_with_the_unsaved_step() {
        let mut env = TestEnv::new("3\n");
        env.quota = Some(2); // after start and step(3)
        let mut g = countdown_graph();
        let start = g.cursor(State::default());
        let Err(Interrupted { result, error }) = g.resume(start, &mut env, None, save).await else {
            panic!("expected an interruption");
        };
        assert_eq!(error.to_string(), "storage unavailable");
        let StepResult::Next { cursor, .. } = result else {
            panic!("expected Next");
        };
        // step(2) ran; its checkpoint (at 1) wasn't saved, the one at 2 was.
        assert_eq!(cursor.state.remaining, 1);
        assert_eq!(env.saved.map(|c| c.state.remaining), Some(2));
    }
}
