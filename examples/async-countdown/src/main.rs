//! Entry point: checkpoints the countdown to a file after every node, so an
//! interrupted run (Ctrl-C) carries on where it left off. Run with
//! `--diagram` to print the graph as a Mermaid flowchart.

use anda::{Interrupted, Resumed};
use async_countdown::env::TokioEnv;
use async_countdown::{State, countdown_graph, save};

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
