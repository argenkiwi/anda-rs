//! Code shared by the example graphs, grouped by role:
//!
//! - [`ports`]: effect traits nodes depend on.
//! - [`env`]: implementations of those ports (real and scripted).
//! - [`nodes`]: reusable nodes. A graph-local node is promoted here only
//!   when a second graph needs it.
//! - [`value`]: the state capability the shared nodes operate on.

pub mod env;
pub mod nodes;
pub mod ports;
pub mod value;
