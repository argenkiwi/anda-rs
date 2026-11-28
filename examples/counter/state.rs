use crate::shared::value::Value;

/// Shared state passed through every node of the counter program.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct State {
    pub count: i64,
}

impl Value for State {
    fn value(&self) -> i64 {
        self.count
    }

    fn value_mut(&mut self) -> &mut i64 {
        &mut self.count
    }
}
