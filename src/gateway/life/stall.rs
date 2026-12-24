//! Tells the user that a chat is stuck: a message waits, and the agent does nothing for minutes. This is the last part
//! of `gateway/run_watchers.py` of Hermes. The notice ends nothing.

use serde_json::{Map, Value, json};

use super::objects::{adapters, is_on, known_state, pairs, values, whole};
use crate::gateway::{
    commands::step::{Step, except},
    python::{is_true, repr, str_of},
    rules::{HermesError, Rule, live::Live, macros::flow, values::Tuple},
};

const NOW: &str = "gateway.run_watchers:time.time";
const SLEEP: &str = "gateway.run_watchers:asyncio.sleep";
const QUIET: &str = "gateway.run_watchers:resolve_session_idle_seconds_from_activity";
const TOLD: &str = "_session_stall_notified";
const LIMIT: &str = "gateway.run:_STALL_NOTIFY_SEND_TIMEOUT_SECONDS";
const SEND: &str =
    "gateway.run_watchers:GatewaySessionWatchersMixin._notify_session_stall.<locals>.send_notice";

/// A method of the gateway. The work gets the gateway itself.
macro_rules! method {
    ($name:literal, |$runner:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(concat!("gateway.run_watchers:", $name), |call $(, $param: $type)*| async {
            let $runner = &Live::argument(call, "self");
            $work.await
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    method!(
        "GatewaySessionWatchersMixin._session_stall_timeout_seconds",
        |runner| async {
            let read = "gateway.run:_float_env";
            let limit = ("HERMES_SESSION_STALL_TIMEOUT", 300);
            runner.function::<Value>(read, limit).await
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._session_activity_for_stall",
        |runner, session_key: Value| async {
            let agent = match runner.child("_running_agents").await? {
                Some(agents) => agents.make("get", [session_key]).await?,
                None => None,
            };
            let Some(agent) = agent else {
                return Ok(None);
            };
            let no_agent_yet = runner.other("gateway.run:_AGENT_PENDING_SENTINEL");
            if agent.same(&no_agent_yet).await? {
                return Ok(None);
            }
            let summary = except(agent.make("get_activity_summary", ()).await)?;
            let Some(summary) = summary.ok().flatten() else {
                return Ok(None);
            };
            let is_known = summary.is_one_of(&["builtins:dict"]).await?;
            Ok::<_, HermesError>(is_known.then_some(summary))
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._stall_candidates",
        |runner| async {
            let mut found = Map::new();
            for adapter in adapters(runner).await? {
                let Some(waiting) = adapter.child("_pending_messages").await? else {
                    continue;
                };
                for (key, event) in pairs(&waiting).await? {
                    let Some(event) = event else {
                        continue;
                    };
                    add(&mut found, &key, &adapter, &event);
                }
            }
            let Some(chats) = known_state(runner, "_sessions").await? else {
                return Ok(found);
            };
            for (key, chat) in pairs(&chats).await? {
                let is_new = key
                    .as_str()
                    .is_some_and(|key| !key.is_empty() && !found.contains_key(key));
                let Some(chat) = chat.filter(|_| is_new) else {
                    continue;
                };
                let queue = chat.part("conversation.queued_events").await?;
                if !queue.is_true().await? {
                    continue;
                }
                let Some(event) = queue.item(0).await? else {
                    continue;
                };
                if let Some(source) = event.child("source").await?
                    && let Some(adapter) = runner.make("_delivery_adapter_for", [source]).await?
                {
                    add(&mut found, &key, &adapter, &event);
                }
            }
            Ok::<_, HermesError>(found)
        }
    ),
    method!(
        "GatewaySessionWatchersMixin._check_session_stalls",
        |runner, timeout_seconds: Value| async { check(runner, &timeout_seconds).await }
    ),
    method!(
        "GatewaySessionWatchersMixin._notify_session_stall",
        |runner, session_key: Value, idle_seconds: f64, activity: Value, timeout_seconds: f64| async {
            notify(
                runner,
                &session_key,
                idle_seconds,
                &activity,
                timeout_seconds,
            )
            .await
        }
    ),
    flow!(SEND, |call, chat: Value, notice: Value| async {
        let adapter = Live::argument(call, "adapter");
        let about = json!({"metadata": adapter.given("metadata")});
        let send = adapter.later_named("send", (chat, notice), about).await?;
        let limit: Value = adapter.other(LIMIT).field("").await?;
        // A line that hangs must not stop the look at the other chats.
        let sent = adapter
            .other("gateway.run_watchers:asyncio.wait_for")
            .make_named("", [send], json!({"timeout": limit}))
            .await?;
        adapter.given("result").put("", "sent", sent).await
    }),
    method!(
        "GatewaySessionWatchersMixin._session_stall_watcher",
        |runner, interval: f64| async {
            // The apps connect again after a start, and that is no stuck chat.
            let first = interval.clamp(1.0, 30.0);
            runner.function::<Value>(SLEEP, [first]).await?;
            while is_on(runner, "_running").await? {
                let look = async {
                    let limit: f64 = runner.call("_session_stall_timeout_seconds", ()).await?;
                    if limit > 0.0 {
                        runner
                            .call::<Value>("_check_session_stalls", [limit])
                            .await?;
                    }
                    Ok(())
                };
                if let Err(error) = except(look.await)? {
                    let error = error.text();
                    tracing::debug!("Session stall watcher error: {error}");
                }
                let pause = "gateway.run_watchers:_interruptible_sleep";
                runner
                    .function::<Value>(pause, (runner, whole(interval.max(1.0))))
                    .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
];

fn add(found: &mut Map<String, Value>, key: &Value, adapter: &Live<'_>, event: &Live<'_>) {
    let Some(key) = key.as_str().filter(|key| !key.is_empty()) else {
        return;
    };
    let pair = Tuple {
        items: (adapter, event),
    };
    found.entry(key).or_insert_with(|| json!(pair));
}

/// The seconds since the last thing that the agent did. `None` is an agent that does not say it.
async fn quiet(runner: &Live<'_>, activity: &Value, now: f64) -> Step<Option<f64>> {
    let quiet = runner.other(QUIET);
    quiet.call_named("", [activity], json!({"now": now})).await
}

/// Looks at each chat with a waiting message. Returns the number of the notices.
async fn check(runner: &Live<'_>, limit: &Value) -> Step<u64> {
    let told = if let Some(told) = runner.child(TOLD).await? {
        told
    } else {
        runner.set(TOLD, json!({})).await?;
        runner.part(TOLD).await?
    };
    let now: f64 = runner.function(NOW, ()).await?;
    let waiting = runner.part_of("_stall_candidates", ()).await?;
    let mut count = 0;
    let mut keys = Vec::new();
    for (key, chat) in pairs(&waiting).await? {
        keys.push(key.clone());
        let Some(chat) = chat else {
            continue;
        };
        let activity: Value = runner.call("_session_activity_for_stall", [&key]).await?;
        let seconds = quiet(runner, &activity, now).await?;
        let mut about = json!({
            "timeout_seconds": limit, "idle_seconds": seconds, "has_pending_inbound": true,
        });
        let is_over: Value = runner
            .other("gateway.run_watchers:should_clear_session_stall_notification")
            .call_named("", (), about.clone())
            .await?;
        if is_true(&is_over) {
            told.call::<Value>("pop", (&key, Value::Null)).await?;
        }
        let Some(seconds) = seconds else {
            continue;
        };
        let is_told: Value = told.call("get", [&key]).await?;
        about["already_notified"] = is_true(&is_told).into();
        let is_stuck: Value = runner
            .other("gateway.run_watchers:should_emit_session_stall_notification")
            .call_named("", (), about)
            .await?;
        if !is_true(&is_stuck) {
            continue;
        }
        let activity = if is_true(&activity) {
            activity
        } else {
            json!({})
        };
        let (adapter, event) = (chat.item(0).await?, chat.item(1).await?);
        let notice = (key, adapter, event, seconds, activity, limit, &told);
        let is_sent: Value = runner.call("_notify_session_stall", notice).await?;
        count += u64::from(is_true(&is_sent));
    }
    for key in values(&told).await? {
        if !keys.contains(&key) {
            told.call::<Value>("pop", (key, Value::Null)).await?;
        }
    }
    Ok(count)
}

/// Whether a message still waits in this chat.
async fn waits(runner: &Live<'_>, key: &Value) -> Step<bool> {
    if let Some(waiting) = runner.given("adapter").child("_pending_messages").await?
        && waiting.make("get", [key]).await?.is_some()
    {
        return Ok(true);
    }
    let Some(chat) = runner.make("_peek_session_state", [key]).await? else {
        return Ok(false);
    };
    let queue = chat.part("conversation.queued_events").await?;
    queue.is_true().await
}

/// Tells one stuck chat. Only a notice that arrived, or one that cannot arrive, counts as told.
async fn notify(
    runner: &Live<'_>,
    key: &Value,
    seconds: f64,
    activity: &Value,
    limit: f64,
) -> Step<bool> {
    let told = runner.given("notified_map");
    let name = str_of(key);
    let minutes = (seconds / 60.0).floor().max(1.0);
    let word = |names: [&str; 2]| {
        let mut known = names.iter().filter_map(|name| activity.get(name));
        known
            .find(|word| is_true(word))
            .map_or_else(|| "unknown".to_owned(), str_of)
    };
    let last = word(["last_activity_desc", "last_activity_description"]);
    let from = word(["provenance", "last_activity_provenance"]);
    tracing::warn!(
        "Session stall detected: session={name} idle={seconds:.0}s (timeout={limit:.0}s, ~{minutes:.0} min); pending \
         inbound present | last_activity={last} | provenance={from} (agent.session_stall_timeout)"
    );
    let source = runner.given("pending_event").child("source").await?;
    let chat: Option<Value> = match &source {
        Some(source) => source.known_field("chat_id").await?,
        None => None,
    };
    let (Some(source), Some(chat)) = (source, chat.filter(is_true)) else {
        tracing::warn!("Session stall notify skipped (no chat_id): session={name}");
        told.call::<Value>("__setitem__", (key, true)).await?;
        return Ok(false);
    };
    // The notices for other chats took time. The agent can have gone on since then.
    let is_waiting = waits(runner, key).await?;
    let activity: Value = runner.call("_session_activity_for_stall", [key]).await?;
    let now: f64 = runner.function(NOW, ()).await?;
    let fresh = quiet(runner, &activity, now).await?;
    if !is_waiting || fresh.is_some_and(|fresh| fresh < limit) {
        let fresh = fresh.map_or(Value::Null, Into::into);
        tracing::info!(
            "Session stall notify aborted (no longer stale): session={name} pending={} fresh_idle={}",
            repr(&is_waiting.into()),
            repr(&fresh)
        );
        told.call::<Value>("pop", (key, Value::Null)).await?;
        return Ok(false);
    }
    match send(runner, &source, &chat, seconds).await {
        Ok(is_shown) => {
            // A user who wants no such notices does not get this one later.
            told.call::<Value>("__setitem__", (key, true)).await?;
            Ok(is_shown)
        }
        Err(error) if error.is("builtins:TimeoutError") => {
            let limit: f64 = runner.other(LIMIT).field("").await?;
            tracing::warn!(
                "Session stall notify send timed out after {limit:.0}s for {name}; will retry next tick"
            );
            Ok(false)
        }
        Err(error) if error.is_cancel() => Err(error),
        Err(error) => {
            let error = error.text();
            tracing::warn!("Session stall notify failed for {name}: {error}");
            Ok(false)
        }
    }
}

/// Sends the notice. Returns whether the settings of the user let it through.
async fn send(runner: &Live<'_>, source: &Live<'_>, chat: &Value, seconds: f64) -> Step<bool> {
    let about = runner.make("_thread_metadata_for_source", [source]).await?;
    let notice: Value = runner
        .function(
            "gateway.run_watchers:format_session_stall_notification",
            [seconds],
        )
        .await?;
    let result = runner.other("builtins:dict").part_of("", ()).await?;
    let known = json!({
        "adapter": runner.given("adapter"), "chat": runner.function::<String>("builtins:str", [chat]).await?,
        "notice": notice, "metadata": about, "result": result,
    });
    let send = runner.callback(SEND, known, &[]).await?;
    let home = runner
        .make("_resolve_profile_home_for_source", [source])
        .await?;
    let platform = source.child("platform").await?;
    let present = runner.other("gateway.warning_notifications:present_notification");
    let present = present.call_named::<Value>("", [send], json!({"platform": platform}));
    let is_shown = runner
        .other("gateway.run:_async_profile_runtime_scope")
        .within("", [home], present)
        .await?;
    if !is_true(&is_shown) {
        return Ok(false);
    }
    // An adapter often gives a result in place of an error.
    if let Some(sent) = result.make("get", ["sent"]).await? {
        let is_done: Option<Value> = sent.known_field("success").await?;
        if is_done == Some(Value::Bool(false)) {
            let why: Option<Value> = sent.known_field("error").await?;
            let why = why.map_or_else(
                || "send returned success=False".to_owned(),
                |why| str_of(&why),
            );
            return Err(HermesError::new("builtins:RuntimeError", why));
        }
    }
    Ok(true)
}
