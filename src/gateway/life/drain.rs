//! A gateway that takes no new work, because somebody wants to stop it soon. It is `gateway/drain_control.py` of
//! Hermes.
//!
//! The dashboard asks for it with the file `.drain_request.json`. The file can outlive its reason: the computer starts
//! again, or the one who asked is gone. So a file of another start or an old one does not count.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use chrono::{TimeDelta, Utc};
use serde_json::{Map, Value, json};

use super::{process, records::Record};
use crate::gateway::{
    commands::step::Step,
    files::write_json,
    python::{OnlyPython, is_true},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Plain, Set, to_text},
    },
    time::{Moment, now},
};

const HOME: &str = "gateway.drain_control:get_hermes_home()";
const START: &str = "gateway.drain_control:current_instantiation_epoch()";
const OLDEST: &str = "gateway.drain_control:DRAIN_REQUEST_MAX_AGE_SECONDS";
const ALLOWED: &str = "gateway.drain_control:RESTART_WAIT_WS_METHODS";
/// What [`active`] needs.
const ACTIVE: &[&str] = &[HOME, START, OLDEST];
/// Why the gateway takes no new work: it waits for the last answers before a restart.
const RESTART: &str = "restart_wait";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.drain_control:open_restart_wait", |call| async {
        let runner = Live::argument(call, "runner");
        let Some(about) = runner.child("session_runtime_descriptor").await? else {
            return Ok(());
        };
        if !is_true(&about.call("get", ["drain_reason"]).await?) {
            about.put("", "drain_reason", RESTART).await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!("gateway.drain_control:restart_wait_open", |call| async {
        waits_for_restart(&Live::argument(call, "runner")).await
    }),
    flow!(
        "gateway.drain_control:restart_wait_read",
        |call, method: Value, path: Option<String>| async {
            let is_known = method == "GET" && can_be_read(&path.unwrap_or_default());
            Ok::<_, HermesError>(is_known && is_waiting(call).await?)
        }
    ),
    flow!(
        "gateway.drain_control:restart_wait_socket_ticket",
        |call, method: Value, path: Value, query: Option<String>| async {
            let is_known = method == "POST" && path == "/api/webapp/socket-ticket";
            Ok::<_, HermesError>(
                is_known && is_waiting(call).await? && asks_for_the_gateway(call, query).await?,
            )
        }
    ),
    plain!(
        "gateway.drain_control:ws_method_refused_while_draining",
        &[DRAINING, ALLOWED],
        |call, method: Value| {
            let Set { items: allowed, .. }: Set<String> = call.need(ALLOWED)?;
            let is_draining = call
                .maybe::<Value>(DRAINING)
                .ok()?
                .is_some_and(|draining| is_true(&draining));
            is_draining && !allowed.iter().any(|allowed| method == **allowed)
        }
    ),
    Rule::plain(
        "gateway.drain_control:current_instantiation_epoch",
        &[],
        |_| Some(this_start().into()),
    )
    .alone(),
    plain!(
        "gateway.drain_control:drain_request_path",
        &[HOME],
        |call| HermesPath { path: file(call)? }
    ),
    Rule::plain(
        "gateway.drain_control:write_drain_request",
        &[HOME, START],
        |call| {
            let quiet: Value = call.get("suppress_notification")?;
            let request = json!({
                "action": "drain",
                "requested_at": now(),
                "principal": call.get::<Value>("principal")?,
                "epoch": call.need::<Value>(START)?,
                "suppress_notification": is_true(&quiet),
            });
            write_json(&file(call)?, &request).ok()?;
            Some(request.into())
        },
    ),
    plain!(
        "gateway.drain_control:clear_drain_request",
        &[HOME],
        |call| {
            let path = file(call)?;
            let removed = fs::remove_file(&path);
            if let Err(error) = &removed {
                warn_unless_missing("remove", &path, error);
            }
            removed.is_ok()
        }
    ),
    plain!(
        "gateway.drain_control:_marker_is_expired",
        &[OLDEST],
        |call, body: Record| { is_too_old(&body, call.need(OLDEST)?) }
    ),
    plain!("gateway.drain_control:_active_drain_body", ACTIVE, |call| {
        active(call).ok()?.map(|note| Plain(note.into()))
    })
    .alone(),
    plain!("gateway.drain_control:drain_requested", ACTIVE, |call| {
        active(call).ok()?.is_some()
    })
    .alone(),
    plain!(
        "gateway.drain_control:drain_notification_suppressed",
        ACTIVE,
        |call| {
            let quiet = active(call)
                .ok()?
                .and_then(|mut note| note.remove("suppress_notification"));
            quiet.is_some_and(|quiet| is_true(&quiet))
        }
    )
    .alone(),
    Rule::plain(
        "gateway.drain_control:read_drain_request",
        &[HOME],
        |call| Answer::of(&read(&file(call)?).map(|note| Plain(note.into()))),
    ),
];

