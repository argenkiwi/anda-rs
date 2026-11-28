use std::io::{self, BufRead, Write};
use std::thread;
use std::time::Duration;

use crate::shared::ports::{Chance, Clock, Console};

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
