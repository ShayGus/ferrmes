//! The commands that Discord shows in its list. The connector has the login of the bot, so it gives the list to Discord.

use serde_json::{Value, json};

use crate::gateway::rules::{Rule, macros::plain};

const EFFORTS: &[&str] = &[
    "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra", "reset", "show", "hide",
];

/// A word after a command: its name, its text and the choices.
type Word = (&'static str, &'static str, &'static [&'static str]);

const COMMANDS: &[(&str, &str, Option<Word>)] = &[
    ("new", "Start a new conversation", None),
    ("reset", "Reset your Hermes session", None),
    (
        "model",
        "Show or change the model",
        Some(("name", "Model name. Leave empty to see current.", &[])),
    ),
    (
        "reasoning",
        "Show/change reasoning effort, or toggle showing it",
        Some((
            "effort",
            "Level, reset, or show/hide. Leave empty to see current.",
            EFFORTS,
        )),
    ),
    (
        "personality",
        "Set a personality",
        Some(("name", "Personality name. Leave empty to list.", &[])),
    ),
    ("retry", "Retry your last message", None),
    ("undo", "Remove the last exchange", None),
    ("status", "Show Hermes session status", None),
    ("sethome", "Set this chat as the home channel", None),
    ("stop", "Stop the running Hermes agent", None),
    (
        "steer",
        "Inject a message after the next tool call (no interrupt)",
        Some(("text", "What to tell the agent", &[])),
    ),
    ("compress", "Compress conversation context", None),
    (
        "title",
        "Set or show the session title",
        Some(("text", "New title. Leave empty to show.", &[])),
    ),
    (
        "resume",
        "Resume a previously-named session",
        Some(("name", "Session title or id", &[])),
    ),
    ("usage", "Show token usage for this session", None),
    ("help", "Show available commands", None),
    ("insights", "Show usage insights and analytics", None),
    (
        "reload",
        "Reload MCP servers (mcp) or the skills list (skills)",
        Some(("target", "What to reload", &["mcp", "skills"])),
    ),
    ("voice", "Toggle voice reply mode", None),
    ("update", "Update Hermes Agent to the latest version", None),
    ("restart", "Gracefully restart the Hermes gateway", None),
    (
        "approve",
        "Approve a pending dangerous command",
        Some((
            "scope",
            "Approval scope",
            &["once", "session", "always", "all"],
        )),
    ),
    (
        "deny",
        "Deny a pending dangerous command",
        Some(("reason", "Why (relayed to the agent)", &[])),
    ),
    (
        "thread",
        "Create a new thread and start a Hermes session in it",
        Some(("name", "Thread name", &[])),
    ),
    (
        "queue",
        "Queue a prompt for the next turn (doesn't interrupt)",
        Some(("text", "The prompt to queue", &[])),
    ),
    (
        "bg",
        "Run a prompt in a separate background session",
        Some(("text", "The prompt to run", &[])),
    ),
    (
        "btw",
        "Ask a side question about the current conversation",
        Some(("text", "The question to answer", &[])),
    ),
];

/// The functions `gateway.relay.command_manifest:_cmd` and `gateway.relay.command_manifest:_opt` of Hermes only fill
/// this list.
pub(in crate::gateway) const RULES: &[Rule] = &[plain!(
    "gateway.relay.command_manifest:build_relay_command_manifest",
    &[],
    || COMMANDS.iter().map(command).collect::<Vec<Value>>()
)];

fn command((name, about, word): &(&str, &str, Option<Word>)) -> Value {
    let mut command = json!({"name": name, "description": about});
    if let Some((name, about, choices)) = word {
        // Discord calls a text type 3.
        let mut word = json!({"type": 3, "name": name, "description": about, "required": false});
        if !choices.is_empty() {
            let choices = choices
                .iter()
                .map(|choice| json!({"name": choice, "value": choice}));
            word["choices"] = choices.collect();
        }
        command["options"] = json!([word]);
    }
    command
}
