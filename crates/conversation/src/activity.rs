//! What a chat does now: `agent.session_activity`. The environment of a terminal: `agent.session_client_env`. Which
//! notices a person sees: `agent.notification_presentation`.

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use crate::{
    loose::{Float, dict, whole},
    python::strip,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{inner, plain},
        values::{Items, is_true},
    },
    step::{self, Step, new},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "agent.session_activity:compaction_persists_session_activity",
        |call| {
            let trigger: Option<String> = call.get("trigger")?;
            let agent = Live::argument(&call, "agent");
            match trigger.as_deref() {
                Some("cache_expiry") => Ok(false),
                Some("idle") => {
                    let holder = agent
                        .known_field::<Value>("_active_session_turn_lease_holder")
                        .await;
                    holder.map(|holder| {
                        holder.is_some_and(|holder| holder.is_string() && is_true(&holder))
                    })
                }
                _ => Ok(true),
            }
        }
    ),
    function!("agent.session_activity:format_iteration_progress", |call| {
        let (count, limit): (Value, Value) =
            (call.get("api_call_count")?, call.get("max_iterations")?);
        let (key, named) = match limit_of(&limit) {
            Some(limit) => ("bounded", json!({"n": count, "max": limit})),
            None => ("unbounded", json!({"n": count})),
        };
        let translate = Live::name(&call, "agent.session_activity:t");
        translate
            .call_named::<String>("", [format!("display.iteration_progress.{key}")], named)
            .await
    }),
    function!("agent.session_activity:AwakeIdleMeter.__init__", |call| {
        Meter::start(&Live::argument(&call, "self")).await
    }),
    function!("agent.session_activity:AwakeIdleMeter.measure", |call| {
        let idle: Float = call.get("idle_s")?;
        Meter::measure(&Live::argument(&call, "self"), idle.0).await
    }),
    function!("agent.session_client_env:client_env_rules", |call| {
        let (config, local): (Value, Value) = (call.get("config")?, call.get("local")?);
        rules_for(
            &Live::name(&call, "agent.session_client_env:BEHAVIOUR_ENV"),
            &config,
            is_true(&local),
        )
        .await
    }),
    Rule::plain(
        "agent.session_client_env:normalise_client_env",
        &[],
        |call| {
            let (value, rules) = (call.get("value")?, call.get("rules")?);
            Some(crate::rules::Answer::result(checked(&value, &rules)))
        },
    ),
    inner!("agent.session_client_env:client_env_scope", |call| async {
        let near = Live::name(call, "agent.session_client_env:_BOUND");
        let local = near.given("local").is_true().await?;
        let bound = match near.given_or_none("env") {
            Some(env) => json!(new(
                "builtins:tuple",
                [json!([env, local, near.given("rules")])],
                json!({})
            )),
            None => Value::Null,
        };
        step::bound(call, "agent.session_client_env:_BOUND", bound).await
    }),
    function!("agent.session_client_env:session_env", |call| {
        let (name, default): (String, Value) = (call.get("name")?, call.get("default")?);
        session_env(
            &Live::name(&call, "agent.session_client_env:_BOUND"),
            &name,
            default,
        )
        .await
    }),
    plain!(
        "agent.notification_presentation:diagnostic_process_event",
        &[],
        |call, event: Map<String, Value>| {
            let kind = event.get("type").and_then(Value::as_str);
            event.get("task_failure_notice").is_some_and(is_true)
                || matches!(
                    kind,
                    Some("watch_disabled" | "watch_overflow_tripped" | "watch_overflow_released")
                )
        }
    ),
    function!(
        "agent.notification_presentation:event_presentation_muted",
        |call| {
            let (event, chat): (String, Value) = (call.get("event")?, call.get("session_id")?);
            let muted = Live::name(&call, "agent.notification_presentation:_muted_surface");
            muted
                .call::<Value>("get", ())
                .await
                .map(|muted| muted == chat && is_free(&event))
        }
    ),
    inner!(
        "agent.notification_presentation:notification_turn",
        |call| async {
            let near = Live::name(call, "agent.notification_presentation:_muted_surface");
            if !near.given("muted").is_true().await? {
                return call.give::<Value>(Value::Null).await.map(drop);
            }
            quiet_turn(call, &near).await
        }
    ),
];

/// A limit of steps, if there is one. `sys.maxsize` means that there is none.
fn limit_of(value: &Value) -> Option<i64> {
    let limit = match value {
        Value::Bool(_) => whole(value),
        value => crate::python::whole_number(value)?,
    };
    (limit < i64::MAX).then_some(limit)
}

/// Takes the sleep of a computer out of the time without work. The clock of the day runs on while a computer sleeps,
/// and the other clock does not.
struct Meter;

impl Meter {
    async fn clocks(meter: &Live<'_>) -> Step<(f64, f64)> {
        let clock = |name: &str| {
            meter.function::<Float>(&format!("agent.session_activity:time.{name}"), ())
        };
        Ok((clock("time").await?.0, clock("monotonic").await?.0))
    }

    async fn start(meter: &Live<'_>) -> Step<()> {
        let (day, awake) = Self::clocks(meter).await?;
        meter.set("_wall", day).await?;
        meter.set("_mono", awake).await?;
        meter.set("_asleep_s", 0.0).await
    }

