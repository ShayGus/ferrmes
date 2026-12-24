//! Answers that did not arrive: which adapter sends them again, and the start of this work when the connector is there
//! again.

use serde_json::{Map, Value, json};

use crate::gateway::{
    apps::kit::{is_set, text_of},
    commands::step::{Step, except, is_a, log_error},
    python::{is_true, repr, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Truth, Tuple, is_word},
    },
};

type Known = Map<String, Value>;

const NO_LINE: &str = "relay transport not connected";
/// The relay itself gives these answers, before anything goes over the line.
const NOT_SENT: [&str; 2] = [NO_LINE, "relay transport closed"];
/// The mark in a row that nothing went over the line.
const WROTE_NOTHING: &str = "_relay_wrote_nothing";
const WORKERS: &str = "_relay_replay_workers";
const REPLAY: &str = "gateway.relay.obligation_replay:_schedule_replay.<locals>.replay";
const READY: &str =
    "gateway.relay.obligation_replay:wire_relay_obligation_replay.<locals>.platform_ready";

macro_rules! replay {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.obligation_replay:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, "gateway.relay.obligation_replay:logger");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    replay!(
        "relay_obligation_adapter",
        |any, platform: Value, profile: Value| async {
            relay_for(&any.given("runner"), &platform, &profile).await
        }
    ),
    replay!("relay_fronted_platforms", |any| async {
        apps_of(&any.given("adapter")).await
    }),
    replay!("relay_refused_before_sending", |any, row: Known| async {
        if row.get(WROTE_NOTHING) != Some(&json!(true)) || !is_relay(&any.given("adapter")).await? {
            return Ok(false);
        }
        let result = any.given("result");
        let error: Option<Value> = result.known_field("error").await?;
        if !NOT_SENT.contains(&text_of(error.as_ref()).as_str()) {
            return Ok(false);
        }
        let message: Option<Value> = result.known_field("message_id").await?;
        let raw: Option<Value> = result.known_field("raw_response").await?;
        let raw = raw.unwrap_or_default();
        // A message with a number, or a doubt, can be in the chat already.
        Ok(!message.is_some_and(|message| is_true(&message))
            && !raw.get("ambiguous").is_some_and(is_true))
    }),
    replay!("record_delivered", |any, obligation_id: Value| async {
        // Without this line, the next start sends the answer again.
        for delay in [0.0, 0.05, 0.25, 1.0] {
            if delay > 0.0 {
                own(any, "asyncio.sleep").call::<Value>("", [delay]).await?;
            }
            let write = Object::name("gateway.delivery_ledger:mark_delivered");
            let write = own(any, "asyncio.to_thread").call::<Value>("", (write, &obligation_id));
            match except(write.await)? {
                Ok(_) => return Ok(true),
                Err(error) => {
                    let text = "delivery ledger update failed";
                    log_error(any, "gateway.run", "debug", text, &error).await?;
                }
            }
        }
        let id = str_of(&obligation_id);
        tracing::warn!(
            "obligation {id} was redelivered but could not be recorded; the next boot may send it again with a \
             recovery marker"
        );
        Ok(false)
    }),
    replay!("relay_platform_ready", |any, platform: Value| async {
        is_ready(&any.given("adapter"), &platform).await
    }),
    replay!("resolve_obligation_adapter", |any, row: Known| async {
        adapter_for(any, &row).await
    }),
    replay!(
        "send_relay_obligation",
        |any, row: Known, content: Value, metadata: Option<Known>| async {
            send(any, &row, &content, metadata.unwrap_or_default()).await
        }
    ),
    replay!("_schedule_replay", |any, platform: Value| async {
        start(&any.given("runner"), &any.given("adapter"), &platform).await
    }),
    flow!(
        "gateway.relay.obligation_replay:_schedule_replay.<locals>.replay",
        |call, platform: Value| async {
            let (runner, adapter) = (
                Live::argument(call, "runner"),
                Live::argument(call, "adapter"),
            );
            let key = Live::argument(call, "key");
            let done = send_all(&runner, &adapter, &platform, &key).await;
            runner
                .later(&format!("{WORKERS}.pop"), (key, Value::Null))
                .await?;
            done
        }
    ),
    replay!("wire_relay_obligation_replay", |any| async {
        let adapter = any.given("adapter");
        let path = "_transport.set_platform_ready_handler";
        if adapter.child(path).await?.is_none() {
            return Ok(());
        }
        let known = json!({"runner": any.given("runner"), "adapter": &adapter});
        let ready = any.callback(READY, known, &["platform_name"]).await?;
        adapter.call::<Value>(path, [ready]).await?;
        Ok(())
    }),
    inner!(READY, |call, platform_name: Value| async {
        let runner = Live::argument(call, "runner");
        let platform = runner.other("gateway.relay.obligation_replay:Platform");
        let platform = platform.call::<Value>("", [platform_name]);
        let platform = match platform.await {
            Err(error) if is_a(&runner, &error, &["builtins:ValueError"]).await? => return Ok(()),
            platform => platform?,
        };
        start(&runner, &Live::argument(call, "adapter"), &platform).await
    }),
    replay!("replay_on_relay_replacement", |any| async {
        let (runner, adapter) = (any.given("runner"), any.given("adapter"));
        for platform in apps_of(&adapter).await? {
            if is_responsible(&runner, &adapter, &platform).await?
                && is_ready(&adapter, &platform).await?
            {
                start(&runner, &adapter, &platform).await?;
            }
        }
        Ok(())
    }),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.relay.obligation_replay:{name}"))
}

