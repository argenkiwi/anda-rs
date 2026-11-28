use std::io::{self, BufRead, Write};

use nodo::Node;

use crate::state::State;

/// Starting count used when the user enters nothing.
pub const DEFAULT_START: i64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartOutcome {
    /// Input was empty; count set to the default.
    Empty,
    /// Input was a valid number; count set to it.
    Valid,
    /// Input wasn't a number.
    Invalid,
    /// Reading input failed.
    IoError,
}

/// Prompts for the starting number.
pub struct StartNode {
    input: Box<dyn BufRead>,
}

impl StartNode {
    pub fn new(input: impl BufRead + 'static) -> Self {
        Self {
            input: Box::new(input),
        }
    }
}

impl Node<State> for StartNode {
    type Outcome = StartOutcome;

    fn run(&mut self, mut state: State) -> (State, StartOutcome) {
        print!("Enter a starting number [{DEFAULT_START}]: ");
        let _ = io::stdout().flush();

        let mut line = String::new();
        if let Err(e) = self.input.read_line(&mut line) {
            eprintln!("Failed to read input: {e}");
            return (state, StartOutcome::IoError);
        }

        let text = line.trim();
        if text.is_empty() {
            state.count = DEFAULT_START;
            return (state, StartOutcome::Empty);
        }
        match text.parse::<i64>() {
            Ok(n) => {
                state.count = n;
                (state, StartOutcome::Valid)
            }
            Err(_) => {
                println!("'{text}' is not a valid number, please try again.");
                (state, StartOutcome::Invalid)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodo::GraphBuilder;
    use std::io::Cursor;

    fn start_with(input: &str) -> StartNode {
        StartNode::new(Cursor::new(input.to_owned()))
    }

    #[test]
    fn empty_input_uses_default() {
        let (state, outcome) = start_with("\n").run(State { count: 42 });
        assert_eq!(outcome, StartOutcome::Empty);
        assert_eq!(state.count, DEFAULT_START);
    }

    #[test]
    fn end_of_input_uses_default() {
        let (state, outcome) = start_with("").run(State { count: 42 });
        assert_eq!(outcome, StartOutcome::Empty);
        assert_eq!(state.count, DEFAULT_START);
    }

    #[test]
    fn valid_input_sets_count() {
        let (state, outcome) = start_with("  -7 \n").run(State::default());
        assert_eq!(outcome, StartOutcome::Valid);
        assert_eq!(state.count, -7);
    }

    #[test]
    fn invalid_input_reprompts_until_valid() {
        let mut g = GraphBuilder::new();
        let start = g.add("start", start_with("abc\n1.5\n12\n"));
        g.on(start, StartOutcome::Invalid, start).entry(start);
        let exit = g.build().unwrap().run(State::default());
        assert_eq!(exit.outcome, "Valid");
        assert_eq!(exit.state.count, 12);
        assert_eq!(exit.steps, 3);
    }
}
