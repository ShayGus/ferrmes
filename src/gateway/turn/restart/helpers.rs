//! Helpers of an agent that stopped before they finished: the gateway starts them again, when the settings allow it.
//!
//! What is due and how often it can fail is a rule of the agent (`agent/subagents/auto_resume.py`). Here a helper
//! gets a parent again, and its answer goes to the chat where the work began.

use serde_json::{Value, json};

use super::super::tools::{or_nothing, set_all, sleep, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::{Dictionary, field, rows},
    },
    busy::{NONE, made},
    python::{repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Tuple, is_true},
    },
};

const START: &str = "gateway.run_auto_resume:tick_profiles.<locals>.start";
const AUTHORITY: &str = "gateway.session_authorities:active_authority";
const STAND_IN_FAILED: &str = "agent.subagents.auto_resume:STAND_IN_FAILED";
const ADMISSION_FAILED: &str = "agent.subagents.background:ADMISSION_FAILED";
const HOME: &str = "hermes_constants:get_hermes_home";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_auto_resume:_session_route",
        |call, unit: Value| async { route_of(&Live::argument(call, "unit"), &unit).await }
    ),
    turn!(
        "gateway.run_auto_resume:_session_source",
        |call, unit: Value| async {
            let run = Live::argument(call, "runner");
            let chat = or_nothing(field(&unit, "origin_session").unwrap_or(&Value::Null));
            let session = field(&unit, "origin_session_id").filter(|id| is_true(id));
            let Some(session) = session.filter(|_| chat.is_empty()) else {
                let event = json!({"session_key": chat});
                return run.make("_build_process_event_source", [event]).await;
            };
            let source = json!({
                "platform": Object::name("gateway.config:Platform.API_SERVER"),
                "chat_id": str_of(session),
            });
            let new = run.other("gateway.session:SessionSource");
            new.make_named("", NONE, source).await
        }
    ),
    turn!(
        "gateway.run_auto_resume:_stand_in_parent",
        |call, record: Value, route: Value| async {
            let run = Live::argument(call, "runner");
            Box::pin(stand_in(&run, &record, &route)).await
        }
    ),
    turn!(
        "gateway.run_auto_resume:_continue_as_parent",
        |call, record: Value, unit: Value| async {
            let run = Live::argument(call, "runner");
            Box::pin(go_on(&run, &record, &unit)).await
        }
    ),
    turn!(
        "gateway.run_auto_resume:_start_continue",
        |call, unit: Value| async {
            let run = Live::argument(call, "runner");
            let reset = "gateway.session_context:reset_session_vars";
            run.function::<Value>(reset, ()).await?;
            let route = run.other("gateway.run_auto_resume:_session_route");
            let route: Value = route.call("", [&unit]).await?;
            let mut settings = Dictionary::or_empty(Some(&route));
            let is_asked = field(&unit, "origin_session_id").is_some_and(is_true);
            // A program that asked over HTTP gets the result with its next question.
            settings.put("async_delivery", !is_asked);
            settings.put("cron_session", "");
            let set = run.other("gateway.session_context:set_session_vars");
            set.call_named::<Value>("", NONE, json!(settings)).await?;
            let profile = run
                .made_by("persistence_assembly:profile_scope", ())
                .await?;
            let store = run.other("persistence_assembly:open_persistence");
            let store = store.open("", [profile], json!({})).await?;
            let work = "gateway.run_auto_resume:_continue_as_parent";
            let [record, unit, message] = ["record", "unit", "message"].map(Object::argument);
            let work = run.function::<Value>(
                work,
                (&run, store.object().ok(), record, unit, route, message),
            );
            let done = work.await;
            let done = store.leave(done).await?;
            if field(&done, "status").is_some_and(|status| status == "dispatched") {
                return Ok(None);
            }
            let [reason, error, note] = ["reason", "error", "note"].map(|name| field(&done, name));
            let refused: Value = run.other(ADMISSION_FAILED).field("").await?;
            if reason == Some(&refused) {
                let error = error.map_or_else(|| "None".to_owned(), str_of);
                return Ok(Some(format!("{}: {error}", str_of(&refused))));
            }
            let text = [error, note]
                .into_iter()
                .flatten()
                .find(|text| is_true(text));
            let text = text.map(str_of);
            Ok(Some(text.unwrap_or_else(|| {
                "the continue returned no dispatch".into()
            })))
        }
    ),
    turn!("gateway.run_auto_resume:_profile_homes", |call| async {
        let run = Live::argument(call, "runner");
        let served: Option<Value> = run.known_field("_served_profile_homes").await?;
        let mut homes = Dictionary::or_empty(served.as_ref());
        let main: Option<Value> = run.known_field("_primary_profile_name").await?;
        let main = main.filter(is_true).unwrap_or_else(|| "default".into());
        let home: Value = run.function(HOME, ()).await?;
        if homes.get(&main).is_none() {
            homes.set(main, home);
        }
        let homes = homes.0.into_iter().map(|(name, home)| Tuple {
            items: (name, made("pathlib:Path", &[home])),
        });
        Ok(Vec::from_iter(homes))
    }),
    turn!("gateway.run_auto_resume:_capacity", |call| async {
        let any = Live::name(call, HOME);
        let most = "agent.subagents.config:_get_max_concurrent_children";
        let most: i64 = any.function(most, ()).await?;
        let home = any.make("", ()).await?;
        let count = any.other("agent.subagents.background:active_count");
        let count: i64 = count.call_named("", (), json!({"home": home})).await?;
        Ok(most - count)
    }),
    turn!("gateway.run_auto_resume:tick_profiles", |call| async {
        let run = Live::argument(call, "runner");
        let homes = "gateway.run_auto_resume:_profile_homes";
        let homes: Vec<Tuple<(Value, Value)>> = run.function(homes, [&run]).await?;
        let mut all: Vec<Value> = Vec::new();
        for Tuple {
            items: (name, home),
        } in homes
        {
            let scope = run.other("persistence_assembly:profile_scope");
            let scope = scope.make_named("", (), json!({"home": home})).await?;
            let has_store = run.other("persistence_assembly:store_exists");
            if !has_store.says("", [scope]).await? {
                continue;
            }
            if let Ok(resumed) = except(resume_in(&run, &home).await)? {
                all.extend(resumed);
            } else {
                let name = repr(&name);
                tracing::warn!("delegation auto-resume pass failed for profile {name}");
            }
        }
        Ok(all)
    }),
    inner!(START, |call| async {
        let run = Live::argument(call, "runner");
        let context = made("contextvars:copy_context", &NONE);
        let enter = made("builtins:getattr", &(context, "run"));
        let work = Object::name("gateway.run_auto_resume:_start_continue");
        let [record, unit, message] = ["record", "unit", "message"].map(Object::argument);
        let args = (enter, work, &run, record, unit, message);
        run.function::<Value>("operator:call", args).await
    }),
    turn!(
        "gateway.run_auto_resume:GatewayAutoResumeMixin._delegation_auto_resume_watcher",
        |call, interval: Value| async {
            let run = Live::argument(call, "self");
            // The apps connect first, and the chats of the last run come back.
            sleep(&run, 5).await?;
            while run.is_on("_running").await? {
                let work = Object::name("gateway.run_auto_resume:tick_profiles");
                let work = run.function::<Value>("asyncio:to_thread", (work, &run));
                if let Err(error) = except(work.await)? {
                    let error = error.text();
                    tracing::debug!("delegation auto-resume watcher error: {error}");
                }
                sleep(&run, &interval).await?;
            }
            Ok(())
        }
    ),
];

