//! Nodes that only the async countdown graph uses.

use std::time::Duration;

use anda::AsyncNode;
use anda_shared::ports::Console;
use anda_shared::value::Value;

use crate::ports::AsyncClock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, anda::Outcome)]
pub enum StepOutcome {
    /// Counted down by one; more to go.
    Continue,
    /// Reached zero (or started at or below it). Meant to be routed to
    /// `Next::End`.
    Done,
}

/// Prints the remaining value. At zero or below it is done; otherwise it
/// awaits `delay` and decrements.
pub struct StepNode {
    pub delay: Duration,
}

impl<S: Value, E: Console + AsyncClock> AsyncNode<S, E> for StepNode {
    type Outcome = StepOutcome;

    async fn run(&mut self, mut state: S, env: &mut E) -> (S, StepOutcome) {
        env.write_line(&state.value().to_string());
        if state.value() <= 0 {
            return (state, StepOutcome::Done);
        }
        env.sleep(self.delay).await;
        *state.value_mut() -= 1;
        (state, StepOutcome::Continue)
    }
}
