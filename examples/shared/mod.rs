//! Nodes, state capabilities and effect traits shared by the example
//! programs. Each example includes this module with
//! `#[path = "../shared/mod.rs"] mod shared;`, so its tests run once per
//! example.

pub mod env;
pub mod start;
pub mod tick;
pub mod value;
