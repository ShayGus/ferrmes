//! Whether the connection to Discord still works.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, fields};
use crate::gateway::{
    commands::{
        function,
        loose::dict,
        step::{Step, except},
    },
    python::{number, repr, strip},
    rules::{Rule, live::Live, values::Object},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._read_websocket_health",
        |call| {
            let problem = problem(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "client"),
            )
            .await;
            problem
                .map(|problem| json!({"$tuple": [problem.is_none(), problem.unwrap_or("healthy")]}))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._text_batch_flush_deadline_seconds",
        |call| {
            let read = Live::name(&call, "plugins.platforms.discord.adapter:os.getenv");
            read.call::<String>("", ("HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT", ""))
                .await
                .map(|raw| {
                    // The gateway stops an app after 5 seconds. The last texts must go out before.
                    const USUAL: f64 = 5.0;
                    let most = number(&strip(&raw).into())
                        .filter(|most| *most > 0.0)
                        .unwrap_or(USUAL);
                    let rest = (most * 0.2).max(0.5);
                    (most - rest).max(1.0).min(most * 0.9)
                })
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._config_value",
        |call| {
            let (key, default): (String, Value) = (call.get("key")?, call.get("default")?);
            let variable: Option<String> = call.get("env_key")?;
            own_value(&Live::argument(&call, "self"), &key, variable, default).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._liveness_knob",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let named = json!({"env_key": me.given("env_key")});
                let own: Value = me
                    .call_named(
                        "_config_value",
                        (me.given("key"), me.given("default")),
                        named,
                    )
                    .await?;
                let kind = me.given("cast");
                let size = if own.is_boolean() { None } else { number(&own) };
                let is_whole = kind.same(&me.other("builtins:int")).await?;
                let is_good = |size: &f64| {
                    size.is_finite() && *size >= 0.0 && (!is_whole || size.fract() == 0.0)
                };
                if let Some(size) = size.filter(is_good) {
                    return kind.call::<Value>("", [size]).await;
                }
                // A value that nobody can use stops the check, and the owner reads why.
                me.call::<IgnoredAny>("_warn_liveness_config_disabled", (me.given("key"), own))
                    .await?;
                kind.call("", [0]).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._finite_positive_config_float",
        |call| {
            let me = Live::argument(&call, "self");
            amount(
                &me,
                &me.given("key"),
                &me.given("default"),
                "float",
                &me.given("env_key"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._config_int",
        |call| {
            let me = Live::argument(&call, "self");
            amount(
                &me,
                &me.given("key"),
                &me.given("default"),
                "int",
                &me.given("env_key"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._warn_liveness_config_disabled",
        |call| {
            let (key, own): (String, Value) = (call.get("key")?, call.get("raw")?);
            let name = Live::argument(&call, "self").field::<String>("name").await;
            name.map(|name| {
            let what = if key == "websocket_event_max_silence_seconds" {
                "the event-silence dimension of the websocket liveness probe"
            } else {
                "the websocket liveness probe"
            };
            let own = repr(&own);
            tracing::warn!(
                "[{name}] Discord liveness knob {key}={own} is not a usable positive number; {what} is disabled by this value"
            );
        })
        }
    ),
    function!("plugins.platforms.discord.adapter:_unauthorized", |call| {
        let any = Live::name(&call, "plugins.platforms.discord.adapter:Platform.DISCORD");
        any.function::<Value>(&format!("{HERE}unauthorized_action_notice"), [&any])
            .await
    }),
    function!(
        "plugins.platforms.discord.adapter:_multiplex_active",
        |call| {
            let ask = Live::name(&call, "agent.secret_scope:is_multiplex_active");
            async {
                let answer = async { ask.part_of("", ()).await?.is_true().await };
                Step::Ok(except(answer.await)?.unwrap_or(false))
            }
            .await
        }
    ),
];

/// A value of the owner for this app, or else one from the environment.
async fn own_value(
    me: &Live<'_>,
    key: &str,
    variable: Option<String>,
    default: Value,
) -> Step<Value> {
    let extra: Option<Value> = me.known_field("config.extra").await?;
    let own = extra
        .as_ref()
        .and_then(dict)
        .and_then(|extra| extra.get(key));
    let own = match own.filter(|own| !own.is_null()) {
        Some(own) => own.clone(),
        None => match variable.filter(|name| !name.is_empty()) {
            Some(name) => {
                me.function(&format!("{HERE}_scoped_gate_env"), [name])
                    .await?
            }
            None => Value::Null,
        },
    };
    let is_there = !own.is_null() && own != "";
    Ok(if is_there { own } else { default })
}

async fn amount(
    me: &Live<'_>,
    key: &Live<'_>,
    default: &Live<'_>,
    kind: &str,
    variable: &Live<'_>,
) -> Step<Value> {
    let kind = Object::name(&format!("builtins:{kind}"));
    me.call_named(
        "_liveness_knob",
        (key, default, kind),
        json!({"env_key": variable}),
    )
    .await
}

/// What is wrong with the connection. A connection can look open while no event comes any more.
async fn problem(me: &Live<'_>, client: &Live<'_>) -> Step<Option<&'static str>> {
    let is_ready = async { client.part_of("is_ready", ()).await?.is_true().await };
    if !except(is_ready.await)?.unwrap_or(false) {
        return Ok(Some("not_ready"));
    }
    let is_closed = async { client.part_of("is_closed", ()).await?.is_true().await };
    if except(is_closed.await)?.unwrap_or(true) {
        return Ok(Some("client_closed"));
    }
    let socket = client.child("ws").await?;
    let is_open = async {
        match &socket {
            Some(socket) => match socket.child("open").await? {
                Some(open) => open.is_true().await,
                None => Ok(false),
            },
            None => Ok(false),
        }
    };
    match except(is_open.await)? {
        Ok(true) => {}
        Ok(false) => return Ok(Some("socket_closed")),
        Err(_) => return Ok(Some("socket_state_unavailable")),
    }
    let last: Option<Value> = match &socket {
        Some(socket) => socket.known_field("_keep_alive._last_ack").await?,
        None => None,
    };
    let Some(last) = last.as_ref().and_then(real) else {
        return Ok(Some("ack_unavailable"));
    };
    let limits = fields(
        me,
        &[
            "_heartbeat_ack_max_age_seconds",
            "_max_latency_seconds",
            "_event_max_silence_seconds",
            "_last_dispatched_event_monotonic",
        ],
    );
    let limits = limits.await?;
    let limit = |index: usize| limits.get(index).and_then(real);
    let now = async || me.function::<f64>("time:perf_counter", ()).await;
    let age = now().await? - last;
    if !age.is_finite() || limit(0).is_some_and(|most| age > most) {
        return Ok(Some("ack_stale"));
    }
    let delay: Option<Value> = client.known_field("latency").await?;
    let Some(delay) = delay
        .as_ref()
        .and_then(real)
        .filter(|delay| delay.is_finite())
    else {
        return Ok(Some("latency_non_finite"));
    };
    if limit(1).is_some_and(|most| delay > most) {
        return Ok(Some("latency_exceeded"));
    }
    // Before the first event there is no silence. The owner can switch this check off with 0.
    if let (Some(most), Some(last)) = (limit(2).filter(|most| *most > 0.0), limit(3))
        && now().await? - last > most
    {
        return Ok(Some("event_silence"));
    }
    Ok(None)
}

/// A number, also `inf` and `nan`, but not a text that looks like one.
fn real(value: &Value) -> Option<f64> {
    match value {
        Value::Number(value) => value.as_f64(),
        Value::Bool(value) => Some(f64::from(u8::from(*value))),
        other => other
            .get("$float")
            .and_then(Value::as_str)
            .and_then(|word| word.parse().ok()),
    }
}