const DRAINING: &str = ".runner._draining";

async fn is_waiting(call: &Call) -> Step<bool> {
    let open = "gateway.drain_control:restart_wait_open";
    let runner = Live::argument(call, "runner");
    Ok(is_true(&runner.function(open, [&runner]).await?))
}

/// Whether the gateway waits for the last answers before a restart, and has not begun to stop.
async fn waits_for_restart(runner: &Live<'_>) -> Step<bool> {
    let is_on = async |name: &str| {
        let value: Option<Value> = runner.known_field(name).await?;
        Ok::<_, HermesError>(value.is_some_and(|value| is_true(&value)))
    };
    if !is_on("_draining").await? || !is_on("_running").await? {
        return Ok(false);
    }
    let about = runner.child("session_runtime_descriptor").await?;
    match about {
        Some(about) => Ok(about.call::<Value>("get", ["drain_reason"]).await? == RESTART),
        None => Ok(false),
    }
}

/// Whether a client can still read this address then. It needs them to find the chat that waits for its answer.
fn can_be_read(path: &str) -> bool {
    let Some(path) = path.strip_prefix("/api/") else {
        return false;
    };
    let parts: Vec<&str> = path.split('/').collect();
    let is_number = |text: &str| !text.is_empty() && text.chars().all(char::is_numeric);
    match parts.as_slice() {
        ["health" | "status"]
        | ["actions", "hermes-update", "status"]
        | ["hermes", "update", "active-work"]
        | ["profiles", "sessions"]
        | ["profiles", "sessions", "sidebar"]
        | ["sessions", _]
        | ["sessions", _, "messages" | "timeline"]
        | ["sessions", _, "messages", "around"] => parts.get(1).is_none_or(|id| !id.is_empty()),
        ["sessions", id, "messages", number] => !id.is_empty() && is_number(number),
        _ => false,
    }
}

/// Whether a request for tickets asks only for the connection to the gateway.
async fn asks_for_the_gateway(call: &Call, query: Option<String>) -> Step<bool> {
    let near = Live::argument(call, "runner");
    let gateway: Value = near
        .other("hermes_cli.web_session_sockets:GATEWAY_SOCKET")
        .field("")
        .await?;
    let query: Value = near
        .function("urllib.parse:parse_qs", [query.unwrap_or_default()])
        .await?;
    let sockets = query
        .get("socket")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let is_in_query = sockets == [gateway.clone()];
    let Some(body) = Live::optional(call, "body") else {
        return Ok(is_in_query);
    };
    if !body.is_true().await? {
        return Ok(is_in_query);
    }
    let usual = if let [socket] = sockets.as_slice() {
        socket.clone()
    } else {
        "".into()
    };
    let read = "hermes_cli.web_session_sockets:parse_socket_ticket_batch";
    let names: Option<Vec<Value>> = match near.function(read, (&body, usual)).await {
        Err(error) if error.is("hermes_cli.web_session_sockets:BatchTicketParseError") => {
            return Ok(false);
        }
        names => names?,
    };
    // An empty batch is a request for one ticket, as one without a body.
    Ok(names.map_or(is_in_query, |names| {
        !names.is_empty() && names.iter().all(|name| *name == gateway)
    }))
}

