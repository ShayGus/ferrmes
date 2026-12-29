//! The lines that the tool `terminal` writes in the log, against Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`).
//!
//! The log of ferrmes holds the lines of Hermes. `test-kit/terminal_oracle.py` ran the chats in `hermes/log.json` with the
//! real tool of Hermes and wrote its answers and its lines. All threads of the tool write in one log, so this file has one
//! test, and its chats run one after the other.

mod chat;

use std::error::Error;
use std::fmt::{self, Write as _};
use std::sync::{Arc, Mutex, PoisonError};

use pretty_assertions::assert_eq;
use serde_json::Value;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt as _};

use chat::{Chat, shown_everywhere};

const LOG: &str = include_str!("hermes/log.json");

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Lines {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The text of a line, and the traceback behind it.
#[derive(Default)]
struct Text {
    line: String,
    details: String,
}

impl Visit for Text {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "python.details" {
            self.details = format!("\n{value}");
        } else {
            self.record_debug(field, &value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let written = if field.name() == "message" {
            write!(self.line, "{value:?}")
        } else {
            write!(self.line, " {}={value:?}", field.name())
        };
        assert!(written.is_ok(), "a value can be shown");
    }
}

impl<S: Subscriber> Layer<S> for Lines {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let level = match *event.metadata().level() {
            Level::ERROR => "ERROR",
            Level::WARN => "WARNING",
            Level::INFO => "INFO",
            // Hermes keeps these out of its log.
            Level::DEBUG | Level::TRACE => return,
        };
        let mut text = Text::default();
        event.record(&mut text);
        let line = format!(
            "{level} {}: {}{}",
            event.metadata().target(),
            text.line,
            text.details
        );
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_has_the_lines_of_hermes() -> Result<(), Box<dyn Error>> {
    let lines = Lines::default();
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(lines.clone()))?;
    let file: Value = serde_json::from_str(LOG)?;
    for session in file["sessions"].as_array().ok_or("no chats")? {
        let chat = Chat::open(session, &file["programs"])?;
        let root = chat.path("").canonicalize()?.to_string_lossy().into_owned();
        let mut answers = Vec::new();
        for call in session["calls"].as_array().ok_or("no calls")? {
            answers.push(chat.answer(call).await?);
        }
        let programs = Arc::clone(&chat.programs);
        tokio::task::spawn_blocking(move || programs.stop_all()).await?;
        let folder = chat.close();
        let name = &session["name"];
        assert_eq!(Value::from(answers), session["expected"], "{name}");
        let mut shown = Vec::new();
        for line in lines.take() {
            shown.push(shown_everywhere(
                &line.replace(root.trim_end_matches('/'), "<root>"),
            )?);
        }
        assert_eq!(Value::from(shown), session["log"], "{name}");
        drop(folder);
    }
    Ok(())
}
