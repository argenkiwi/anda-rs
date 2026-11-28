//! Environment implementations: the real world and a scripted test double.
//! Each implements every port, so one value serves as a graph's `E`.

mod scripted;
mod system;

pub use scripted::ScriptedEnv;
pub use system::SystemEnv;