/// The way back to the chat of the parent, as arguments of `set_session_vars`.
async fn route_of(any: &Live<'_>, unit: &Value) -> Done<Value> {
    let text = |row: Option<&Value>, name: &str| {
        let value = row.and_then(|row| field(row, name));
        or_nothing(value.unwrap_or(&Value::Null))
    };
    let task = field(unit, "task");
    let key = text(Some(unit), "origin_session");
    let read = "gateway.session:parse_session_key";
    let parsed: Value = any.function(read, [&key]).await?;
    let known = |name: &str| text(Some(&parsed), name);
    let or = |first: String, second: String| if first.is_empty() { second } else { first };
    let asked = text(Some(unit), "origin_session_id");
    let is_asked = !asked.is_empty();
    let platform = if is_asked {
        "api_server".into()
    } else {
        known("platform")
    };
    let mut route = json!({
        "platform": platform,
        "chat_id": or(asked, known("chat_id")),
        "chat_type": known("chat_type"),
        "thread_id": known("thread_id"),
        "user_id": text(task, "user_id"),
        "user_name": text(task, "user_name"),
        "scope_id": or(text(task, "scope_id"), known("scope_id")),
        "session_key": key,
        "session_id": text(Some(unit), "parent_session_id"),
        "ui_session_id": text(Some(unit), "origin_ui_session_id"),
    });
    if is_asked {
        route["session_history_delivery"] = "1".into();
    }
    Ok(route)
}

