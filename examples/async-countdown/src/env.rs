//! Environments for the async countdown: the real one on tokio, and a
//! scripted one for tests.

use std::io::{self, StdinLock};
use std::path::PathBuf;
use std::time::Duration;

use anda::{Cursor, StepResult};
use anda_shared::env::SystemEnv;
use anda_shared::ports::Console;

use crate::Id;
use crate::ports::{AsyncClock, Checkpoints};
use crate::state::State;

/// The real world: the console from `anda-shared`, tokio's timer, and a JSON
/// checkpoint file.
pub struct TokioEnv {
    console: SystemEnv<StdinLock<'static>>,
    checkpoint: PathBuf,
}

impl TokioEnv {
    pub fn new(checkpoint: PathBuf) -> Self {
        Self {
            console: SystemEnv::new(io::stdin().lock()),
            checkpoint,
        }
    }

    /// The saved checkpoint, if a previous run was interrupted.
    pub async fn load(&self) -> io::Result<Option<Cursor<State, Id>>> {
        match tokio::fs::read(&self.checkpoint).await {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}

impl Console for TokioEnv {
    fn write(&mut self, text: &str) {
        self.console.write(text);
    }

    // Blocks the (single) runtime thread while waiting for input, which is
    // fine here: nothing else runs on it.
    fn read_line(&mut self) -> io::Result<String> {
        self.console.read_line()
    }
}

impl AsyncClock for TokioEnv {
    async fn sleep(&mut self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}

impl Checkpoints for TokioEnv {
    async fn save(&mut self, result: &StepResult<State, Id>) -> io::Result<()> {
        match result {
            StepResult::Next { cursor, .. } => {
                tokio::fs::write(&self.checkpoint, serde_json::to_vec(cursor)?).await
            }
            StepResult::Done(_) => match tokio::fs::remove_file(&self.checkpoint).await {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        }
    }
}

#[cfg(test)]
pub use scripted::TestEnv;

#[cfg(test)]
mod scripted {
    use super::*;
    use anda_shared::env::ScriptedEnv;

    /// Deterministic environment for tests: scripted console input, instant
    /// sleeps, and an in-memory checkpoint store that can be made to fail.
    pub struct TestEnv {
        pub scripted: ScriptedEnv,
        /// The last checkpoint saved; `None` once the program has ended.
        pub saved: Option<Cursor<State, Id>>,
        /// Saves that succeed before every later one fails (`None`: never fail).
        pub quota: Option<usize>,
        saves: usize,
    }

    impl TestEnv {
        pub fn new(input: &str) -> Self {
            Self {
                scripted: ScriptedEnv::new(input, &[]),
                saved: None,
                quota: None,
                saves: 0,
            }
        }
    }

    impl Console for TestEnv {
        fn write(&mut self, text: &str) {
            self.scripted.write(text);
        }

        fn read_line(&mut self) -> io::Result<String> {
            self.scripted.read_line()
        }
    }

    impl AsyncClock for TestEnv {
        async fn sleep(&mut self, duration: Duration) {
            self.scripted.slept += duration;
            tokio::task::yield_now().await;
        }
    }

    impl Checkpoints for TestEnv {
        async fn save(&mut self, result: &StepResult<State, Id>) -> io::Result<()> {
            tokio::task::yield_now().await;
            if self.quota.is_some_and(|q| self.saves >= q) {
                return Err(io::Error::other("storage unavailable"));
            }
            self.saves += 1;
            self.saved = match result {
                StepResult::Next { cursor, .. } => Some(cursor.clone()),
                StepResult::Done(_) => None,
            };
            Ok(())
        }
    }
}
