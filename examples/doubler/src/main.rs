//! Entry point: builds the environment and runs the graph.

use std::io;

use anda_shared::env::SystemEnv;
use doubler::{State, doubler_graph};

fn main() {
    let mut env = SystemEnv::new(io::stdin().lock());
    doubler_graph().run(State::default(), &mut env);
}
