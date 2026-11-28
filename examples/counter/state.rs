/// Shared state passed through every node of the counter program.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct State {
    pub count: i64,
}
