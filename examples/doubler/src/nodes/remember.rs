use anda::Node;

use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, anda::Outcome)]
pub enum RememberOutcome {
    Done,
}

/// Records the entered number as `original` before doubling starts. Pure:
/// works with any environment.
pub struct RememberNode;

impl<E> Node<State, E> for RememberNode {
    type Outcome = RememberOutcome;

    fn run(&mut self, mut state: State, _: &mut E) -> (State, RememberOutcome) {
        state.original = state.current;
        (state, RememberOutcome::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_current_into_original() {
        let state = State {
            original: 0,
            current: 7,
        };
        let (state, outcome) = RememberNode.run(state, &mut ());
        assert_eq!((state.original, state.current), (7, 7));
        assert_eq!(outcome, RememberOutcome::Done);
    }
}
