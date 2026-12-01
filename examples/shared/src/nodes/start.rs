use anda::Node;

use crate::ports::Console;
use crate::value::Value;

/// Starting value used when the user enters nothing.
pub const DEFAULT_START: i64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, anda::Outcome)]
pub enum StartOutcome {
    /// Input was empty; value set to the default.
    Empty,
    /// Input was a valid number; value set to it.
    Valid,
    /// Input wasn't a number.
    Invalid,
    /// Reading input failed.
    IoError,
}

/// Prompts for the starting number.
pub struct StartNode;

impl<S: Value, E: Console> Node<S, E> for StartNode {
    type Outcome = StartOutcome;

    fn run(&mut self, mut state: S, console: &mut E) -> (S, StartOutcome) {
        console.write(&format!("Enter a starting number [{DEFAULT_START}]: "));

        let line = match console.read_line() {
            Ok(line) => line,
            Err(e) => {
                console.write_line(&format!("Failed to read input: {e}"));
                return (state, StartOutcome::IoError);
            }
        };

        let text = line.trim();
        if text.is_empty() {
            *state.value_mut() = DEFAULT_START;
            return (state, StartOutcome::Empty);
        }
        match text.parse::<i64>() {
            Ok(n) => {
                *state.value_mut() = n;
                (state, StartOutcome::Valid)
            }
            Err(_) => {
                console.write_line(&format!(
                    "'{text}' is not a valid number, please try again."
                ));
                (state, StartOutcome::Invalid)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::ScriptedEnv;
    use anda::{Graph, Next, Routed};

    #[derive(Debug, Default)]
    struct N(i64);
    impl Value for N {
        fn value(&self) -> i64 {
            self.0
        }
        fn value_mut(&mut self) -> &mut i64 {
            &mut self.0
        }
    }

    fn start_with(input: &str, state: N) -> (N, StartOutcome, ScriptedEnv) {
        let mut env = ScriptedEnv::new(input, &[]);
        let (state, outcome) = StartNode.run(state, &mut env);
        (state, outcome, env)
    }

    #[test]
    fn empty_input_uses_default() {
        let (state, outcome, _) = start_with("\n", N(42));
        assert_eq!(outcome, StartOutcome::Empty);
        assert_eq!(state.value(), DEFAULT_START);
    }

    #[test]
    fn end_of_input_uses_default() {
        let (state, outcome, _) = start_with("", N(42));
        assert_eq!(outcome, StartOutcome::Empty);
        assert_eq!(state.value(), DEFAULT_START);
    }

    #[test]
    fn valid_input_sets_value() {
        let (state, outcome, env) = start_with("  -7 \n", N::default());
        assert_eq!(outcome, StartOutcome::Valid);
        assert_eq!(state.value(), -7);
        assert_eq!(env.output, "Enter a starting number [0]: ");
    }

    #[test]
    fn invalid_input_reprompts_until_valid() {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, anda::NodeId)]
        enum Id {
            Start,
        }
        fn node(_: Id) -> Routed<N, ScriptedEnv, Id> {
            Routed::new(StartNode, |o| match o {
                StartOutcome::Invalid => Next::To(Id::Start),
                StartOutcome::Empty | StartOutcome::Valid | StartOutcome::IoError => Next::End,
            })
        }
        let mut env = ScriptedEnv::new("abc\n1.5\n12\n", &[]);
        let exit = Graph::new(Id::Start, node).run(N::default(), &mut env);
        assert_eq!(exit.outcome, "Valid");
        assert_eq!(exit.state.value(), 12);
        assert_eq!(exit.steps, 3);
        assert!(env.output.contains("'abc' is not a valid number"));
        assert!(env.output.contains("'1.5' is not a valid number"));
    }
}
