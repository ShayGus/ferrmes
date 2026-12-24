//! The board of tasks (kanban): workers for tasks that are ready, and the news of a task for the chat that asked for it.

pub(super) mod claims;
pub(super) mod collect;
pub(super) mod common;
pub(super) mod deliver;
pub(super) mod dispatch;
mod files;
pub(super) mod route;
pub(super) mod settings;
pub(super) mod watch;
pub(super) mod words;
pub(super) mod worker;

use serde_json::Value;

use crate::{
    access::ask::{Done, must},
    python::str_of,
    rules::live::Live,
};

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "adapter",
    "args",
    "ev",
    "exc",
    "func",
    "handle",
    "kb",
    "load_config",
    "n",
    "runner",
    "self",
];

/// `from hermes_cli import kanban_db`.
async fn board_module<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    let import = near.other("importlib:import_module");
    must(import.make("", ["hermes_cli.kanban_db"]).await?)
}

/// The name of the board that a gateway has from the start.
async fn default_board(boards: &Live<'_>) -> Done<Value> {
    boards.field("DEFAULT_BOARD").await
}

/// A line of the log with `%s` and `%d` in it. The values take these places in their order.
fn filled(line: &str, values: &[Value]) -> String {
    let line = line.replace("%d", "%s");
    let mut parts = line.split("%s");
    let mut text = parts.next().unwrap_or_default().to_owned();
    let mut values = values.iter();
    for part in parts {
        text += &values.next().map_or_default(str_of);
        text += part;
    }
    text
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::filled;

    #[test]
    fn a_value_keeps_its_own_signs() {
        let line = filled(
            "%s failed (%d/%d): %s.",
            &[json!("a%s"), json!(1), json!(12), json!("b")],
        );
        assert_eq!(line, "a%s failed (1/12): b.");
    }
}