/// The name of a chat app, for a part of an enumeration.
fn name_of(platform: &Value) -> &Value {
    platform.get("v").unwrap_or(platform)
}

async fn is_relay(adapter: &Live<'_>) -> Step<bool> {
    let app: Option<Value> = adapter.known_field("platform").await?;
    Ok(app.is_some_and(|app| is_word(&app, "relay")))
}

/// The relay, when it sends the answers for this chat app. A bot of the gateway itself comes first, also when it has no
/// line now.
async fn relay_for<'a>(
    runner: &Live<'a>,
    platform: &Value,
    profile: &Value,
) -> Step<Option<Live<'a>>> {
    let is_main = profile.is_null() || *profile == "" || *profile == "default";
    let has = "adapters.__contains__";
    if !is_main || runner.call::<bool>(has, [platform]).await? {
        return Ok(None);
    }
    let relay = Object::name("gateway.config:Platform.RELAY");
    let Some(relay) = runner.make("adapters.get", [relay]).await? else {
        return Ok(None);
    };
    if let Some(apps) = runner.child("config.platforms").await?
        && let Some(app) = apps.make("get", [platform]).await?
        && app.field::<Truth>("enabled").await?.0
    {
        return Ok(None);
    }
    if relay.child("fronts_platform").await?.is_none()
        || !relay.call::<Truth>("fronts_platform", [platform]).await?.0
    {
        return Ok(None);
    }
    Ok(Some(relay))
}

async fn is_responsible(runner: &Live<'_>, adapter: &Live<'_>, platform: &Value) -> Step<bool> {
    match relay_for(runner, platform, &Value::Null).await? {
        Some(relay) => relay.same(adapter).await,
        None => Ok(false),
    }
}

/// The chat apps of the connector. An app of a plugin is not in the enumeration, so the names of the connector are the
/// only whole list.
async fn apps_of(adapter: &Live<'_>) -> Step<Vec<Value>> {
    let bots: Option<Option<Vec<_>>> = adapter.known_field("_transport._identities").await?;
    let bots: Vec<Tuple<(Value, Value)>> = bots.flatten().unwrap_or_default();
    let mut names = Vec::new();
    let mut apps = Vec::new();
    for bot in bots {
        let name = str_of(&bot.items.0);
        if names.contains(&name) {
            continue;
        }
        let class = own(adapter, "Platform");
        match class.call::<Value>("", [&name]).await {
            Ok(app) => apps.push(app),
            Err(error) if is_a(adapter, &error, &["builtins:ValueError"]).await? => {}
            Err(error) => return Err(error),
        }
        names.push(name);
    }
    Ok(apps)
}

async fn is_ready(adapter: &Live<'_>, platform: &Value) -> Step<bool> {
    let path = "_transport.is_platform_ready";
    if adapter.child(path).await?.is_none() {
        return Ok(true);
    }
    let is_ready: Truth = adapter.call(path, [name_of(platform)]).await?;
    Ok(is_ready.0)
}

/// The adapter for one saved answer. Without one, the row goes back to the list, and the work costs no try.
async fn adapter_for<'a>(any: &Live<'a>, row: &Known) -> Step<Option<Live<'a>>> {
    let runner = any.given("runner");
    let id = row.get("obligation_id").cloned().unwrap_or_default();
    let platform = match row.get("platform") {
        Some(name) => match own(any, "Platform").call::<Value>("", [name]).await {
            Ok(platform) => Some(platform),
            Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => None,
            Err(error) => return Err(error),
        },
        None => None,
    };
    let Some(platform) = platform else {
        let name = repr(row.get("platform").unwrap_or(&Value::Null));
        tracing::debug!("obligation {}: unknown platform {name}", str_of(&id));
        return Ok(None);
    };
    let profile = row.get("profile");
    let mut adapter = if let Some(profile) = profile {
        runner
            .make("_authorization_adapter", (&platform, profile))
            .await?
    } else {
        runner.make("adapters.get", [&platform]).await?
    };
    if adapter.is_none() {
        let profile = profile.unwrap_or(&Value::Null);
        adapter = relay_for(&runner, &platform, profile).await?;
    }
    if let (Some(found), Some(wanted)) = (&adapter, any.given_or_none("relay_adapter"))
        && !found.same(&wanted).await?
    {
        adapter = None;
    }
    let mut waits = false;
    if let Some(found) = adapter {
        waits = is_relay(&found).await?
            && !is_word(&platform, "relay")
            && !is_ready(&found, &platform).await?;
        if !waits {
            return Ok(Some(found));
        }
    }
    // The time limit of the chat app must stay in the row. Each other error waits for the next line.
    let last = text_of(row.get("last_error"));
    let ask = "gateway.delivery_ledger:is_flood_error";
    let error = if any.function::<Truth>(ask, [&last]).await?.0 {
        last
    } else if waits {
        NO_LINE.to_owned()
    } else {
        "send_path_degraded".to_owned()
    };
    let text = "failed to release undispatched runtime obligation %s";
    give_back(&runner, &id, text, &error).await?;
    Ok(None)
}

