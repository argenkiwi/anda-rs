//! Code shared by the example programs, grouped by role:
//!
//! - [`ports`]: effect traits nodes depend on.
//! - [`env`]: implementations of those ports (real and scripted).
//! - [`nodes`]: reusable nodes. A graph-local node is promoted here only
//!   when a second graph needs it.
//! - [`value`]: the value type the shared nodes operate on.
//!
//! Each example includes this module with
//! `#[path = "../shared/mod.rs"] mod shared;`, so its tests run once per
//! example.

pub mod env;
pub mod nodes;
pub mod ports;
pub mod value;
