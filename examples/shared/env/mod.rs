//! Environment implementations: the real world and a scripted test double.
//! Each implements every port, so one value serves as a graph's `E`.

mod system;
pub use system::SystemEnv;

#[cfg(test)]
mod scripted;
#[cfg(test)]
pub use scripted::ScriptedEnv;
