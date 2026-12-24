//! Whether the gateway is healthy: its saved chats, its settings, its disk and its chat apps. It is
//! `gateway/readiness.py` and `gateway/disk_status.py` of Hermes.
//!
//! Anybody can read the state of the disk, so it says only how much is free. No answer has a path or a setting in it.

use serde_json::{Map, Value, json};

use super::{homes::as_path, objects::one_digit};
use crate::gateway::{
    commands::step::{Step, except},
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, HermesPath},
    },
};

const DISK: &str = "shutil:disk_usage";
const PRESSURE: &str = "gateway.disk_status:classify_disk_pressure";
const HOME: &str = "gateway.readiness:get_hermes_home";
const CONFIG: &str = "hermes_cli.config_backend";
const MB: i64 = 1024 * 1024;
/// The disk counts as too full from here on, in percent.
const TOO_FULL: f64 = 90.0;

pub(super) const RULES: &[Rule] = &[
    plain!(PRESSURE, &[], |call, free_mb: Value, total_mb: Value| {
        pressure(&free_mb, &total_mb)
    }),
    flow!("gateway.disk_status:collect_disk_status", |call,
                                                      home: Option<
        HermesPath,
    >| async {
        let near = Live::name(call, DISK);
        let look = async {
            let home = match home {
                Some(home) => home,
                None => {
                    near.function("hermes_constants:get_hermes_home", ())
                        .await?
                }
            };
            Usage::of(&near, &home).await
        };
        let none = Value::Null;
        // A disk that nobody can read is not a disk with room.
        let Some(usage) = except(look.await)?.ok().filter(|usage| usage.total > 0) else {
            return Ok(json!({
                "pressure": "unknown", "total_mb": none, "free_mb": none, "used_percent": none,
            }));
        };
        let (total, free) = (usage.total / MB, usage.free / MB);
        let pressure: Value = near.function(PRESSURE, (free, total)).await?;
        Ok::<_, HermesError>(json!({
            "pressure": pressure, "total_mb": total, "free_mb": free, "used_percent": usage.percent(),
        }))
    }),
    plain!(
        "gateway.readiness:_check",
        &[],
        |call, status: Value, detail: Option<String>, extra: Dict| {
            let mut answer = check(status, detail.as_deref());
            answer.extend(extra.0);
            answer
        }
    ),
    flow!(
        "gateway.readiness:_probe_state_db",
        |call, home: HermesPath| async { saved_chats(&Live::name(call, HOME), &home).await }
    ),
    flow!(
        "gateway.readiness:_probe_config",
        |call, home: HermesPath| async { settings(&Live::name(call, HOME), &home).await }
    ),
    flow!(
        "gateway.readiness:_probe_disk",
        |call, home: HermesPath| async { disk(&Live::name(call, HOME), &home).await }
    ),
    plain!(
        "gateway.readiness:_probe_gateway",
        &[],
        |call, runtime_status: Dict| apps(&runtime_status.0)
    ),
    plain!(
        "gateway.readiness:_probe_session_store",
        &[],
        |call, runtime_status: Dict, state_db_probe: Dict| {
            store(&runtime_status.0, &state_db_probe.0)
        }
    ),
    flow!(
        "gateway.readiness:collect_runtime_readiness",
        |call,
         configured_model: Value,
         active_api_runs: i64,
         process_completion_queue_depth: i64,
         active_delegations: i64| async {
            let near = Live::name(call, HOME);
            let home: HermesPath = near.call("", ()).await?;
            let runtime = call.get::<Dict>("runtime_status").unwrap_or_default().0;
            let chats = saved_chats(&near, &home).await?;
            let model = if is_true(&configured_model) {
                str_of(&configured_model)
            } else {
                String::new()
            };
            let model = if strip(&model).is_empty() {
                "degraded"
            } else {
                "ok"
            };
            let mut queues = check("ok", None);
            for (name, count) in [
                ("active_api_runs", active_api_runs),
                ("process_completions", process_completion_queue_depth),
                ("active_delegations", active_delegations),
            ] {
                queues.insert(name.to_owned(), count.max(0).into());
            }
            let open_store = store(&runtime, &chats);
            let checks = [
                ("state_db", chats),
                ("session_store", open_store),
                ("config", settings(&near, &home).await?),
                ("model", check(model, None)),
                ("disk", disk(&near, &home).await?),
                ("gateway", apps(&runtime)),
                ("background_queues", queues),
            ];
            let is_good = checks
                .iter()
                .all(|(_, check)| check.get("status") == Some(&"ok".into()));
            let checks: Map<String, Value> = checks
                .into_iter()
                .map(|(name, check)| (name.to_owned(), check.into()))
                .collect();
            let status = if is_good { "ok" } else { "degraded" };
            Ok::<_, HermesError>(json!({"status": status, "checks": checks}))
        }
    ),
];

struct Usage {
    total: i64,
    used: i64,
    free: i64,
}

impl Usage {
    async fn of(near: &Live<'_>, home: &HermesPath) -> Step<Self> {
        let usage = near.other(DISK).part_of("", [home]).await?;
        Ok(Self {
            total: usage.field("total").await?,
            used: usage.field("used").await?,
            free: usage.field("free").await?,
        })
    }

    #[expect(clippy::cast_precision_loss, reason = "the sizes are far below 2^53")]
    fn percent(&self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        one_digit(self.used as f64 / self.total as f64 * 100.0)
    }
}

