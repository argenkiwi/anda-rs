use std::time::Duration;

use anda::Node;
use anda_shared::ports::{Clock, Console};
use anda_shared::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepOutcome {
    /// Counted down by one; more to go.
    Continue,
    /// Reached zero (or started at or below it). Meant to be left unbound,
    /// which ends the program.
    Done,
}

/// Prints the remaining value. At zero or below it is done; otherwise it
/// waits `delay` and decrements.
pub struct StepNode {
    pub delay: Duration,
}

impl<S: Value, E: Console + Clock> Node<S, E> for StepNode {
    type Outcome = StepOutcome;

    fn run(&mut self, mut state: S, env: &mut E) -> (S, StepOutcome) {
        env.write_line(&state.value().to_string());
        if state.value() <= 0 {
            return (state, StepOutcome::Done);
        }
        env.sleep(self.delay);
        *state.value_mut() -= 1;
        (state, StepOutcome::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;
    use anda_shared::env::ScriptedEnv;

    const DELAY: Duration = Duration::from_secs(1);

    #[test]
    fn positive_prints_sleeps_and_decrements() {
        let mut env = ScriptedEnv::new("", &[]);
        let (state, outcome) = StepNode { delay: DELAY }.run(State { remaining: 2 }, &mut env);
        assert_eq!((state.remaining, outcome), (1, StepOutcome::Continue));
        assert_eq!(env.lines(), vec!["2"]);
        assert_eq!(env.slept, DELAY);
    }

    #[test]
    fn zero_is_printed_then_done_without_sleeping() {
        let mut env = ScriptedEnv::new("", &[]);
        let (state, outcome) = StepNode { delay: DELAY }.run(State { remaining: 0 }, &mut env);
        assert_eq!((state.remaining, outcome), (0, StepOutcome::Done));
        assert_eq!(env.lines(), vec!["0"]);
        assert_eq!(env.slept, Duration::ZERO);
    }

    #[test]
    fn negative_is_done_and_unchanged() {
        let mut env = ScriptedEnv::new("", &[]);
        let (state, outcome) = StepNode { delay: DELAY }.run(
            State {
                remaining: i64::MIN,
            },
            &mut env,
        );
        assert_eq!((state.remaining, outcome), (i64::MIN, StepOutcome::Done));
    }
}
