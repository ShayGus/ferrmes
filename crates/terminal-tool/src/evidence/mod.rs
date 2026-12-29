//! What the commands of a chat prove about its project: which check ran, and whether it passed.
//!
//! Hermes keeps this in `verification_evidence.db` for the question at the end of a turn whether the changed code was
//! checked. Without that question (`agent.verify_on_stop`), it keeps nothing. The rules are those of
//! `agent/verification_evidence.py`, `agent/verification_stop.py` and `agent/coding_context.py` of Hermes Agent v1.0.8
//! (MIT, see `test-kit/HERMES-LICENSE`).

mod checks;
mod ledger;
mod project;
mod segments;

use std::path::Path;

use ferrmes_storage::StoreError;
use ferrmes_yaml::Yaml;
use serde_json::{Value, json};

use crate::host::Host;
use crate::paths::real;
use crate::text::python_strip;

pub(crate) use checks::classify;
pub(crate) use project::Project;

/// The kinds of a chat that no person reads on a phone or in a channel.
const QUIET_SURFACES: [&str; 11] = [
    "api_server",
    "cli",
    "codex",
    "desktop",
    "gateway",
    "kanban",
    "local",
    "msgraph_webhook",
    "tool",
    "tui",
    "webhook",
];

/// A command that came to its end.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Run<'a> {
    pub(crate) command: &'a str,
    /// The folder where it had to start.
    pub(crate) cwd: &'a str,
    pub(crate) code: i32,
    /// The code of each part of its last pipeline, when the shell knows them.
    pub(crate) pipeline: Option<&'a [i64]>,
}

/// Whether Hermes asks at the end of a turn for a check of the changed code.
pub(crate) fn is_on(host: &Host) -> bool {
    if let Some(wish) = host.variable("HERMES_VERIFY_ON_STOP") {
        let wish = python_strip(&wish).to_lowercase();
        return !matches!(wish.as_str(), "0" | "false" | "no" | "off");
    }
    let setting = host.config.get("agent");
    match setting.and_then(|section| section.get("verify_on_stop")) {
        Some(Yaml::Bool(is_on)) => *is_on,
        Some(Yaml::Text(word)) => match python_strip(word).to_lowercase().as_str() {
            "auto" => !is_messaging(host),
            word => matches!(word, "1" | "true" | "yes" | "on"),
        },
        _ => false,
    }
}

/// Whether the answers of the chat go to people in a messaging program.
fn is_messaging(host: &Host) -> bool {
    let platform = host.variable("HERMES_PLATFORM");
    let platform = platform
        .filter(|name| !name.is_empty())
        .or_else(|| host.session_value("HERMES_SESSION_PLATFORM"));
    [platform, host.session_value("HERMES_SESSION_SOURCE")]
        .into_iter()
        .flatten()
        .map(|name| python_strip(&name).to_lowercase())
        .any(|name| !name.is_empty() && !QUIET_SURFACES.contains(&name.as_str()))
}

/// Keeps what the command proves, and gives the part of it that the model reads.
pub(crate) fn record(
    host: &Host,
    session: &str,
    run: &Run<'_>,
    output: &str,
) -> Result<Option<Value>, StoreError> {
    if run.command.is_empty() || !is_on(host) {
        return Ok(None);
    }
    let Some(project) = Project::around(run.cwd, host) else {
        return Ok(None);
    };
    let Some(check) = classify(run, &project, host) else {
        return Ok(None);
    };
    let cwd = real(Path::new(run.cwd));
    ledger::insert(
        host,
        &ledger::Event {
            session,
            cwd: &cwd.to_string_lossy(),
            root: &project.root.to_string_lossy(),
            run,
            check: &check,
            output,
        },
    )?;
    Ok(Some(json!({
        "status": check.status(),
        "kind": check.kind,
        "scope": check.scope(),
        "canonical_command": check.command,
    })))
}
