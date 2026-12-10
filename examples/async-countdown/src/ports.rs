//! Async effect traits (ports) of this graph. The sync ones (`Console`) come
//! from `anda-shared`.
//!
//! Like `anda::AsyncNode`, these use `async fn` and so return futures that
//! aren't `Send`: the graph runs on a current-thread runtime.

use std::io;
use std::time::Duration;

use anda::StepResult;

use crate::Id;
use crate::state::State;

#[allow(async_fn_in_trait)]
pub trait AsyncClock {
    async fn sleep(&mut self, duration: Duration);
}

/// Where the program's position is saved between nodes.
#[allow(async_fn_in_trait)]
pub trait Checkpoints {
    /// Saves where the program goes next, or forgets the checkpoint once it
    /// has ended.
    async fn save(&mut self, result: &StepResult<State, Id>) -> io::Result<()>;
}
