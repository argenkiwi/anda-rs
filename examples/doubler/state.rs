use crate::shared::value::Value;

/// State of the doubler program. Shared nodes only see `current` (through
/// [`Value`]); `original` is doubler-only state.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct State {
    /// The number entered at the start.
    pub original: i64,
    /// The number being doubled.
    pub current: i64,
}

impl Value for State {
    fn value(&self) -> i64 {
        self.current
    }

    fn value_mut(&mut self) -> &mut i64 {
        &mut self.current
    }
}
