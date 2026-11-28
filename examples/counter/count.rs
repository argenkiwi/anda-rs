use std::thread;
use std::time::Duration;

use nodo::Node;

use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CountOutcome {
    Continue,
    Stop,
}

/// Prints the count, waits `delay`, increments, then randomly decides
/// whether to continue or stop.
pub struct CountNode {
    pub delay: Duration,
    /// Chance (0.0..=1.0) of returning [`CountOutcome::Stop`].
    pub stop_probability: f64,
}

impl Node<State> for CountNode {
    type Outcome = CountOutcome;

    fn run(&mut self, mut state: State) -> (State, CountOutcome) {
        println!("{}", state.count);
        thread::sleep(self.delay);
        state.count += 1;
        let outcome = if rand::random_bool(self.stop_probability) {
            CountOutcome::Stop
        } else {
            CountOutcome::Continue
        };
        (state, outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count_node(stop_probability: f64) -> CountNode {
        CountNode {
            delay: Duration::ZERO,
            stop_probability,
        }
    }

    #[test]
    fn increments_and_stops() {
        let (state, outcome) = count_node(1.0).run(State { count: 5 });
        assert_eq!((state.count, outcome), (6, CountOutcome::Stop));
    }

    #[test]
    fn increments_and_continues() {
        let (state, outcome) = count_node(0.0).run(State { count: 5 });
        assert_eq!((state.count, outcome), (6, CountOutcome::Continue));
    }
}
