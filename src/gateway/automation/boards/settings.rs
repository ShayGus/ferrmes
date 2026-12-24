//! The settings of the program that starts workers, and the limits that a person can change while it runs.

use serde_json::{Value, json};

use super::{
    KEPT,
    common::{cap, cap_at_start},
};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::{Dictionary, is_dictionary},
    },
    python::{class_name, equal, number, repr, str_of, strip, whole_number},
    rules::{HermesError, Rule, live::Live, macros::flow, values::is_true},
    turn::tools::{attributes, set_all},
};

const UNTRUSTED: &str = "gateway.kanban_watchers_dispatcher:_UntrustedCapRead";
const LIMIT: &str = "hermes_cli.kanban_db_dispatch:resolve_max_in_progress";
const LIVE_CAPS: &str = "gateway.kanban_watchers_dispatcher:_live_caps";
const CAPS: [&str; 3] = ["max_spawn", RUNNING, PER_PROFILE];
const RUNNING: &str = "max_in_progress";
const PER_PROFILE: &str = "max_in_progress_per_profile";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.kanban_watchers_dispatcher:_resolve_dispatcher_settings",
        |call, kanban_cfg: Dictionary| async {
            settings_of(&kanban_cfg, &Live::argument(call, "kb")).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_dispatcher:_spawn_cap",
        |_call, raw: Value| async { spawn_cap(raw) }
    ),
    flow!(
        "gateway.kanban_watchers_dispatcher:_positive_cap",
        |_call, key: String, raw: Value| async { positive_cap(&key, &raw) }
    ),
    flow!(LIVE_CAPS, |call| async {
        live_caps(&Live::argument(call, "load_config")).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.kanban_watchers_dispatcher:_KanbanDispatcher.refresh_caps",
        |call| async {
            let own = Live::argument(call, "self");
            let load = Live::argument(call, "load_config");
            let live: Result<Dictionary, _> = own.function(LIVE_CAPS, [load]).await;
            let live = match live {
                Err(error) if error.is(UNTRUSTED) => {
                    if !own.is_on("_cap_read_warned").await? {
                        tracing::warn!(
                            "kanban dispatcher: cap re-read skipped ({}); keeping the current caps",
                            error.text()
                        );
                        own.set("_cap_read_warned", true).await?;
                    }
                    return Ok(());
                }
                live => live?,
            };
            own.set("_cap_read_warned", false).await?;
            let settings = own.part("settings").await?;
            let old = attributes(&settings, CAPS).await?;
            let mut changes = Vec::new();
            for (key, old) in CAPS.into_iter().zip(old) {
                let Some(value) = live.named(key).filter(|value| !equal(value, &old)) else {
                    continue;
                };
                tracing::info!(
                    "kanban dispatcher: {key} {} -> {} (config changed; applies without a restart)",
                    str_of(&old),
                    str_of(value)
                );
                changes.push((key, value.clone()));
            }
            set_all(&settings, &changes).await
        }
    )
    .keeps(KEPT),
];

async fn settings_of<'a>(settings: &Dictionary, boards: &Live<'a>) -> Done<Live<'a>> {
    let seconds = settings.some("dispatch_interval_seconds");
    let seconds = seconds.map_or(Some(60.0), number).unwrap_or_else(|| {
        let raw = repr(&settings.value("dispatch_interval_seconds"));
        tracing::warn!(
            "kanban dispatcher: invalid dispatch_interval_seconds={raw}, using default 60"
        );
        60.0
    });
    let spawn = settings.value("max_spawn");
    if !spawn.is_null() {
        tracing::info!("kanban dispatcher: max_spawn={}", str_of(&spawn));
    }
    let wanted = cap_at_start(settings, RUNNING);
    // Without a limit from the person, the memory of the computer gives one.
    let running: Option<i64> = boards.function(LIMIT, [wanted]).await?;
    if let (None, Some(running)) = (wanted, running) {
        tracing::info!(
            "kanban dispatcher: kanban.max_in_progress unset; using memory-derived default \
             max_in_progress={running} (set kanban.max_in_progress in config.yaml to override)"
        );
    }
    let default: i64 = boards.field("DEFAULT_FAILURE_LIMIT").await?;
    let named = json!({
        // A smaller number would keep the computer busy.
        "interval": seconds.max(1.0),
        "max_spawn": spawn,
        "max_in_progress": running,
        "failure_limit": failure_limit(settings, default),
        "stale_timeout_seconds": stale_seconds(settings),
        "reconcile_orphans": settings.named("reconcile_orphans").is_none_or(is_true),
        "default_assignee": default_assignee(settings)?,
        "max_in_progress_per_profile": cap_at_start(settings, PER_PROFILE),
    });
    let new = boards.other("gateway.kanban_watchers_dispatcher:_DispatcherSettings");
    new.part_of_named("", (), named).await
}

