use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use crate::shared::ports::{Chance, Clock, Console};

/// Deterministic environment for tests: input lines and dice rolls are
/// scripted up front, output is captured and sleeping is instant.
pub struct ScriptedEnv {
    input: VecDeque<String>,
    rolls: VecDeque<bool>,
    /// Everything written to the console.
    pub output: String,
    /// Total time nodes asked to sleep.
    pub slept: Duration,
}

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

impl Console for ScriptedEnv {
    fn write(&mut self, text: &str) {
        self.output.push_str(text);
    }

    fn read_line(&mut self) -> io::Result<String> {
        Ok(self.input.pop_front().unwrap_or_default())
    }
}

impl Clock for ScriptedEnv {
    fn sleep(&mut self, duration: Duration) {
        self.slept += duration;
    }
}

impl Chance for ScriptedEnv {
    fn roll(&mut self, _probability: f64) -> bool {
        self.rolls.pop_front().expect("ScriptedEnv ran out of rolls")
    }
}
