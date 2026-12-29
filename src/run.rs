//! One run of the program, and its start and end in the log.

use std::hash::{BuildHasher, RandomState};
use std::time::Instant;

pub struct Run {
    pub id: String,
    what: String,
    start: Instant,
}

impl Run {
    pub fn start(what: impl Into<String>) -> Self {
        // As a W3C trace id: 32 hex digits.
        let random = || RandomState::new().hash_one(std::process::id());
        let run = Self {
            id: format!("{:016x}{:016x}", random(), random()),
            what: what.into(),
            start: Instant::now(),
        };
        log::info!("{} started, run {}", run.what, run.id);
        run
    }

    pub fn end(self, result: Result<&str, &str>) {
        let Self { id, what, start } = self;
        let seconds = start.elapsed().as_secs_f32();
        match result {
            Ok(done) => log::info!("{what} completed in {seconds:.1} s: {done}, run {id}"),
            Err(why) => log::error!("{what} failed after {seconds:.1} s: {why}, run {id}"),
        }
    }
}
