//! What a report says. The host gets only the fields that anybody can read, and each value has a fixed form.

use serde_json::{Map, Value, json};

use crate::{
    commands::step::{Step, except, log_error},
    life::state::{is_code, public_app},
    pattern::Pattern,
    python::{json_dumps_compact, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Bytes, HermesPath},
    },
};

const MODULE: &str = "gateway.status_report.payload";
const VERSION: u8 = 1;
/// A gateway that begins to stop says this, also when its file still says something else.
const STOPS: &str = "draining";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status_report.payload:read_status_source",
        |call| async { read(&Live::name(call, "builtins:str")).await }
    ),
    flow!(
        "gateway.status_report.payload:_own_platforms",
        |call, platforms: Value| async {
            own_apps(&Live::argument(call, "platforms"), platforms).await
        }
    ),
    flow!(
        "gateway.status_report.payload:allowlisted_status",
        |call, source: Value| async { allowed(&Live::argument(call, "source"), &source).await }
    ),
    flow!(
        "gateway.status_report.payload:_pressure_block",
        |_call, block: Value| async {
            let is_known = pressure(Some(&block)).is_some();
            Ok::<_, HermesError>(is_known.then_some(block))
        }
    ),
    flow!(
        "gateway.status_report.payload:_megabytes",
        |_call, value: Value| async { Ok::<_, HermesError>(size(Some(&value))) }
    ),
    flow!(
        "gateway.status_report.payload:build_report",
        |call, kind: Value, seq: Value, boot_id: Value, running: bool, source: Value| async {
            let mut status = allowed(&Live::argument(call, "source"), &source).await?;
            if !running {
                status.insert("gateway_running".to_owned(), false.into());
                status.insert("gateway_state".to_owned(), STOPS.into());
            }
            let report = json!({
                "v": VERSION, "kind": kind, "seq": seq, "boot_id": boot_id, "status": status,
            });
            json_dumps_compact(&report)
                .map(|text| Bytes(text.into_bytes()))
                .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
        }
    ),
];

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MODULE}:{name}"))
}

/// The state of this gateway, from the same places as the page with its status. A part that nobody can read is not there.
async fn read(near: &Live<'_>) -> Step<Map<String, Value>> {
    let state: Value = own(near, "read_runtime_status").call("", ()).await?;
    let known = |name: &str| state.get(name).cloned().unwrap_or_default();
    let apps = own(near, "_own_platforms")
        .call::<Value>("", [known("platforms")])
        .await?;
    let mut source = Map::from_iter([
        ("gateway_running".to_owned(), true.into()),
        ("gateway_state".to_owned(), known("gateway_state")),
        ("gateway_exit_reason".to_owned(), known("exit_reason")),
        ("gateway_platforms".to_owned(), apps),
    ]);
    let home: HermesPath = own(near, "get_hermes_home").call("", ()).await?;
    for name in ["nous_session_valid", "version", "memory", "disk"] {
        let value = async {
            match name {
                "version" => {
                    let version = own(near, "get_version_info").part_of("", ()).await?;
                    version.field::<Value>("base_version").await
                }
                "memory" => own(near, "collect_memory_status").call("", [&home]).await,
                "disk" => own(near, "collect_disk_status").call("", [&home]).await,
                _ => own(near, "get_nous_session_validity").call("", ()).await,
            }
        };
        match except(value.await)? {
            Ok(value) => {
                source.insert(name.to_owned(), value);
            }
            Err(error) => {
                let text = format!("status report: {name} unavailable");
                log_error(near, MODULE, "debug", &text, &error).await?;
            }
        }
    }
    Ok(source)
}

/// The chat apps of this program. The file also has those of the program before it, which can be off now.
async fn own_apps(near: &Live<'_>, apps: Value) -> Step<Map<String, Value>> {
    let Value::Object(mut apps) = apps else {
        return Ok(Map::new());
    };
    let pid: Value = own(near, "os.getpid").call("", ()).await?;
    let start: Value = own(near, "get_process_start_time").call("", [&pid]).await?;
    apps.retain(|_, app| {
        let is_same = |name: &str, own: &Value| app.get(name).unwrap_or(&Value::Null) == own;
        app.is_object() && is_same("writer_pid", &pid) && is_same("writer_start_time", &start)
    });
    Ok(apps)
}

/// The fields for the host. A value with another form does not go out.
async fn allowed(near: &Live<'_>, source: &Value) -> Step<Map<String, Value>> {
    static APP: Pattern = Pattern::new(
        r"[a-z0-9][a-z0-9_-]{0,63}(?::[a-z0-9][a-z0-9_-]{0,63})?",
        "",
    );
    static RELEASE: Pattern = Pattern::new(r"[0-9A-Za-z][0-9A-Za-z.+_-]{0,63}", "");
    static START: Pattern = Pattern::new(r"[0-9A-Za-z][0-9A-Za-z.:+_-]{0,63}", "");
    let known = |name: &str| source.get(name).unwrap_or(&Value::Null);
    let fits = |pattern: &Pattern, value: &Value| {
        value
            .as_str()
            .is_some_and(|text| pattern.fits(text).is_some())
    };
    let state = known("gateway_state")
        .as_str()
        .filter(|state| is_code(state));
    let mut apps = Map::new();
    for (name, app) in known("gateway_platforms").as_object().into_iter().flatten() {
        if app.is_object() && APP.fits(name).is_some() {
            let mut app = public_app(app);
            app.retain(|name, _| matches!(name.as_str(), "state" | "error_code"));
            apps.insert(name.clone(), app.into());
        }
    }
    let reason = own(near, "public_exit_reason");
    let reason: Value = reason
        .call_named("", [known("gateway_exit_reason")], json!({"state": state}))
        .await?;
    let mut status = Map::from_iter([
        (
            "gateway_running".to_owned(),
            (known("gateway_running") == &Value::Bool(true)).into(),
        ),
        ("gateway_state".to_owned(), state.into()),
        ("gateway_exit_reason".to_owned(), reason),
        ("gateway_platforms".to_owned(), apps.into()),
    ]);
    let login = known("nous_session_valid");
    if matches!(login.as_str(), Some("valid" | "terminal" | "unknown")) {
        status.insert("nous_session_valid".to_owned(), login.clone());
    }
    let version = known("version");
    if fits(&RELEASE, version) {
        status.insert("version".to_owned(), version.clone());
    }
    if let Some((level, memory)) = pressure(source.get("memory")) {
        let start = memory.get("boot_id").filter(|start| fits(&START, start));
        let memory = json!({
            "pressure": level,
            "system_total_mb": size(memory.get("system_total_mb")),
            "system_available_mb": size(memory.get("system_available_mb")),
            "last_boot_suspected_oom": memory.get("last_boot_suspected_oom") == Some(&Value::Bool(true)),
            "boot_id": start,
        });
        status.insert("memory".to_owned(), memory);
    }
    if let Some((level, _)) = pressure(source.get("disk")) {
        status.insert("disk".to_owned(), json!({"pressure": level}));
    }
    Ok(status)
}

/// How full the memory or the disk is, when it is one of the four words for that.
fn pressure(part: Option<&Value>) -> Option<(&str, &Map<String, Value>)> {
    let part = part?.as_object()?;
    let level = part.get("pressure")?.as_str()?;
    matches!(level, "ok" | "elevated" | "critical" | "unknown").then_some((level, part))
}

fn size(value: Option<&Value>) -> Option<i64> {
    let value = value.filter(|value| value.is_number() && !value.is_f64())?;
    whole_number(value).filter(|size| *size >= 0)
}