/// A parent for the helper only: it has the model, the key and the chat of the real parent, and it takes no turn.
async fn stand_in<'a>(run: &Live<'a>, record: &Value, route: &Value) -> Done<Option<Live<'a>>> {
    let policy = match run.given("policy").child("").await? {
        Some(policy) if policy.is_true().await? => Some(policy),
        _ => None,
    };
    let source = Object::argument("source");
    let key = field(route, "session_key").filter(|key| is_true(key));
    let named = json!({"source": source, "session_key": key});
    let routing: Value = match &policy {
        Some(policy) => {
            let authority = run.made_by(AUTHORITY, [run]).await?;
            let routing = "gateway.session_worker_construct:session_routing";
            run.function(routing, (authority, policy)).await?
        }
        None => run.field("_provider_routing").await?,
    };
    let find = "_resolve_session_agent_runtime";
    let Tuple {
        items: (model, runtime),
    }: Tuple<(Value, Value)> = run.call_named(find, (), named.clone()).await?;
    let tier: Value = if let Some(policy) = &policy {
        policy.call("current_service_tier", (run, key)).await?
    } else {
        let tier = "_resolve_session_service_tier";
        run.call_named(tier, (), named).await?
    };
    let turn: Value = run
        .call_named(
            "_resolve_turn_agent_config",
            ("", model, runtime),
            json!({"tier": tier}),
        )
        .await?;
    let mut named = Dictionary::or_empty(field(&turn, "runtime"));
    let part = |of: &Value, name: &str| field(of, name).cloned().unwrap_or_default();
    let tools = Some(part(record, "toolsets")).filter(is_true);
    let needs = rows(&routing)
        .into_iter()
        .find(|(name, _)| *name == "require_parameters");
    let settings = [
        ("model", part(&turn, "model")),
        ("request_overrides", part(&turn, "request_overrides")),
        ("service_tier", tier),
        ("providers_allowed", part(&routing, "only")),
        ("providers_ignored", part(&routing, "ignore")),
        ("providers_order", part(&routing, "order")),
        ("provider_sort", part(&routing, "sort")),
        (
            "provider_require_parameters",
            needs.map_or(false.into(), |(_, needs)| needs.clone()),
        ),
        (
            "provider_data_collection",
            part(&routing, "data_collection"),
        ),
        ("quiet_mode", true.into()),
        ("verbose_logging", false.into()),
        ("session_id", part(route, "session_id")),
        ("platform", "gateway".into()),
        ("gateway_session_key", json!(key)),
        ("skip_memory", true.into()),
        ("skip_context_files", true.into()),
        ("session_db", json!(Object::argument("db"))),
        ("enabled_toolsets", json!(tools)),
    ];
    for (name, value) in settings {
        named.put(name, value);
    }
    let agent = run.other("run_agent:AIAgent");
    let agent = agent.make_named("", (), json!(named)).await?;
    if let Some(agent) = &agent {
        let off = [
            ("_end_session_on_close", false.into()),
            ("_oneshot_session", false.into()),
        ];
        set_all(agent, &off).await?;
    }
    Ok(agent)
}

/// The answer for a helper that has no parent. The next round tries it again.
async fn no_parent(run: &Live<'_>, error: &HermesError) -> Done<Value> {
    let start: String = run.other(STAND_IN_FAILED).field("").await?;
    let text = format!("{start}: {}: {}", error.class_name(), error.text());
    Ok(json!({"error": text}))
}

async fn go_on(run: &Live<'_>, record: &Value, unit: &Value) -> Done<Value> {
    let find = async {
        let chat = or_nothing(field(unit, "origin_session").unwrap_or(&Value::Null));
        let restore = "gateway.session_local_recovery:restore_completion_route";
        run.function::<Value>(restore, (run, chat)).await?;
        let source = "gateway.run_auto_resume:_session_source";
        let source = run.made_by(source, (run, unit)).await?;
        let policy = "gateway.session_policy:policy_for_source";
        let policy = run.made_by(policy, (run, &source)).await?;
        Ok((source, policy))
    };
    let (source, policy) = match except(find.await)? {
        Ok(found) => found,
        Err(error) => return no_parent(run, &error).await,
    };
    let has_policy = match &policy {
        Some(policy) => policy.is_true().await?,
        None => false,
    };
    let authority = if has_policy {
        run.made_by(AUTHORITY, [run]).await?
    } else {
        None
    };
    let work = async {
        let args = (
            run,
            Object::argument("db"),
            Object::argument("record"),
            source,
            Object::argument("route"),
            &policy,
        );
        let parent = "gateway.run_auto_resume:_stand_in_parent";
        let parent = run.made_by(parent, args).await;
        let parent = match except(parent.and_then(must))? {
            Ok(parent) => parent,
            Err(error) => {
                let id = str_of(field(record, "subagent_id").unwrap_or(&Value::Null));
                tracing::warn!("automatic resume of {id}: no stand-in parent");
                return no_parent(run, &error).await;
            }
        };
        let start = run.other("agent.subagents.continuation:continue_subagent");
        let args = (
            field(record, "subagent_id"),
            Object::argument("message"),
            &parent,
        );
        let named = json!({"background": true, "auto": true});
        let done = start.call_named::<Value>("", args, named).await;
        tell(&parent, "release_clients", ()).await?;
        run.function("json:loads", [done?]).await
    };
    let scope = run.other("gateway.session_policy:policy_scope");
    let named = json!({"authority": authority});
    scope.within_named("", [&policy], named, work).await
}

/// One look at the helpers of one profile, with the settings and the keys of that profile.
async fn resume_in(run: &Live<'_>, home: &Value) -> Done<Vec<Value>> {
    let scope = run.other("gateway.run:_profile_runtime_scope");
    let work = async {
        let known = json!({"runner": run});
        let start = run.callback(START, known, &["record", "unit", "message"]);
        let start = start.await?;
        let free = "gateway.run_auto_resume:_capacity";
        let free: Value = run.function(free, ()).await?;
        let tick = run.other("agent.subagents.auto_resume:tick");
        tick.call_named("", [start], json!({"capacity": free}))
            .await
    };
    scope.within("", (home, Value::Null), work).await
}