fn failure_limit(settings: &Dictionary, default: i64) -> i64 {
    let raw = settings.named("failure_limit");
    match raw.map_or(Some(default), whole_number) {
        Some(limit) if limit >= 1 => limit,
        limit => {
            let raw = raw.map_or_default(repr);
            if limit.is_none() {
                tracing::warn!(
                    "kanban dispatcher: invalid kanban.failure_limit={raw}; using default {default}"
                );
            } else {
                tracing::warn!(
                    "kanban dispatcher: kanban.failure_limit={raw} is below 1; using default {default}"
                );
            }
            default
        }
    }
}

/// After this time without a sign of life a task is stale. 0 means never.
fn stale_seconds(settings: &Dictionary) -> i64 {
    let raw = settings.some("dispatch_stale_timeout_seconds");
    raw.map_or(Some(0), whole_number).unwrap_or_else(|| {
        tracing::warn!(
            "kanban dispatcher: invalid kanban.dispatch_stale_timeout_seconds={}; disabling stale \
             detection",
            raw.map_or_default(repr)
        );
        0
    })
}

/// The profile for tasks that belong to nobody. Without it they wait.
fn default_assignee(settings: &Dictionary) -> Done<Option<String>> {
    let Some(name) = settings.some("default_assignee") else {
        return Ok(None);
    };
    let Some(name) = name.as_str().map(strip) else {
        let line = format!("'{}' object has no attribute 'strip'", class_name(name));
        return Err(HermesError::new("builtins:AttributeError", line));
    };
    if name.is_empty() {
        return Ok(None);
    }
    tracing::info!(
        "kanban dispatcher: default_assignee={} (unassigned ready tasks will route to this profile)",
        repr(&name.into())
    );
    Ok(Some(name.to_owned()))
}

/// This reading of the settings cannot replace the limits. The text says why.
fn untrusted(reason: &str) -> HermesError {
    HermesError::new(UNTRUSTED, reason)
}

fn spawn_cap(raw: Value) -> Done<Value> {
    // `max_spawn: yes` is a mistake, and not a limit of 1.
    if raw.is_null() || raw.is_i64() || raw.is_u64() {
        return Ok(raw);
    }
    let reason = format!("kanban.max_spawn={} is not an integer", repr(&raw));
    Err(untrusted(&reason))
}

fn positive_cap(key: &str, raw: &Value) -> Done<Option<i64>> {
    let value = cap(raw);
    if value.is_none() && !raw.is_null() {
        let reason = format!("kanban.{key}={} is not an integer >= 1", repr(raw));
        return Err(untrusted(&reason));
    }
    Ok(value)
}