/// Names this start of the computer or of the container. A new gateway in the same one has the same name.
fn this_start() -> String {
    let boot = process::boot_id().unwrap_or_default();
    let first = process::start(1).map_or_else(String::new, |start| start.to_string());
    if boot.is_empty() && first.is_empty() {
        String::new()
    } else {
        format!("{boot}:{first}")
    }
}

/// The file with the request, for a rule with the parameter `home`.
fn file(call: &Call) -> Option<PathBuf> {
    let home: Option<HermesPath> = call.get("home")?;
    let HermesPath { path } = home.or_else(|| call.need(HOME))?;
    Some(path.join(".drain_request.json"))
}

fn warn_unless_missing(work: &str, path: &Path, error: &io::Error) {
    if error.kind() != io::ErrorKind::NotFound {
        let error = HermesError::os(error).text();
        tracing::warn!(
            "drain-control: failed to {work} {}: {error}",
            path.display()
        );
    }
}

/// The request in the file. A broken file is a request too, so that the gateway stops and does not go on.
fn read(path: &Path) -> Option<Record> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(error) => {
            warn_unless_missing("read", path, &error);
            return None;
        }
    };
    let text = String::from_utf8(text).unwrap_or_default();
    Some(serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_else(|_| Map::new()))
}

/// Whether nobody renewed the request for a long time. A request without a time counts.
fn is_too_old(note: &Record, most: f64) -> bool {
    /// The time of the request that the log already names. The gateway reads the file each second.
    static KNOWN: Mutex<Option<Value>> = Mutex::new(None);
    let Some(asked) = note.get("requested_at") else {
        return false;
    };
    let Some(time) = asked.as_str().and_then(Moment::from_iso) else {
        return false;
    };
    let age = (Utc::now() - time.utc())
        .max(TimeDelta::zero())
        .as_seconds_f64();
    if age <= most {
        return false;
    }
    if let Ok(mut known) = KNOWN.lock()
        && known.as_ref() != Some(asked)
    {
        *known = Some(asked.clone());
        let time = asked.as_str().unwrap_or_default();
        let who = note
            .get("principal")
            .and_then(to_text)
            .unwrap_or_else(|| "None".to_owned());
        tracing::warn!(
            "drain-control: ignoring expired drain marker (requested_at={time}, age={age:.0}s > max {most:.0}s, \
             principal={who}) — the drain that wrote it was never cancelled; treating as stale so the gateway keeps \
             accepting turns."
        );
    }
    true
}

/// The request, if it still counts. An error is something that only Python can do.
fn active(call: &Call) -> Result<Option<Record>, OnlyPython> {
    let file = file(call).ok_or(OnlyPython)?;
    let Some(note) = read(&file) else {
        return Ok(None);
    };
    let now: String = call.need(START).ok_or(OnlyPython)?;
    let is_old = is_too_old(&note, call.need(OLDEST).ok_or(OnlyPython)?);
    let start = note.get("epoch").filter(|start| is_true(start));
    let is_of_another = !now.is_empty() && start.is_some_and(|start| *start != *now);
    Ok((!is_old && !is_of_another).then_some(note))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_reads_only_what_it_needs() {
        let known = [
            "health",
            "sessions/a",
            "sessions/a/messages/12",
            "sessions/a/messages/around",
        ];
        assert!(
            known
                .iter()
                .all(|path| can_be_read(&format!("/api/{path}")))
        );
        let other = [
            "sessions/",
            "sessions/a/messages/x",
            "sessions//messages",
            "config",
            "sessions/a/b",
        ];
        assert!(
            !other
                .iter()
                .any(|path| can_be_read(&format!("/api/{path}")))
        );
    }
}
