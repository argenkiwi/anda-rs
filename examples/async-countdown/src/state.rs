use anda_shared::value::Value;
use serde::{Deserialize, Serialize};

/// Shared state passed through every node, saved in each checkpoint.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
