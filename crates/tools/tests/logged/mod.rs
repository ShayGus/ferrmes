//! The lines that a function writes to the log.

use std::{
    fmt::Debug,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use serde_json::{Value, json};
use tracing::{
    Dispatch, Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    span,
    subscriber::NoSubscriber,
};

/// While there is only one receiver of log lines, `tracing` asks the thread that comes to a line first if anybody wants
/// it. A thread of another test has no receiver and says no, and then the line is off for all threads. A second receiver
/// makes `tracing` ask both.
static SECOND_RECEIVER: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(NoSubscriber::new()));

/// The lines that one thread logs, as lists of level, logger and text, with the level names of Python.
struct Lines {
    most: Level,
    lines: Arc<Mutex<Vec<Value>>>,
}

struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl Subscriber for Lines {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() <= self.most
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}

    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut message = Message(String::new());
        event.record(&mut message);
        let level = match *event.metadata().level() {
            Level::WARN => "WARNING".to_owned(),
            level => level.to_string(),
        };
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        lines.push(json!([level, event.metadata().target(), message.0]));
    }

    fn enter(&self, _: &span::Id) {}

    fn exit(&self, _: &span::Id) {}
}

/// Runs `run` and gives the lines up to the level `most`.
pub fn logged<T>(most: Level, run: impl FnOnce() -> T) -> (T, Vec<Value>) {
    LazyLock::force(&SECOND_RECEIVER);
    let lines = Arc::new(Mutex::new(Vec::new()));
    let subscriber = Lines {
        most,
        lines: Arc::clone(&lines),
    };
    let result = tracing::dispatcher::with_default(&Dispatch::new(subscriber), run);
    let lines = std::mem::take(&mut *lines.lock().unwrap_or_else(PoisonError::into_inner));
    (result, lines)
}