/// The limits in the file of the settings now. An error is better than a guess, because a wrong limit can start workers
/// that a person stopped.
async fn live_caps(load: &Live<'_>) -> Done<Dictionary> {
    let path = load.other("hermes_cli.config:get_config_path");
    let path = path.part_of("", ()).await?;
    let sign = load.other("hermes_cli.config_backend:config_cache_version_or_none");
    let read = async {
        let before: Value = sign.call("", [&path]).await?;
        let file = load.other("hermes_cli.config:read_raw_config");
        let file = file.part_of("", ()).await?;
        let all = load.part_of("", ()).await?;
        let after: Value = sign.call("", [&path]).await?;
        Ok((before == after, file, all))
    };
    let (is_same, file, all) = match except(read.await)? {
        Ok(read) => read,
        Err(error) => {
            let reason = format!("cannot load config: {}", error.text());
            return Err(untrusted(&reason).because(&error));
        }
    };
    if !is_same {
        return Err(untrusted("config.yaml changed during the read"));
    }
    let failed = ["hermes_cli.config_read_errors:FailedConfigRead"];
    if all.is_one_of(&failed).await? || file.is_one_of(&failed).await? {
        return Err(untrusted("config.yaml could not be read"));
    }
    if !file.is_true().await? {
        return Err(untrusted("config.yaml is empty"));
    }
    let settings: Value = all.call("get", ["kanban"]).await?;
    let is_written = file.says("__contains__", ["kanban"]).await?;
    let written: Value = file.call("get", ["kanban"]).await?;
    // A file that an editor saves now can end after `kanban:`, and the loader takes no notice of it.
    let (Some(settings), false) = (
        Dictionary::of(&settings),
        is_written && !is_dictionary(&written),
    ) else {
        return Err(untrusted("the kanban section is not a mapping"));
    };
    let written = Dictionary::or_empty(Some(&written));
    let managed = load.other("hermes_cli.managed_scope:load_managed_config");
    let managed = match managed.make("", ()).await? {
        Some(managed) => managed.call("get", ["kanban"]).await?,
        None => Value::Null,
    };
    // The settings of the company can replace a limit of the file, also with nothing.
    let managed = Dictionary::or_empty(Some(&managed));
    let is_lost = |key: &str| {
        !managed.has(key) && !written.value(key).is_null() && settings.value(key).is_null()
    };
    if let Some(key) = CAPS.into_iter().find(|key| is_lost(key)) {
        let reason =
            format!("the load lost kanban.{key} that config.yaml sets (a save interleaved it)");
        return Err(untrusted(&reason));
    }
    let mut caps = Dictionary::default();
    caps.put(CAPS[0], spawn_cap(settings.value(CAPS[0]))?);
    let running = positive_cap(RUNNING, &settings.value(RUNNING))?;
    let running: Value = load.function(LIMIT, [running]).await?;
    caps.put(RUNNING, running);
    caps.put(
        PER_PROFILE,
        positive_cap(PER_PROFILE, &settings.value(PER_PROFILE))?,
    );
    Ok(caps)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn settings(content: &Value) -> Dictionary {
        Dictionary::or_empty(Some(content))
    }

    #[test]
    fn a_wrong_limit_of_failures_gives_the_default() {
        let limit = |raw: Value| failure_limit(&settings(&json!({"failure_limit": raw})), 2);
        assert_eq!(limit(json!("5")), 5);
        assert_eq!(limit(json!(0)), 2);
        assert_eq!(limit(json!("many")), 2);
        assert_eq!(limit(Value::Null), 2);
        assert_eq!(failure_limit(&settings(&json!({})), 2), 2);
    }

    #[test]
    fn a_yes_is_no_limit() {
        assert!(spawn_cap(json!(true)).is_err());
        assert!(spawn_cap(json!("3")).is_err());
        assert_eq!(spawn_cap(json!(0)).ok(), Some(json!(0)));
        assert!(positive_cap(RUNNING, &json!(0)).is_err());
        assert_eq!(positive_cap(RUNNING, &json!("4")).ok(), Some(Some(4)));
    }

    #[test]
    fn an_empty_name_is_no_default_worker() {
        let name = |raw: Value| default_assignee(&settings(&json!({"default_assignee": raw})));
        assert_eq!(name(json!("  ")).ok(), Some(None));
        assert_eq!(name(json!(" anna ")).ok(), Some(Some("anna".to_owned())));
        assert!(name(json!(5)).is_err());
    }
}
