//! A chat that is too long for the model gets a summary before the agent starts.

pub(super) mod adopt;
pub(super) mod attempt;
pub(super) mod codex;
pub(super) mod late;
pub(super) mod overflow;
pub(super) mod plan;
pub(super) mod settings;
pub(super) mod streak;
pub(super) mod wait;

/// A name of `gateway/run.py`.
macro_rules! main_file {
    ($name:literal) => {
        concat!("gateway.run:", $name)
    };
}
use main_file;

/// Seconds that only go forward.
const CLOCK: &str = "gateway.run_turn_hygiene:time.monotonic";
