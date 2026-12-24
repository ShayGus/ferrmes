//! The chat of a message: its key, the thread for the answer, the profile that serves it, and the values that the tools
//! of the agent read during a turn.

use serde_json::{Value, json};

use super::super::tools::{attributes, inside, or_nothing, quiet, set_all, some, tell};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, except, must, variable},
        dictionary::{Dictionary, is_dictionary},
    },
    busy::{NONE, made, partial},
    delivery::objects::translated,
    python::{parse, repr, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Truth, Tuple, is_true, is_word},
    },
};

const IS_RESTART: &str = ".self._restart_requested";
const REJECTED: &str = "gateway.profile_routing:ProfileRouteRejected";
/// The arguments that stay in Python.
const OWN: &[&str] = &["source", "context", "agent", "adapter", "platform"];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(
        "gateway.run:GatewayRunner._adapter_for_source",
        |call| async {
            let run = Live::argument(call, "self");
            let source = Object::argument("source");
            run.make("_delivery_adapter_for", [source]).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._session_key_for_source",
        |call| async { key_of(&Live::argument(call, "self")).await }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._normalize_source_for_session_key",
        |call| async {
            let run = Live::argument(call, "self");
            let source = Object::argument("source");
            // The next message finds its key after this step, so a command must do it too.
            let find = run.call::<Value>("_recover_telegram_topic_thread_id", [&source]);
            Ok(match quiet(find.await)? {
                None | Some(Value::Null) => json!(source),
                Some(thread) => json!({
                    (NEW.as_str()): "dataclasses:replace",
                    "args": [source],
                    "named": {"thread_id": thread},
                }),
            })
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._resolve_session_key_or_none",
        |call, session_key: Value| async {
            let is_there = Live::optional(call, "source").is_some();
            if is_true(&session_key) || !is_there {
                return Ok(session_key);
            }
            let run = Live::argument(call, "self");
            let key = run.call("_session_key_for_source", [Object::argument("source")]);
            Ok(quiet(key.await)?.unwrap_or_default())
        }
    )
    .keeps(OWN),
    plain!(
        "gateway.run:GatewayRunner._status_action_label",
        &[IS_RESTART],
        |call| {
            let is_restart: Truth = call.need(IS_RESTART)?;
            if is_restart.0 { "restart" } else { "shutdown" }
        }
    ),
    flow!(
        "gateway.run:GatewayRunner._status_action_gerund",
        |call| async {
            let run = Live::argument(call, "self");
            let key = if run.is_on("_restart_requested").await? {
                "gateway.busy.action_restarting"
            } else {
                "gateway.busy.action_shutting_down"
            };
            translated(&run, key, json!({})).await
        }
    ),
    flow!(
        "gateway.run:GatewayRunner._update_runtime_status",
        |call, gateway_state: Value, exit_reason: Value| async {
            let run = Live::argument(call, "self");
            if run.is_on("_startup_cleanup_only").await? {
                // The program never started. Its record keeps the reason.
                return Ok(());
            }
            // While the gateway ends, another program can ask what still works.
            let work: Value = if gateway_state == "draining" {
                run.call("_describe_active_work", ()).await?
            } else {
                Value::Null
            };
            let named = json!({
                "gateway_state": gateway_state,
                "exit_reason": exit_reason,
                "restart_requested": Object::argument("self._restart_requested"),
                "active_agents": run.call::<Value>("_active_work_count", ()).await?,
                "active_work": work,
            });
            let write = run.other("gateway.run:_write_runtime_status_quiet");
            write.call_named::<()>("", (), named).await
        }
    ),
    flow!(
        "gateway.run:GatewayRunner._active_profile_name",
        |call| async {
            let find = Live::name(call, "hermes_cli.profiles:get_active_profile_name");
            let name = quiet(find.call::<Value>("", ()).await)?;
            Ok(name.filter(is_true).unwrap_or_else(|| "default".into()))
        }
    ),
    flow!(
        "gateway.run:GatewayRunner._is_user_authorized_for_source",
        |call, allow_adapter_delegation: Truth| async {
            let run = Live::argument(call, "self");
            let named = if allow_adapter_delegation.0 {
                json!({})
            } else {
                json!({"allow_adapter_delegation": false})
            };
            for_owner(&run, "_is_user_authorized", named, json!({"settle": true})).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._admit_bot_message_for_source",
        |call| async {
            let run = Live::argument(call, "self");
            for_owner(&run, "_admit_bot_message", json!({}), json!({})).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._under_authorization_profile",
        |call, settle: Value| async {
            let run = Live::argument(call, "self");
            let source = Object::argument("source");
            let find = run.call::<Value>("_authorization_home_for_source", [source]);
            let home = find.await?;
            let check = run.other("gateway.run:_prefetch.under_authorization_home");
            let args = (home, Object::argument("check"));
            check.make_named("", args, json!({"settle": settle})).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._cache_session_source",
        |call, session_key: Value| async {
            if is_true(&session_key) && Live::optional(call, "source").is_some() {
                keep_source(&Live::argument(call, "self"), &session_key).await?;
            }
            Ok(())
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._get_cached_session_source",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            if !is_true(&session_key) {
                return Ok(None);
            }
            let Some(all) = run.child("_session_sources").await? else {
                return Ok(None);
            };
            let source = all.make("get", [&session_key]).await?;
            if source.is_some() {
                quiet(all.call::<Value>("move_to_end", [session_key]).await)?;
            }
            Ok(source)
        }
    ),
    flow!(
        "gateway.run:GatewayRunner._thread_metadata_for_source",
        |call, reply_to_message_id: Value| async {
            thread_of(&Live::argument(call, "source"), reply_to_message_id).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._thread_metadata_for_target",
        |call,
         platform: Value,
         chat_id: Value,
         thread_id: Value,
         chat_type: Value,
         reply_to_message_id: Value| async {
            if thread_id.is_null() {
                return Ok(None);
            }
            let run = Live::argument(call, "self");
            let named = json!({"chat_type": chat_type, "adapter": Object::argument("adapter")});
            let is_topic = run.call_named::<Truth>(
                "_is_telegram_dm_topic_target",
                (&platform, chat_id, &thread_id),
                named,
            );
            let mut all = Dictionary::default();
            all.put("thread_id", thread_id.clone());
            let answer = (!reply_to_message_id.is_null()).then(|| str_of(&reply_to_message_id));
            if is_topic.await?.0 {
                all.put("telegram_dm_topic_reply_fallback", true);
                // With this id a message finds the topic also when it answers no other message.
                let topic = str_of(&thread_id);
                if !["", "1"].contains(&topic.as_str()) {
                    all.put("direct_messages_topic_id", topic);
                }
                if let Some(answer) = &answer {
                    all.put("telegram_reply_to_message_id", answer.as_str());
                }
            }
            if is_word(&platform, "slack")
                && let Some(answer) = answer
            {
                all.put("message_id", answer);
            }
            Ok(Some(all))
        }
    )
    .keeps(&["adapter"]),
    flow!(
        "gateway.run:GatewayRunner._is_telegram_dm_topic_target",
        |call, platform: Value, chat_id: Value, thread_id: Value, chat_type: Value| async {
            if !is_word(&platform, "telegram") || thread_id.is_null() {
                return Ok(false);
            }
            if chat_type == "dm" {
                return Ok(true);
            }
            let Some(adapter) = Live::optional(call, "adapter") else {
                return Ok(false);
            };
            if !is_true(&chat_id) {
                return Ok(false);
            }
            let Some(find) = adapter.child("__class__._get_dm_topic_info").await? else {
                return Ok(false);
            };
            if !find.function::<bool>("builtins:callable", [&find]).await? {
                return Ok(false);
            }
            let topic = find.call::<Value>("", (&adapter, str_of(&chat_id), str_of(&thread_id)));
            let Ok(topic) = except(topic.await)? else {
                tracing::debug!("Failed to inspect Telegram DM topic metadata");
                return Ok(false);
            };
            Ok(is_dictionary(&topic))
        }
    )
    .keeps(&["adapter"]),
    flow!("gateway.run:GatewayRunner._set_session_env", |call| async {
        set_turn(&Live::argument(call, "self")).await
    })
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._clear_session_env",
        |call| async {
            let clear = Live::name(call, "gateway.session_context:clear_session_vars");
            tell(&clear, "", [Object::argument("tokens")]).await
        }
    )
    .keeps(&["tokens"]),
    flow!(
        "gateway.run:GatewayRunner._init_cached_agent_for_turn",
        |call, interrupt_depth: Value| async {
            let agent = Live::argument(call, "agent");
            let mut fields = vec![("_api_call_count", json!(0))];
            // A turn inside a turn keeps the time of the last work, so a turn that hangs still ends.
            if interrupt_depth == 0 {
                let unknown = Object::name("gateway.run:ActivityProvenance.UNKNOWN");
                fields.extend([
                    ("_last_activity_ts", made("gateway.run:time.time", &NONE)),
                    ("_last_activity_desc", "starting new turn (cached)".into()),
                    ("_last_activity_provenance", json!(unknown)),
                ]);
                // The database must get all rows of the new turn.
                let row = "_last_flushed_db_idx";
                if agent.function("builtins:hasattr", (&agent, row)).await? {
                    fields.push((row, json!(0)));
                }
            }
            set_all(&agent, &fields).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._profile_name_for_source",
        |call, adapter_profile: Value| async {
            let run = Live::argument(call, "self");
            profile_of(&run, adapter_profile).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._resolve_profile_home_for_source",
        |call| async {
            let find = "gateway.run_profile_home:resolve_profile_home_for_source";
            let args = ["self", "source"].map(Object::argument);
            Live::name(call, find).call::<Value>("", args).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.run:GatewayRunner._warn_if_docker_media_delivery_is_risky",
        |call| async { warn_of_docker(&Live::argument(call, "self")).await }
    ),
];

/// Asks a method of the gateway with the settings of the profile that owns the bot of the message.
async fn for_owner<'a>(
    run: &Live<'a>,
    method: &str,
    named: Value,
    settle: Value,
) -> Done<Option<Live<'a>>> {
    let source = Object::argument("source");
    let method = run.part(method).await?;
    let check = partial(run, (method, &source), named).await?;
    let under = "_under_authorization_profile";
    run.make_named(under, (source, check), settle).await
}

/// `getattr(self.config, name, normal)`, also for a gateway without settings.
fn setting(run: &Live<'_>, name: &str, normal: bool) -> Value {
    let config = made("builtins:getattr", &(run, "config", Value::Null));
    made("builtins:getattr", &(config, name, normal))
}

/// The key of the chat of a message.
async fn key_of(run: &Live<'_>) -> Done<Value> {
    let source = run.given("source");
    if let Some(store) = run.child("session_store").await? {
        let key = quiet(
            store
                .call::<Value>("_generate_session_key", [&source])
                .await,
        )?;
        if let Some(key) = key.filter(|key| key.is_string() && is_true(key)) {
            return Ok(key);
        }
    }
    let find = run.other("gateway.session_identity:identity_of");
    let profile: Value = if let Some(identity) = find.make("", [&source]).await? {
        identity.field("session_key_profile").await?
    } else if run.is_on("config.multiplex_profiles").await? {
        let own: Value = source.field("profile").await?;
        if is_true(&own) {
            own
        } else {
            let active = "hermes_cli.profiles:get_active_profile_name";
            let active = quiet(run.function::<Value>(active, ()).await)?;
            active.map_or(Value::Null, |active| {
                some(&active).cloned().unwrap_or_else(|| "default".into())
            })
        }
    } else {
        Value::Null
    };
    let config = made("builtins:getattr", &(run, "config", Value::Null));
    let extra = made(
        "gateway.session_dm_threads:telegram_extra_for",
        &(&source, config),
    );
    let place = (source, extra, Object::argument("self._sync_session_db"));
    let place = made("gateway.session_dm_threads:dm_thread_key_source", &place);
    let named = json!({
        "group_sessions_per_user": setting(run, "group_sessions_per_user", true),
        "thread_sessions_per_user": setting(run, "thread_sessions_per_user", false),
        "profile": profile,
    });
    let build = run.other("gateway.run:build_session_key");
    build.call_named("", [place], named).await
}

/// Remembers where a chat is, for an answer that comes much later. Old chats go away.
async fn keep_source(run: &Live<'_>, key: &Value) -> Done<()> {
    let all = if let Some(all) = run.child("_session_sources").await? {
        all
    } else {
        let all = run.other("collections:OrderedDict");
        let all = all.part_of("", ()).await?;
        run.set("_session_sources", &all).await?;
        all
    };
    let copy = made("dataclasses:replace", &[Object::argument("source")]);
    let copy = all.call::<Value>("__setitem__", (key, copy)).await;
    if except(copy)?.is_err() {
        tracing::debug!("Failed to cache live session source for {}", str_of(key));
        return Ok(());
    }
    let trim = async {
        const MOST: usize = 512;
        tell(&all, "move_to_end", [key]).await?;
        let most: Option<usize> = run.known_field("_session_sources_max").await?;
        for _ in most.unwrap_or(MOST)..all.length().await? {
            let oldest = json!({"last": false});
            all.call_named::<Value>("popitem", (), oldest).await?;
        }
        Ok(())
    };
    quiet(trim.await).map(drop)
}

/// What an app needs to put the answer into the right thread.
async fn thread_of(source: &Live<'_>, answer: Value) -> Done<Option<Dictionary>> {
    let fields = [
        "platform",
        "chat_id",
        "thread_id",
        "chat_type",
        "message_id",
        "scope_id",
        "user_id",
        "profile",
    ];
    let [platform, chat, thread, kind, message, team, user, profile] =
        attributes(source, fields).await?;
    let answer = if is_true(&answer) { answer } else { message };
    let named = json!({"chat_type": kind, "reply_to_message_id": answer});
    let run = source.given("self");
    let target = run.call_named(
        "_thread_metadata_for_target",
        (&platform, chat, thread),
        named,
    );
    let mut all: Option<Dictionary> = target.await?;
    if is_word(&platform, "slack") {
        // Two people can write in one channel at the same moment. Each answer needs its own person.
        let [team, user] = [&team, &user].map(|id| some(id).map(str_of));
        if team.is_some() || user.is_some() {
            let all = all.get_or_insert_default();
            let mut set_first = |name: &str, id: String| {
                if !all.has(name) {
                    all.put(name, id);
                }
            };
            if let Some(user) = user {
                set_first("user_id", user);
            }
            if let Some(team) = team {
                set_first("scope_id", team.clone());
                all.put("slack_team_id", team);
            }
        }
    }
    let add = source.other("gateway.session_context:source_route_metadata");
    let all: Option<Dictionary> = add.call("", (source, all)).await?;
    let profile = or_nothing(&profile);
    let profile = strip(&profile);
    Ok(all.map(|mut all| {
        if !profile.is_empty() {
            all.put("hermes_profile", profile);
        }
        all
    }))
}

/// Gives the tools of the agent the chat, the person and the message of this turn.
async fn set_turn<'a>(run: &Live<'a>) -> Done<Option<Live<'a>>> {
    let context = run.given("context");
    let find = run.other("gateway.session_detached:session_env_source");
    let source = find
        .part_of("", (run, Object::argument("context.source")))
        .await?;
    let fields = [
        "platform",
        "chat_id",
        "chat_type",
        "chat_name",
        "thread_id",
        "user_id",
        "user_id_alt",
        "user_name",
        "scope_id",
        "parent_chat_id",
        "message_id",
        "profile",
    ];
    let [
        platform,
        chat,
        kind,
        name,
        thread,
        user,
        other_user,
        user_name,
        scope,
        parent,
        message,
        profile,
    ] = attributes(&source, fields).await?;
    // A tool that ends later can start a new turn, if the app can take a message at any time.
    let adapter = match run.child("adapters").await? {
        Some(all) => all.make("get", [&platform]).await?,
        None => None,
    };
    let can_wake = match &adapter {
        Some(adapter) => {
            let name = "supports_async_delivery";
            made("builtins:getattr", &(adapter, name, true))
        }
        None => json!(true),
    };
    let api = "gateway.session_api_turn:api_session_vars";
    let api: Dictionary = run.function(api, ()).await?;
    let person = [
        "actor_user_id",
        "actor_user_name",
        "session_key",
        "session_id",
    ];
    let [person, person_name, key, id] = attributes(&context, person).await?;
    // The message itself, not a copy: when another person joins the turn, the message loses its sender.
    let event = context.child("turn_event").await?;
    let or_empty = |value: Value| some(&value).cloned().unwrap_or_else(|| "".into());
    let named = json!({
        "platform": inside(&source, "platform.value"),
        "chat_id": chat,
        "chat_type": or_nothing(&kind),
        "chat_name": or_empty(name),
        "thread_id": or_nothing(&thread),
        "user_id": or_nothing(&user),
        "user_id_alt": or_nothing(&other_user),
        "user_name": or_nothing(&user_name),
        "actor_id": person,
        "actor_name": person_name,
        "turn_event": event,
        "scope_id": or_nothing(&scope),
        "parent_chat_id": or_nothing(&parent),
        "session_key": key,
        "session_id": or_empty(id),
        "message_id": or_nothing(&message),
        "profile": or_empty(profile),
        "async_delivery": can_wake,
        "cron_session": "",
        "session_history_delivery": api.value("session_history_delivery"),
    });
    let set = run.other("gateway.session_context:set_session_vars");
    set.make_named("", (), named).await
}

/// The profile that the rules of the person give to a message. `None` is the profile of the program.
async fn profile_of(run: &Live<'_>, of_bot: Value) -> Done<Option<Value>> {
    if !run.is_on("config.multiplex_profiles").await? || !run.is_on("config.profile_routes").await?
    {
        return Ok(None);
    }
    let source = run.given("source");
    let mut of_bot = of_bot;
    if of_bot.is_null() && source.method("_transport_adapter_ref").await?.is_some() {
        let owner = run.call::<Value>("_transport_owner", [&source]).await?;
        if let Some(owner) = owner.get("$tuple") {
            of_bot = owner.get(1).cloned().unwrap_or_default();
        }
    }
    let fields = [
        "platform",
        "chat_id",
        "guild_id",
        "thread_id",
        "parent_chat_id",
        "user_id",
    ];
    let [platform, chat, guild, thread, parent, user] = attributes(&source, fields).await?;
    let reject =
        |values: Value, error: &HermesError| Err(HermesError::new(REJECTED, values).because(error));
    let named = json!({
        "platform": inside(&source, "platform.value"),
        "guild_id": guild,
        "chat_id": chat,
        "thread_id": thread,
        "parent_chat_id": parent,
        "adapter_profile": of_bot,
        "user_id": user,
    });
    let find = run.other("gateway.profile_routing:match_profile_route");
    let routes = Object::argument("self.config.profile_routes");
    let found = match except(find.make_named("", [routes], named).await)? {
        Ok(found) => found,
        Err(error) => {
            tracing::warn!(
                "Rejecting {}/{}: profile route matching failed",
                str_of(&platform),
                str_of(&chat)
            );
            return reject("matcher".into(), &error);
        }
    };
    let Some(route) = found else {
        tracing::debug!(
            "No profile route matched: platform={} chat_id={} thread_id={} parent_chat_id={}",
            str_of(platform.get("v").unwrap_or(&platform)),
            str_of(&chat),
            str_of(&thread),
            str_of(&parent)
        );
        return Ok(None);
    };
    let [name, profile] = attributes(&route, ["name", "profile"]).await?;
    let homes = "gateway.run:_multiplex_profile_homes";
    let homes = run.function(homes, [Object::argument("self.config")]).await;
    let homes: Vec<Tuple<(Value, Value)>> = match except(homes)? {
        Ok(homes) => homes,
        Err(error) => {
            tracing::warn!(
                "Rejecting profile route {} because the served-profile set could not be resolved",
                repr(&name)
            );
            return reject(name, &error);
        }
    };
    if homes.iter().any(|home| home.items.0 == profile) {
        return Ok(Some(profile));
    }
    tracing::warn!(
        "Rejecting profile route {}: target profile {} is not served",
        repr(&name),
        repr(&profile)
    );
    let error = must(run.other(REJECTED).make("", (name, profile)).await?)?;
    Err(HermesError::made(REJECTED, &error))
}

/// A program in Docker can write files that the gateway cannot read. Without a folder for both, a file never arrives.
async fn warn_of_docker(run: &Live<'_>) -> Done<()> {
    let read = async |name| variable(run, name).await.map(Option::unwrap_or_default);
    let kind = read("TERMINAL_ENV").await?;
    if strip(&kind).to_lowercase() != "docker" {
        return Ok(());
    }
    let apps: Vec<Value> = run.call("config.get_connected_platforms", ()).await?;
    let is_chat = |app: &Value| {
        !["local", "api_server", "webhook"]
            .into_iter()
            .any(|own| is_word(app, own))
    };
    if !apps.iter().any(is_chat) {
        return Ok(());
    }
    let folders = read("TERMINAL_DOCKER_VOLUMES").await?;
    let folders = strip(&folders);
    let known = match parse(folders) {
        Ok(Value::Array(known)) => known,
        Err(_) if !folders.is_empty() => {
            tracing::debug!("Could not parse TERMINAL_DOCKER_VOLUMES for gateway media warning");
            Vec::new()
        }
        _ => Vec::new(),
    };
    let find = run.other("gateway.run:_DOCKER_VOLUME_SPEC_RE");
    let outputs = run.other("gateway.run:_DOCKER_MEDIA_OUTPUT_CONTAINER_PATHS");
    for folder in known.iter().filter(|folder| folder.is_string()) {
        if let Some(found) = find.make("match", [folder]).await? {
            let place: Value = found.call("group", ["container"]).await?;
            if outputs.says("__contains__", [place]).await? {
                return Ok(());
            }
        }
    }
    tracing::warn!(
        "Docker backend is enabled for the messaging gateway but no explicit host-visible output mount (for example \
         '/home/user/.hermes/cache/documents:/output') is configured. This is fine if the model already emits \
         host-visible paths, but MEDIA file delivery can fail for container-local paths like '/workspace/...' or \
         '/output/...'."
    );
    Ok(())
}
