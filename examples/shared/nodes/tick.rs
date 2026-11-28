use std::time::Duration;

use anda::Node;

use crate::shared::ports::{Chance, Clock, Console};
use crate::shared::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TickOutcome {
    Continue,
    Stop,
    /// Applying `op` would overflow; the value is left unchanged.
    Overflow,
}

/// Prints the value, waits `delay`, applies `op` to it, then randomly
/// decides whether to continue or stop.
///
/// `op` is what makes one graph count and another double: the node itself is
/// the same.
pub struct TickNode {
    /// Next value from the current one, or `None` on overflow.
    pub op: fn(i64) -> Option<i64>,
    pub delay: Duration,
    /// Chance (0.0..=1.0) of returning [`TickOutcome::Stop`].
    pub stop_probability: f64,
}

impl<S: Value, E: Console + Clock + Chance> Node<S, E> for TickNode {
    type Outcome = TickOutcome;

    fn run(&mut self, mut state: S, env: &mut E) -> (S, TickOutcome) {
        env.write_line(&state.value().to_string());
        env.sleep(self.delay);
        let Some(next) = (self.op)(state.value()) else {
            env.write_line("Stopping: the next value would overflow.");
            return (state, TickOutcome::Overflow);
        };
        *state.value_mut() = next;
        let outcome = if env.roll(self.stop_probability) {
            TickOutcome::Stop
        } else {
            TickOutcome::Continue
        };
        (state, outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::env::ScriptedEnv;

    struct N(i64);
    impl Value for N {
        fn value(&self) -> i64 {
            self.0
        }
        fn value_mut(&mut self) -> &mut i64 {
            &mut self.0
        }
    }

    fn inc() -> TickNode {
        TickNode {
            op: |n| n.checked_add(1),
            delay: Duration::from_secs(1),
            stop_probability: 0.5,
        }
    }

    #[test]
    fn prints_sleeps_applies_and_stops() {
        let mut env = ScriptedEnv::new("", &[true]);
        let (state, outcome) = inc().run(N(5), &mut env);
        assert_eq!((state.0, outcome), (6, TickOutcome::Stop));
        assert_eq!(env.lines(), vec!["5"]);
        assert_eq!(env.slept, Duration::from_secs(1));
    }

    #[test]
    fn applies_and_continues() {
        let mut env = ScriptedEnv::new("", &[false]);
        let (state, outcome) = inc().run(N(5), &mut env);
        assert_eq!((state.0, outcome), (6, TickOutcome::Continue));
    }

    #[test]
    fn overflow_keeps_value_and_skips_roll() {
        // No rolls scripted: rolling would panic.
        let mut env = ScriptedEnv::new("", &[]);
        let (state, outcome) = inc().run(N(i64::MAX), &mut env);
        assert_eq!((state.0, outcome), (i64::MAX, TickOutcome::Overflow));
    }
}
