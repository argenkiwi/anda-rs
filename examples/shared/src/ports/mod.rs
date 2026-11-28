//! Effect traits (ports). Nodes bound the graph environment `E` by the ports
//! they use and call through it, never touching stdin/stdout, the clock or
//! the RNG directly.

mod chance;
mod clock;
mod console;

pub use chance::Chance;
pub use clock::Clock;
pub use console::Console;