async fn give_back(runner: &Live<'_>, id: &Value, text: &str, error: &str) -> Step<()> {
    let named = json!({"error": error});
    let give = "_release_runtime_claim_quiet";
    runner.call_named::<Value>(give, (id, text), named).await?;
    Ok(())
}

/// Sends a saved answer over the relay. The row has the way to the chat: now another person can write there.
async fn send(any: &Live<'_>, row: &Known, text: &Value, mut known: Known) -> Step<Value> {
    let (runner, adapter) = (any.given("runner"), any.given("adapter"));
    let field = |name: &str| row.get(name).cloned().unwrap_or_default();
    let platform = own(any, "Platform")
        .call::<Value>("", [field("platform")])
        .await?;
    let way = field("routing_metadata");
    let way = way.as_object().cloned().unwrap_or_default();
    if !is_set(&way, "scope_id") && !is_set(&way, "user_id") {
        let text = "failed to defer unrouted relay obligation %s";
        let error = "relay routing metadata unavailable";
        give_back(&runner, &field("obligation_id"), text, error).await?;
        return Ok(Value::Null);
    }
    known.extend(way);
    let count = "_transport.write_attempts";
    let before: Option<Value> = adapter.known_field(count).await?;
    let named = json!({"metadata": known, "replay": true});
    let args = (platform, field("chat_id"), text);
    let result = adapter.make_named("send_for_platform", args, named).await?;
    let after: Option<Value> = adapter.known_field(count).await?;
    let wrote_nothing = before.as_ref().is_some_and(Value::is_i64) && before == after;
    any.given("row")
        .put("", WROTE_NOTHING, wrote_nothing)
        .await?;
    Ok(json!(result))
}

/// Starts the task that sends the saved answers of one chat app. There is only one task for each app, and a new start
/// only gives it one more round.
async fn start(runner: &Live<'_>, adapter: &Live<'_>, platform: &Value) -> Step<()> {
    if !runner.field::<Truth>("_running").await?.0
        || !is_responsible(runner, adapter, platform).await?
    {
        return Ok(());
    }
    if runner.child(WORKERS).await?.is_none() {
        runner.set(WORKERS, json!({})).await?;
    }
    let id: Value = runner.function("builtins:id", [adapter]).await?;
    let name = str_of(name_of(platform));
    let key = Tuple { items: (id, &name) };
    if runner
        .call::<bool>(&format!("{WORKERS}.__contains__"), [&key])
        .await?
    {
        return runner.put(WORKERS, key, true).await;
    }
    runner.put(WORKERS, &key, false).await?;
    let known = json!({"runner": runner, "adapter": adapter, "platform": platform, "key": key});
    let Some(work) = runner.callback(REPLAY, known, &[]).await? else {
        return Ok(());
    };
    // The reader of the line must stay free, because it brings the answers of the connector.
    let work = work.later("", ()).await?;
    let named = json!({"name": format!("relay-obligation-replay:{name}")});
    let begin = own(runner, "asyncio");
    let task = begin.later_named("create_task", [work], named).await?;
    let tasks = runner.part("_background_tasks").await?;
    runner.later("_track_task_in", (tasks, &task)).await?;
    let late = "relay obligation replay failed";
    let late = runner.part_of("_late_failure_callback", [late]).await?;
    if let Some(task) = task {
        task.call::<Value>("add_done_callback", [late]).await?;
    }
    Ok(())
}

async fn send_all(
    runner: &Live<'_>,
    adapter: &Live<'_>,
    platform: &Value,
    key: &Live<'_>,
) -> Step<()> {
    loop {
        let named = json!({"relay_adapter": adapter});
        let work = "_redeliver_failed_obligations_for_platform";
        runner.call_named::<Value>(work, [platform], named).await?;
        let again: Truth = runner
            .call(&format!("{WORKERS}.__getitem__"), [key])
            .await?;
        runner.put(WORKERS, key, false).await?;
        if !again.0
            || !runner.field::<Truth>("_running").await?.0
            || !is_responsible(runner, adapter, platform).await?
        {
            return Ok(());
        }
    }
}
