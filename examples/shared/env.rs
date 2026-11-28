//! Effect traits (ports) used by the example nodes, and their
//! implementations.
//!
//! Nodes never touch stdin/stdout, the clock or the RNG directly. They bound
//! the graph environment `E` by the traits below and call through it, so a
//! test can run the same graph against [`ScriptedEnv`].

use std::io::{self, BufRead, Write};
use std::thread;
use std::time::Duration;

pub trait Console {
    /// Writes `text` as-is (no newline).
    fn write(&mut self, text: &str);
    /// Reads one line, including its newline. Returns an empty string at end
    /// of input.
    fn read_line(&mut self) -> io::Result<String>;

    fn write_line(&mut self, text: &str) {
        self.write(text);
        self.write("\n");
    }
}

pub trait Clock {
    fn sleep(&mut self, duration: Duration);
}

pub trait Chance {
    /// Returns `true` with the given probability (0.0..=1.0).
    fn roll(&mut self, probability: f64) -> bool;
}

/// The real world: a line reader (usually stdin), stdout, the system clock
/// and the thread RNG.
pub struct SystemEnv<R> {
    input: R,
}

impl<R: BufRead> SystemEnv<R> {
    pub fn new(input: R) -> Self {
        Self { input }
    }
}

impl<R: BufRead> Console for SystemEnv<R> {
    fn write(&mut self, text: &str) {
        let mut out = io::stdout().lock();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    }

    fn read_line(&mut self) -> io::Result<String> {
        let mut line = String::new();
        self.input.read_line(&mut line)?;
        Ok(line)
    }
}

impl<R> Clock for SystemEnv<R> {
    fn sleep(&mut self, duration: Duration) {
        thread::sleep(duration);
    }
}

impl<R> Chance for SystemEnv<R> {
    fn roll(&mut self, probability: f64) -> bool {
        rand::random_bool(probability)
    }
}

/// Deterministic environment for tests: input lines and dice rolls are
/// scripted up front, output is captured and sleeping is instant.
#[cfg(test)]
pub struct ScriptedEnv {
    input: std::collections::VecDeque<String>,
    rolls: std::collections::VecDeque<bool>,
    /// Everything written to the console.
    pub output: String,
    /// Total time nodes asked to sleep.
    pub slept: Duration,
}

#[cfg(test)]
impl ScriptedEnv {
    /// `input` is split into lines; each [`Chance::roll`] returns the next
    /// value of `rolls`.
    pub fn new(input: &str, rolls: &[bool]) -> Self {
        Self {
            input: input.split_inclusive('\n').map(str::to_owned).collect(),
            rolls: rolls.iter().copied().collect(),
            output: String::new(),
            slept: Duration::ZERO,
        }
    }

    pub fn lines(&self) -> Vec<&str> {
        self.output.lines().collect()
    }
}

#[cfg(test)]
impl Console for ScriptedEnv {
    fn write(&mut self, text: &str) {
        self.output.push_str(text);
    }

    fn read_line(&mut self) -> io::Result<String> {
        Ok(self.input.pop_front().unwrap_or_default())
    }
}

#[cfg(test)]
impl Clock for ScriptedEnv {
    fn sleep(&mut self, duration: Duration) {
        self.slept += duration;
    }
}

#[cfg(test)]
impl Chance for ScriptedEnv {
    fn roll(&mut self, _probability: f64) -> bool {
        self.rolls.pop_front().expect("ScriptedEnv ran out of rolls")
    }
}