/// How full the disk is: `ok`, `elevated`, `critical` or `unknown`. A large disk with 90 percent in use still has room,
/// so the percentage counts only when little is free too.
fn pressure(free: &Value, total: &Value) -> &'static str {
    const TIERS: [(&str, i64, f64, i64); 2] =
        [("critical", 256, 95.0, 1024), ("elevated", 512, 85.0, 4096)];
    let size = |size: &Value| size.as_i64().filter(|size| *size >= 0);
    let (Some(free), Some(total)) = (size(free), size(total).filter(|total| *total > 0)) else {
        return "unknown";
    };
    #[expect(clippy::cast_precision_loss, reason = "the sizes are far below 2^53")]
    let used = (1.0 - free as f64 / total as f64) * 100.0;
    let level = TIERS.iter().find(|(_, least, percent, headroom)| {
        free < *least || (used >= *percent && free < *headroom)
    });
    level.map_or("ok", |(level, ..)| level)
}

type Check = Map<String, Value>;

/// The result of one look.
fn check(status: impl Into<Value>, detail: Option<&str>) -> Check {
    let mut check = Map::from_iter([("status".to_owned(), status.into())]);
    if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
        check.insert("detail".to_owned(), detail.into());
    }
    check
}

/// Reads a little of the store. The store also remembers a broken place that somebody else found.
async fn saved_chats(near: &Live<'_>, home: &HermesPath) -> Step<Check> {
    let scope = near
        .other("persistence_assembly:profile_scope")
        .part_of_named("", (), json!({"home": home}))
        .await?;
    let health = near
        .other("persistence_assembly:storage_health")
        .part_of("", [scope])
        .await?;
    let found = health.part_of("probe", ()).await?;
    let detail: Option<String> = found.field("detail").await?;
    Ok(check(
        found.field::<Value>("status").await?,
        detail.as_deref(),
    ))
}

async fn settings(near: &Live<'_>, home: &HermesPath) -> Step<Check> {
    let path = as_path(home.path.join("config.yaml"));
    let read = async {
        let is_there: Value = near
            .function(&format!("{CONFIG}:config_exists"), [&path])
            .await?;
        if !is_true(&is_there) {
            return Ok(check("ok", Some("using defaults")));
        }
        let read = near.other(&format!("{CONFIG}:read_config_doc_readonly"));
        let is_dictionary = match read.make("", [&path]).await? {
            Some(content) => content.is_one_of(&["builtins:dict"]).await?,
            None => true,
        };
        Ok::<_, HermesError>(if is_dictionary {
            check("ok", None)
        } else {
            check("degraded", Some("top level is not a mapping"))
        })
    };
    match read.await {
        Err(error) if error.class_name() == "ConfigBackendUnavailable" => {
            Ok(check("degraded", Some("config backend unavailable")))
        }
        read => Ok(except(read)?.unwrap_or_else(|error| {
            check(
                "degraded",
                Some(&format!("invalid config ({})", error.class_name())),
            )
        })),
    }
}

async fn disk(near: &Live<'_>, home: &HermesPath) -> Step<Check> {
    let usage = match except(Usage::of(near, home).await)? {
        Ok(usage) => usage,
        Err(error) => return Ok(check("degraded", Some(error.class_name()))),
    };
    let used = usage.percent();
    let mut check = check(if used >= TOO_FULL { "degraded" } else { "ok" }, None);
    check.insert("used_percent".to_owned(), used.into());
    check.insert("free_bytes".to_owned(), usage.free.into());
    Ok(check)
}

/// The state of the gateway and of its chat apps, from the status file.
fn apps(runtime: &Map<String, Value>) -> Check {
    let word = |value: Option<&Value>| value.filter(|value| is_true(value)).map(str_of);
    let state = word(runtime.get("gateway_state")).unwrap_or_else(|| "unknown".to_owned());
    let none = Map::new();
    let apps = runtime
        .get("platforms")
        .and_then(Value::as_object)
        .unwrap_or(&none);
    let is_connected = |app: &&Value| {
        let state = word(app.get("state")).or_else(|| word(app.get("status")));
        let state = state.unwrap_or_default().to_lowercase();
        app.is_object() && ["connected", "running", "ok"].contains(&&*state)
    };
    let connected = apps.values().filter(is_connected).count();
    let is_good = ["running", "draining"].contains(&&*state);
    let mut check = check(if is_good { "ok" } else { "degraded" }, None);
    check.insert("state".to_owned(), state.into());
    check.insert("connected_platforms".to_owned(), connected.into());
    check.insert("platforms".to_owned(), apps.len().into());
    check
}

/// The store of the running gateway. An open file that is broken does not work, whatever the gateway says.
fn store(runtime: &Map<String, Value>, chats: &Check) -> Check {
    if chats.get("detail") == Some(&"corrupt".into()) {
        return check("unavailable", Some("corrupt"));
    }
    let store = runtime
        .get("session_store")
        .filter(|store| store.is_object());
    let state = store
        .and_then(|store| store.get("status"))
        .filter(|state| is_true(state));
    let state = state.map_or_else(String::new, str_of);
    if ["ok", "unavailable", "retrying"].contains(&&*state) {
        return check(state, None);
    }
    // An older gateway does not write this state.
    let is_good = chats.get("status") == Some(&"ok".into());
    check(if is_good { "ok" } else { "unavailable" }, None)
}
