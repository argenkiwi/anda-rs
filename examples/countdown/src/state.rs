use anda_shared::value::Value;

/// Shared state passed through every node of the countdown program.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct State {
    pub remaining: i64,
}

impl Value for State {
    fn value(&self) -> i64 {
        self.remaining
    }

    fn value_mut(&mut self) -> &mut i64 {
        &mut self.remaining
    }
}
