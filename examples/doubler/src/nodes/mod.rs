//! Nodes that only the doubler graph uses.

mod diff;
mod remember;

pub use diff::{DiffNode, DiffOutcome};
pub use remember::{RememberNode, RememberOutcome};
