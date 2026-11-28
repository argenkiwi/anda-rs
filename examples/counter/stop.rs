use nodo::Node;

use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StopOutcome {
    Done,
}

/// Displays the final count. Its only outcome is meant to be left unbound,
/// which ends the program.
pub struct StopNode;

impl Node<State> for StopNode {
    type Outcome = StopOutcome;

    fn run(&mut self, state: State) -> (State, StopOutcome) {
        println!("Final count: {}", state.count);
        (state, StopOutcome::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_state_through_and_is_done() {
        let (state, outcome) = StopNode.run(State { count: 9 });
        assert_eq!(state.count, 9);
        assert_eq!(outcome, StopOutcome::Done);
    }
}
