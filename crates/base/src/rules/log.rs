//! The log of Hermes gets the lines that a rule writes with `tracing`.
//!
//! Hermes keeps the log of its gateway, and `hermes logs` shows it. A function that Rust answers must write the same
//! lines there. So the lines of a call do not go to the log of ferrmes. They travel with the answer, and Python gives
//! them to the logger of the module.

use std::{
    cell::RefCell,
    fmt::{self, Write},
};

use futures_util::FutureExt;
use serde_json::{Value, json};
use tokio::task;
use tracing::{
    Event, Level, Subscriber,
    field::{Field, Visit},
};
use tracing_subscriber::{Layer, filter::dynamic_filter_fn, layer::Context, registry::LookupSpan};

use super::HermesError;

/// The method of a Python logger, and the text.
pub(super) type Lines = Vec<(&'static str, String)>;

tokio::task_local! {
    static LINES: RefCell<Lines>;
}

/// Whether a rule runs here.
pub fn is_in_a_call() -> bool {
    LINES.try_with(|_| ()).is_ok()
}

/// Runs a rule and takes its lines.
pub(super) fn collect<T>(work: impl FnOnce() -> T) -> (T, Lines) {
    LINES.sync_scope(RefCell::default(), || (work(), take()))
}

/// The same for a rule that waits.
pub(super) async fn collect_async<T>(work: impl Future<Output = T>) -> (T, Lines) {
    let work = work.map(|value| (value, take()));
    LINES.scope(RefCell::default(), work).await
}

pub(super) fn take() -> Lines {
    LINES.try_with(RefCell::take).unwrap_or_default()
}

pub(super) fn add(message: &mut Value, lines: &Lines) {
    if !lines.is_empty() {
        message["log"] = json!(lines);
    }
}

/// Reads or writes files for a rule that waits, away from the threads that must not stop.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, HermesError> {
    let (value, lines) = task::spawn_blocking(|| collect(work))
        .await
        .map_err(|error| HermesError::new("builtins:RuntimeError", error.to_string()))?;
    LINES.try_with(|all| all.borrow_mut().extend(lines)).ok();
    Ok(value)
}

/// The part of the `tracing` subscriber that takes the lines.
pub fn layer<S: Subscriber + for<'a> LookupSpan<'a>>() -> impl Layer<S> {
    let is_of_a_rule = dynamic_filter_fn(|line, _| {
        // The store shows each call for somebody who looks for a fault of ferrmes, see `FERRMES_LOG`.
        let is_a_call = line.target() == "ferrmes_objects::frame" && *line.level() > Level::WARN;
        line.target().starts_with("ferrmes") && !is_a_call && is_in_a_call()
    });
    ToHermes.with_filter(is_of_a_rule)
}

struct ToHermes;

impl<S: Subscriber> Layer<S> for ToHermes {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let method = match *event.metadata().level() {
            Level::ERROR => "error",
            Level::WARN => "warning",
            Level::INFO => "info",
            Level::DEBUG | Level::TRACE => "debug",
        };
        let mut text = Text::default();
        event.record(&mut text);
        let line = (method, text.message + &text.fields);
        LINES.try_with(|lines| lines.borrow_mut().push(line)).ok();
    }
}

#[derive(Default)]
struct Text {
    message: String,
    fields: String,
}

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        // Nothing can go wrong when a `String` grows.
        if field.name() == "message" {
            write!(self.message, "{value:?}").ok();
        } else {
            write!(self.fields, " {field}={value:?}").ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use tracing_subscriber::layer::SubscriberExt;

    use super::*;

    #[tokio::test]
    async fn a_call_takes_its_own_lines_and_those_of_its_work_with_files() {
        let _guard = tracing::subscriber::set_default(tracing_subscriber::registry().with(layer()));
        tracing::warn!("outside");
        let work = async {
            tracing::warn!("no access for {}", "eve");
            tracing::info!(count = 2, "seen");
            is_in_a_call()
        };
        let (is_inside, lines) = collect_async(work).await;
        assert!(is_inside && !is_in_a_call());
        let expected = [("warning", "no access for eve"), ("info", "seen count=2")];
        assert_eq!(
            lines,
            expected.map(|(level, text)| (level, text.to_owned()))
        );
    }
}
