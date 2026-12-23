//! The questions and orders that come through the control socket.
//!
//! The texts of the problems are those of Hermes, because the `hermes` command compares some of them.

use std::{env, fs};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    Gateway, Identity,
    config::Config,
    health::Work,
    ids::{InstanceId, ProfileId},
    ownership::birth,
    stop::CalledOff,
    tickets,
    wire::AUTHORITY_EPOCH,
};

const PROTOCOL: u32 = 1;
/// The longest answer that the `hermes` command reads, in bytes.
const LONGEST_ANSWER: usize = 512 * 1024;

type Request = Map<String, Value>;
/// `session-ticket` refuses all other fields.
const REQUEST_FIELDS: [&str; 4] = ["protocol", "verb", "id", "params"];
/// The verbs that a client can ask for by trial, in the order of the alphabet.
const VERBS: [&str; 5] = [
    "active-work",
    "cancel-update-pause",
    "identify",
    "pause-for-update",
    "status",
];

/// Answers one line.
pub(super) async fn answer(gateway: &Gateway, line: &[u8]) -> Value {
    let request = str::from_utf8(line)
        .map_err(|error| format!("UnicodeDecodeError: {error}"))
        .and_then(|line| {
            serde_json::from_str(line).map_err(|error| format!("JSONDecodeError: {error}"))
        });
    let (id, answer) = match request {
        Ok(Value::Object(request)) => {
            let id = request.get("id").filter(|id| !id.is_null()).cloned();
            (id, handle(gateway, request).await)
        }
        Ok(_) => (
            None,
            Err(problem("ValueError: request must be a JSON object")),
        ),
        Err(reason) => (None, Err(problem(&reason))),
    };
    let mut reply = match answer {
        Ok(result) => json!({"ok": true, "result": result}),
        Err(problem) => problem,
    };
    reply["protocol"] = PROTOCOL.into();
    if let Some(id) = &id {
        reply["id"] = id.clone();
    }
    if reply.to_string().len() > LONGEST_ANSWER {
        reply = json!({
            "ok": false, "error": "response_too_large", "code": "response_too_large", "limit": LONGEST_ANSWER,
            "protocol": PROTOCOL,
        });
        if let Some(id) =
            id.filter(|id| id.is_i64() || id.as_str().is_some_and(|id| id.len() <= 128))
        {
            reply["id"] = id;
        }
    }
    reply
}

fn problem(text: &str) -> Value {
    json!({"ok": false, "error": text})
}

/// Returns the result, or the answer that explains the problem.
async fn handle(gateway: &Gateway, request: Request) -> Result<Value, Value> {
    let verb = request.get("verb").unwrap_or(&Value::Null);
    let params = request.get("params").and_then(Value::as_object);
    let param = |name| params.and_then(|params| params.get(name));
    match verb.as_str() {
        Some("identify") => Ok(identify(gateway)),
        Some("status") => status(gateway).map_err(|error| problem(&error.to_string())),
        Some("active-work") => Ok(active_work(
            gateway,
            param("profile").and_then(Value::as_str),
        )),
        Some("pause-for-update") => Ok(pause_for_update(gateway, params).await),
        Some("cancel-update-pause") => {
            let result = gateway.call_off_update(param("store_pause"));
            let mut answer = json!({
                "cancelled": result == CalledOff::Yes, "plan_restored": result == CalledOff::OnlyTheUpdate,
                "pid": std::process::id(),
            });
            if result == CalledOff::NotThisOne {
                answer["not_paused"] = true.into();
            }
            Ok(answer)
        }
        Some("session-ticket") => ticket(gateway, request)
            .map_err(|reason| problem(&format!("PermissionError: {reason}"))),
        _ => {
            let mut problem = problem(&format!("unknown verb: {}", python_repr(verb)));
            problem["supported_verbs"] = json!(VERBS);
            Err(problem)
        }
    }
}

