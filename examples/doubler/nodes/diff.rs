use anda::Node;

use crate::shared::ports::Console;
use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiffOutcome {
    Done,
}

/// Prints the difference between the final and the original number. Its only
/// outcome is meant to be left unbound, which ends the program.
pub struct DiffNode;

impl<E: Console> Node<State, E> for DiffNode {
    type Outcome = DiffOutcome;

    fn run(&mut self, state: State, console: &mut E) -> (State, DiffOutcome) {
        // Doubling keeps the sign and never shrinks the magnitude, so this
        // can't overflow.
        let diff = state.current - state.original;
        console.write_line(&format!(
            "{} - {} = {diff}",
            state.current, state.original
        ));
        (state, DiffOutcome::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::env::ScriptedEnv;

    #[test]
    fn prints_difference_and_is_done() {
        let mut env = ScriptedEnv::new("", &[]);
        let state = State {
            original: 3,
            current: 24,
        };
        let (_, outcome) = DiffNode.run(state, &mut env);
        assert_eq!(outcome, DiffOutcome::Done);
        assert_eq!(env.lines(), vec!["24 - 3 = 21"]);
    }
}
