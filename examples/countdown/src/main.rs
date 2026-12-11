//! Entry point: builds the environment and runs the graph. Run with
//! `--diagram` to print the graph as a Mermaid flowchart generated from the
//! real routing (see [`anda::Graph::describe`]).

use std::io;

use anda_shared::env::SystemEnv;
use countdown::{State, countdown_graph};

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