/// The program that started this gateway and starts it again when it ends. `None` means a person or
/// a client. The names are those of Hermes.
pub(super) fn supervisor() -> Option<&'static str> {
    let variable = |name| env::var(name).ok().filter(|value| !value.is_empty());
    let is_launchd_job = || {
        ["XPC_SERVICE_NAME", "HERMES_LAUNCHD_LABEL"]
            .into_iter()
            .filter_map(variable)
            .any(|label| label.trim().starts_with("ai.hermes"))
            || variable("LAUNCHD_SOCKET").is_some()
    };
    // systemd sets this variable for each service that it starts.
    if variable("INVOCATION_ID").is_some() {
        Some("systemd")
    } else if cfg!(target_os = "macos") && is_launchd_job() {
        Some("launchd")
    } else if variable("HERMES_DESKTOP_MANAGED").is_some() {
        Some("desktop")
    } else {
        None
    }
}

fn identify(gateway: &Gateway) -> Value {
    let process = gateway.ownership.process();
    let profile_id = &gateway.identity.profile_id;
    let supervisor = supervisor();
    let mut identity = json!({
        "protocol": PROTOCOL,
        "kind": process.kind,
        "pid": process.pid,
        "start_time": process.start_time,
        "hermes_home": process.hermes_home,
        "profile": gateway.identity.profile_name,
        // Hermes says `none` here for the desktop app too.
        "supervisor": supervisor.filter(|name| *name != "desktop").unwrap_or("none"),
        "launch_supervisor": supervisor.unwrap_or("manual"),
        "code_sha": null,
        "code_version": super::HERMES_VERSION,
        "sessions_only": true,
        "instance_id": gateway.identity.instance_id,
        "runtime_protocol": PROTOCOL,
        "authority_epoch": AUTHORITY_EPOCH,
        "api_origin": gateway.origin(),
        "served_profiles": [{"profile_id": profile_id, "home": profile_id}],
        "parked_profiles": {},
    });
    if gateway.is_closing() {
        identity["state"] = "draining".into();
        identity["capabilities"] = json!([]);
        if let Some(reason) = gateway
            .ending
            .get()
            .and_then(super::stop::Ending::drain_reason)
        {
            identity["drain_reason"] = reason.into();
        }
    } else {
        identity["state"] = "ready".into();
        identity["capabilities"] = json!(["session-authority-v1"]);
    }
    identity
}

fn status(gateway: &Gateway) -> serde_json::Result<Value> {
    let mut status = gateway.health.merged()?;
    let answer = json!({
        "protocol": PROTOCOL,
        "answered_at": super::unix_seconds(),
        "answering_pid": gateway.ownership.process().pid,
        "sessions_only": true,
    });
    if let Value::Object(answer) = answer {
        status.extend(answer);
    }
    Ok(status.into())
}

/// What a stop of the gateway would cut. `hermes gateway stop` asks a person first if there is something.
fn active_work(gateway: &Gateway, profile: Option<&str>) -> Value {
    let is_served = |name: &str| name == gateway.identity.profile_name;
    let profile = profile.filter(|name| !name.is_empty());
    let work: Vec<Work> = if profile.is_none_or(is_served) {
        gateway.work()
    } else {
        Vec::new()
    };
    let mut answer =
        json!({"active_agents": work.len(), "active_work": work, "pid": std::process::id()});
    if let Some(name) = profile {
        answer["profile"] = name.into();
    }
    answer
}

/// An update of Hermes asks the gateway to end as soon as it has no work, or now if `force` is true.
async fn pause_for_update(gateway: &Gateway, params: Option<&Map<String, Value>>) -> Value {
    let param = |name| params.and_then(|params| params.get(name));
    let is_true = |name| param(name) == Some(&true.into());
    let is_forced = is_true("force");
    let drain_time = if is_forced {
        0.0
    } else {
        match Config::read(gateway.home.path()).await {
            Ok(config) => config
                .drain_time()
                .map_or(f64::MAX, |time| time.as_secs_f64()),
            Err(_) => 0.0,
        }
    };
    let update = param("store_pause");
    let is_over =
        params.is_some_and(|params| update.is_some_and(|name| !is_current(gateway, params, name)));
    if is_over || (is_true("only_if_draining") && !gateway.waits_for_a_restart()) {
        return json!({
            "pausing": false, "already_stopping": false, "pid": std::process::id(), "drain_timeout": drain_time,
            "force": false, "not_draining": true, "waiting_on": [],
        });
    }
    let name = update.and_then(Value::as_str).map(str::to_owned);
    let joined = gateway.restart_for_update(is_forced, name);
    json!({
        "pausing": joined.is_some(), "already_stopping": joined.is_none(),
        "adopted_existing": joined == Some(true) && !is_forced, "pid": std::process::id(),
        "drain_timeout": drain_time, "force": is_forced, "waiting_on": gateway.work(),
    })
}

