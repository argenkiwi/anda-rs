use anda::Node;

use crate::shared::ports::Console;
use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StopOutcome {
    Done,
}

/// Displays the final count. Its only outcome is meant to be left unbound,
/// which ends the program.
pub struct StopNode;

impl<E: Console> Node<State, E> for StopNode {
    type Outcome = StopOutcome;

    fn run(&mut self, state: State, console: &mut E) -> (State, StopOutcome) {
        console.write_line(&format!("Final count: {}", state.count));
        (state, StopOutcome::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::env::ScriptedEnv;

    #[test]
    fn prints_final_count_and_is_done() {
        let mut env = ScriptedEnv::new("", &[]);
        let (state, outcome) = StopNode.run(State { count: 9 }, &mut env);
        assert_eq!(state.count, 9);
        assert_eq!(outcome, StopOutcome::Done);
        assert_eq!(env.lines(), vec!["Final count: 9"]);
    }
}