    async fn measure(meter: &Live<'_>, idle: f64) -> Step<f64> {
        let (day, awake) = Self::clocks(meter).await?;
        let (old_day, old_awake): (f64, f64) =
            (meter.field("_wall").await?, meter.field("_mono").await?);
        let slept = ((day - old_day) - (awake - old_awake)).max(0.0);
        // After new work, all older sleep was before it.
        let older: f64 = if idle < day - old_day {
            0.0
        } else {
            meter.field("_asleep_s").await?
        };
        let asleep = (older + slept).min(idle + slept).max(0.0);
        meter.set("_wall", day).await?;
        meter.set("_mono", awake).await?;
        meter.set("_asleep_s", asleep).await?;
        Ok((idle - asleep).max(0.0))
    }
}

/// Which variables of a terminal a chat keeps.
async fn rules_for(near: &Live<'_>, config: &Value, is_local: bool) -> Step<Value> {
    let list = async |name: &str| {
        let names: Items<String> = near
            .other(&format!("agent.session_client_env:{name}"))
            .field("")
            .await?;
        Ok::<_, HermesError>(names.0)
    };
    let of_host = list("HOST_BEHAVIOUR").await?;
    let mut behaviour = list("BEHAVIOUR_ENV").await?;
    behaviour.retain(|name| is_local || !of_host.contains(name));
    let (mut names, mut starts) = (Vec::new(), Vec::new());
    if is_local {
        names = list("TOOL_ENV").await?;
        let own = config["terminal"]["client_env_passthrough"].as_array();
        let own = own
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(strip);
        names.extend(own.filter(|name| !name.is_empty()).map(str::to_owned));
        names.sort();
        names.dedup();
        starts = list("TOOL_ENV_PREFIXES").await?;
    }
    let secret: Items<String> = near
        .other("tools.code_execution_env:_SECRET_SUBSTRINGS")
        .field("")
        .await?;
    Ok(json!({"behaviour": behaviour, "names": names, "prefixes": starts, "secret": secret.0}))
}

fn has(list: &Value, name: &str) -> bool {
    list.as_array()
        .is_some_and(|list| list.iter().any(|known| known == name))
}

/// A variable with a login never goes to a tool, also when its name is on a list.
fn is_kept(name: &str, rules: &Value) -> bool {
    let any = |list: &Value, test: &dyn Fn(&str) -> bool| {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(test)
    };
    let large = name.to_uppercase();
    let is_hidden =
        any(&rules["secret"], &|part| large.contains(part)) || name.starts_with("HERMES_");
    has(&rules["behaviour"], name)
        || !is_hidden
            && (has(&rules["names"], name)
                || any(&rules["prefixes"], &|start| name.starts_with(start)))
}

fn checked(value: &Value, rules: &Value) -> Result<Value, HermesError> {
    let wrong = || {
        let text = "client_env must be a map of variable names to string values";
        HermesError::new("builtins:ValueError", text)
    };
    let sent = dict(value)
        .filter(|sent| sent.len() <= 256)
        .ok_or_else(wrong)?;
    let mut size = 0;
    let mut kept = Map::new();
    let mut names: Vec<_> = sent.iter().collect();
    names.sort_by_key(|(name, _)| *name);
    for (name, value) in names {
        size += name.chars().count() + value.as_str().ok_or_else(wrong)?.chars().count();
        if rules.is_null() || is_kept(name, rules) {
            kept.insert(name.clone(), value.clone());
        }
    }
    if size > 256 * 1024 {
        Err(wrong())
    } else {
        Ok(kept.into())
    }
}

async fn session_env(bound: &Live<'_>, name: &str, default: Value) -> Step<Value> {
    if let Some(bound) = bound.make("get", ()).await? {
        let of_host: Items<String> = bound
            .other("agent.session_client_env:HOST_BEHAVIOUR")
            .field("")
            .await?;
        let is_local = async { bound.value::<Value>(1).await.map(|local| is_true(&local)) };
        if !of_host.0.iter().any(|known| known == name) || is_local.await? {
            let env: Map<String, Value> = bound.value(0).await?;
            return Ok(env.get(name).cloned().unwrap_or(default));
        }
    }
    bound
        .function("agent.session_client_env:os.getenv", (name, default))
        .await
}

/// Texts and pictures of a turn, but no question to a person and no result of one.
fn is_free(event: &str) -> bool {
    matches!(
        event,
        "message.start"
            | "message.delta"
            | "message.interim"
            | "message.complete"
            | "reasoning.delta"
            | "thinking.delta"
            | "status.update"
            | "notification.show"
            | "tool.start"
            | "tool.complete"
            | "tool.generating"
            | "error"
            | "reaction"
    )
}

/// The agent works and shows nothing. All its functions for the screen come back at the end.
async fn quiet_turn(call: &Call, near: &Live<'_>) -> Step<()> {
    let agent = near.given("agent");
    let shown = near.other("agent.notification_presentation:_PRESENTATION_CALLBACKS");
    let shown: Items<String> = shown.field("").await?;
    let flags = ["suppress_status_output", "_mute_notification_reply"];
    let mut old = Vec::new();
    for name in shown.0.iter().map(String::as_str).chain(flags) {
        let has = near
            .function::<bool>("builtins:hasattr", (&agent, name))
            .await?;
        old.push((
            name,
            if has {
                Some(agent.child(name).await?)
            } else {
                None
            },
        ));
    }
    let token = near.part_of("set", [near.given("session_id")]).await?;
    let work = async {
        for name in &shown.0 {
            agent.set(name, Value::Null).await?;
        }
        for name in flags {
            agent.set(name, true).await?;
        }
        call.give::<Value>(Value::Null).await.map(drop)
    };
    let work = work.await;
    for (name, value) in old {
        match value {
            Some(value) => agent.set(name, value).await?,
            None => {
                near.function::<()>("builtins:delattr", (&agent, name))
                    .await?;
            }
        }
    }
    near.call::<()>("reset", [token]).await?;
    work
}