/// Whether an update with a name still runs, and asks this process and not an older one.
fn is_current(gateway: &Gateway, params: &Map<String, Value>, name: &Value) -> bool {
    let pid = std::process::id();
    // Python reads each byte of the file as one character.
    let running = fs::read(gateway.home.path().join(".hermes-update-in-progress"))
        .map(|bytes| bytes.into_iter().map(char::from).collect::<String>());
    params.get("pid") == Some(&pid.into())
        && birth(pid)
            .is_some_and(|birth| params.get("started").and_then(Value::as_f64) == Some(birth))
        && running.is_ok_and(|running| name.as_str() == Some(&running))
}

/// The parameters of `session-ticket`. A client that asks for more than this gateway has is refused.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TicketParams {
    profile_id: Value,
    instance_id: InstanceId,
    purpose: Value,
    #[serde(default = "whole_profile")]
    scope: Value,
    /// What to do when the gateway waits for a restart. This gateway never holds a client for one.
    #[expect(dead_code, reason = "only one value is good")]
    #[serde(default)]
    restart_wait: OnlyRefuse,
    /// The dashboard asks for a person who signed in there.
    #[expect(
        dead_code,
        reason = "only one value is good, and it changes nothing here"
    )]
    #[serde(default)]
    via: OnlyDashboard,
    #[serde(default)]
    subject: Option<Value>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OnlyRefuse {
    #[default]
    Refuse,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum OnlyDashboard {
    #[default]
    DashboardLogin,
}

fn whole_profile() -> Value {
    "profile".into()
}

fn ticket(gateway: &Gateway, mut request: Request) -> Result<Value, String> {
    let is_known = |field: &String| REQUEST_FIELDS.contains(&field.as_str());
    if request.get("protocol") != Some(&PROTOCOL.into()) || !request.keys().all(is_known) {
        return Err("invalid bootstrap envelope".to_owned());
    }
    let params = request
        .remove("params")
        .and_then(|params| serde_json::from_value::<TicketParams>(params).ok())
        .ok_or("invalid bootstrap parameters")?;
    let Identity {
        instance_id,
        profile_id,
        ..
    } = &*gateway.identity;
    if params.instance_id != *instance_id {
        return Err("stale runtime instance".to_owned());
    }
    // This port knows only one user, the one that runs it.
    if params.subject.is_some() {
        return Err("invalid bootstrap subject".to_owned());
    }
    let is_for_us = serde_json::from_value::<ProfileId>(params.profile_id)
        .is_ok_and(|asked| asked == *profile_id);
    let is_known_scope = params.scope == "profile" || params.scope == "host";
    if !is_for_us || params.purpose != "interactive" || !is_known_scope {
        return Err("bootstrap binding rejected".to_owned());
    }
    let ticket = gateway.tickets.issue().map_err(|error| error.to_string())?;
    // The client is here, so the time without work begins again.
    gateway.note_use();
    Ok(json!({
        "ticket": ticket,
        "expires_in_seconds": tickets::LIFETIME.as_secs(),
        "instance_id": instance_id,
        "profile_id": profile_id,
        "runtime_protocol": PROTOCOL,
    }))
}

/// The value as Python shows it in an error text.
fn python_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => python_text(text),
        Value::Array(items) => {
            format!(
                "[{}]",
                Vec::from_iter(items.iter().map(python_repr)).join(", ")
            )
        }
        Value::Object(fields) => {
            let fields = fields
                .iter()
                .map(|(name, value)| format!("{}: {}", python_text(name), python_repr(value)));
            format!("{{{}}}", Vec::from_iter(fields).join(", "))
        }
    }
}

fn python_text(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut shown = String::from(quote);
    for letter in text.chars() {
        match letter {
            '\n' => shown.push_str("\\n"),
            '\r' => shown.push_str("\\r"),
            '\t' => shown.push_str("\\t"),
            '\\' => shown.push_str("\\\\"),
            letter if letter == quote => shown.extend(['\\', letter]),
            letter if letter.is_control() => {
                shown.extend(format!("\\x{:02x}", u32::from(letter)).chars());
            }
            letter => shown.push(letter),
        }
    }
    shown.push(quote);
    shown
}
