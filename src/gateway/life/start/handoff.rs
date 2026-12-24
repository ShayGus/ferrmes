//! A conversation that moves from the terminal to a chat app. The chat gets the whole conversation, and the agent says
//! there what it was about.

use serde_json::{Value, json};

use super::{PLATFORM, log, method, objects::text_of, quiet};
use crate::gateway::{
    commands::step::{Step, except},
    python::{first_letters, is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow, values::is_word},
};

const CLASS: &str = "gateway.run_startup:GatewayStartupMixin";
/// The kinds of a chat with more than one user.
const SHARED: [&str; 6] = ["group", "channel", "forum", "room", "supergroup", "thread"];

pub(in crate::gateway::life) const RULES: &[Rule] = &[
    method!(
        "gateway.run_startup:GatewayStartupMixin._handoff_resolve_scope",
        |runner, profile_name: Option<String>| async {
            let pair = |settings, adapters| {
                Ok(crate::gateway::rules::values::Tuple {
                    items: (settings, adapters),
                })
            };
            let name = profile_name.unwrap_or_default();
            if name.is_empty() || name == "default" {
                return pair(
                    runner.child("config").await?,
                    runner.child("adapters").await?,
                );
            }
            let error = |text| HermesError::new("builtins:RuntimeError", text);
            let adapters = match runner.child("_profile_adapters").await? {
                Some(profiles) => profiles.make("get", [&name]).await?,
                None => None,
            };
            let is_empty = match &adapters {
                Some(adapters) => !adapters.is_true().await?,
                None => true,
            };
            if is_empty {
                let text = format!("profile '{name}' has no live adapters in this gateway");
                return Err(error(text));
            }
            // The caller has the settings of this profile already. Those of the main profile have another home chat.
            match except(runner.made_by("gateway.run:load_gateway_config", ()).await)? {
                Ok(settings) => pair(settings, adapters),
                Err(cause) => {
                    let text = format!(
                        "Handoff: could not load config for profile {name}; failing the handoff instead of \
                         delivering via the primary's config"
                    );
                    log(runner, "error", &text, &cause).await?;
                    let text = cause.text();
                    let text = format!("could not load config for profile '{name}': {text}");
                    Err(error(text).because(&cause))
                }
            }
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._handoff_resolve_destination",
        |runner, row: Value, profile_name: Value| async {
            find_place(runner, &row, &profile_name).await
        }
    ),
    flow!(
        "gateway.run_startup:GatewayStartupMixin._handoff_home_chat_type",
        |call, home_chat_id: Value, platform: Value| async {
            let near = Live::name(call, CLASS);
            let look = near
                .given("adapter")
                .make("get_chat_info", [&home_chat_id])
                .await;
            let text = format!(
                "Handoff: get_chat_info failed for {}",
                str_of(&home_chat_id)
            );
            let about = quiet(&near, "debug", &text, async { look }).await?;
            let mut kind = String::new();
            if let Some(about) = about.flatten()
                && about.is_one_of(&["builtins:dict"]).await?
            {
                let given: Value = about.call("get", ["type"]).await?;
                if is_true(&given) {
                    kind = strip(&text_of(&near, &given).await?).to_lowercase();
                }
            }
            Ok::<_, HermesError>(chat_kind(&kind, &platform))
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._handoff_session_key",
        |runner, profile_name: Option<String>| async { key_of(runner, profile_name).await }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._handoff_repoint",
        |runner, session_key: Value, cli_session_id: Value| async {
            let head = runner
                .other("gateway.session_route_recovery:conversation_head")
                .part_of("", (runner, &cli_session_id))
                .await?;
            let (owner, local) = (head.item(0).await?, head.item(1).await?);
            let target: Value = head.value(2).await?;
            // Work that is still open keeps the way to the old chat.
            let settle = "gateway.session_route_recovery:settled_handoff_db";
            runner
                .made_by(settle, (runner, &owner, &cli_session_id))
                .await?;
            let source = runner.given("dest").child("source").await?;
            let store = runner.part("async_session_store").await?;
            store.make("get_or_create_session", [&source]).await?;
            let named = json!({"preserve_prompt_pin": false});
            let switched = store
                .make_named("switch_session", (&session_key, &target), named)
                .await?;
            let Some(switched) = switched else {
                let (key, target) = (str_of(&session_key), str_of(&target));
                let text = format!("could not switch session key {key} → {target}");
                return Err(HermesError::new("builtins:RuntimeError", text));
            };
            if let Some(owner) = owner {
                let logical: Value = owner.call("logical_owner", [target]).await?;
                let follow = "gateway.session_route_recovery:follow_hand_off";
                runner
                    .function::<Value>(follow, (owner, source, session_key, logical, local))
                    .await?;
            }
            Ok::<_, HermesError>(switched)
        }
    ),
    method!(
        "gateway.run_startup:GatewayStartupMixin._process_handoff",
        |runner, row: Value, profile_name: Value| async {
            move_chat(runner, &row, &profile_name).await
        }
    ),
];

/// The kind of the chat at home, as its next message will name it. The first letters of the key depend on it.
fn chat_kind(kind: &str, app: &Value) -> String {
    let word = if is_word(app, "matrix") || is_word(app, "discord") {
        if kind == "dm" { "dm" } else { "group" }
    } else if SHARED.contains(&kind) {
        kind
    } else {
        "dm"
    };
    word.to_owned()
}

/// The name of the conversation, or the first letters of its number.
fn title(row: &Value, id: &Value) -> String {
    match row.get("title").filter(|title| is_true(title)) {
        Some(title) => str_of(title),
        None => first_letters(&str_of(id), 8).to_owned(),
    }
}

/// Finds the chat that gets the conversation, and opens a new thread there if the app can do that.
async fn find_place<'a>(runner: &Live<'a>, row: &Value, profile: &Value) -> Step<Live<'a>> {
    let error = |text: String| HermesError::new("builtins:RuntimeError", text);
    let name = row.get("handoff_platform").filter(|name| is_true(name));
    let name = strip(&name.map_or_else(String::new, str_of)).to_lowercase();
    if name.is_empty() {
        return Err(error("handoff_platform is empty".to_owned()));
    }
    let platform = match runner.other(PLATFORM).part_of("", [&name]).await {
        Ok(platform) => platform,
        Err(cause) if cause.is("builtins:ValueError") || cause.is("builtins:KeyError") => {
            return Err(error(format!("unknown platform '{name}'")).because(&cause));
        }
        Err(cause) => return Err(cause),
    };
    let app: Value = platform.field("").await?;
    let scope = runner.part_of("_handoff_resolve_scope", [profile]).await?;
    let settings = scope.part_of("__getitem__", [0]).await?;
    let adapters = scope.item(1).await?;
    // One adapter for a relay can serve many apps, so a look only by the name would find nothing.
    let find = "gateway.delivery:resolve_delivery_transport";
    let transport = runner
        .made_by(find, (&platform, &settings, adapters))
        .await?;
    let Some(transport) = transport else {
        let text = format!("platform '{name}' is not active in this gateway");
        return Err(error(text));
    };
    let home = settings.make("get_home_channel", [&platform]).await?;
    let chat: Value = match &home {
        Some(home) => home.field("chat_id").await?,
        None => Value::Null,
    };
    let Some(home) = home.filter(|_| is_true(&chat)) else {
        return Err(error(format!(
            "no home channel configured for {name}; run /sethome on the desired chat first"
        )));
    };
    let chat = str_of(&chat);
    let adapter = transport.part("adapter").await?;
    let title = title(row, &row["id"]);
    let new_thread = open_thread(runner, &adapter, &chat, &title, &name).await?;
    let has_thread = is_true(&new_thread);
    let thread = if has_thread {
        new_thread
    } else {
        let thread: Value = home.field("thread_id").await?;
        if is_true(&thread) {
            str_of(&thread).into()
        } else {
            Value::Null
        }
    };
    let is_telegram = is_word(&app, "telegram");
    let private = "gateway.run_startup:looks_like_telegram_private_chat_id";
    // A thread in a private chat of Telegram is no thread for the key.
    let is_private = is_telegram && is_true(&runner.function(private, [&chat]).await?);
    let is_thread = has_thread && !is_private;
    let usual = if is_thread { "thread" } else { "dm" };
    let (kind, space) = if is_telegram {
        // A topic of a group in Telegram has the key of the group.
        (
            if is_private { usual } else { "group" }.to_owned(),
            Value::Null,
        )
    } else if is_word(&app, "slack") {
        in_slack(&adapter, &home, &chat).await?
    } else if is_word(&app, "matrix") || !is_thread {
        let kind = "_handoff_home_chat_type";
        let kind = runner.call(kind, (&adapter, &chat, &platform)).await?;
        (kind, Value::Null)
    } else {
        (usual.to_owned(), Value::Null)
    };
    let place = if is_thread && is_word(&app, "discord") && is_true(&thread) {
        // A thread of Discord is a chat of its own.
        str_of(&thread)
    } else {
        chat.clone()
    };
    let source = json!({
        "platform": platform, "chat_id": place, "chat_name": home.field::<Value>("name").await?, "chat_type": kind,
        "user_id": if is_private { chat.as_str() } else { "system:handoff" }, "user_name": "Handoff",
        "thread_id": thread, "profile": profile, "scope_id": space,
    });
    let source = runner
        .other("gateway.run_startup:SessionSource")
        .part_of_named("", (), source)
        .await?;
    // The answer must come from the bot of this profile.
    let named = json!({"transport_profile": profile});
    runner.make_named("_canonicalize", [&source], named).await?;
    let place = json!({
        "platform": platform, "platform_name": name, "transport": transport, "home": home, "home_chat_id": chat,
        "effective_thread_id": thread, "source": source, "handoff_config": settings,
    });
    runner.part_of_named("_HandoffDestination", (), place).await
}

/// Opens a new thread for the conversation. The answer is `null` when the app has no threads or refuses it.
async fn open_thread(
    runner: &Live<'_>,
    adapter: &Live<'_>,
    chat: &str,
    title: &str,
    app: &str,
) -> Step<Value> {
    let open = async {
        let title: Value = runner
            .other("gateway.run_startup:t")
            .call_named(
                "",
                ["gateway.startup.handoff_thread_title"],
                json!({"title": title}),
            )
            .await?;
        adapter
            .call::<Value>("create_handoff_thread", (chat, title))
            .await
    };
    match except(open.await)? {
        Ok(thread) => Ok(thread),
        Err(error) => {
            let cause = error.text();
            let text = format!("Handoff: create_handoff_thread raised on {app}: {cause}");
            log(runner, "debug", &text, &error).await?;
            Ok(Value::Null)
        }
    }
}

/// The kind of a chat in Slack, and the number of its workspace. A thread has the kind of its channel.
async fn in_slack(adapter: &Live<'_>, home: &Live<'_>, chat: &str) -> Step<(String, Value)> {
    let kind = if chat.starts_with('D') { "dm" } else { "group" };
    let mut space: Value = home.field("scope_id").await?;
    if !is_true(&space) {
        space = match super::objects::method(adapter, "scope_id_for_chat").await? {
            Some(find) => find.call("", [chat]).await?,
            None => Value::Null,
        };
    }
    Ok((kind.to_owned(), space))
}

/// The key of the conversation in the new chat. It has the same form as for the next message there.
async fn key_of(runner: &Live<'_>, profile: Option<String>) -> Step<Value> {
    let place = runner.given("dest");
    let about = place
        .make(
            "handoff_config.platforms.get",
            [place.part("platform").await?],
        )
        .await?;
    let extra: Option<Live<'_>> = match about {
        Some(about) => about.child("extra").await?,
        None => None,
    };
    let extra: Value = match extra {
        Some(extra) => json!(extra),
        None => json!({}),
    };
    let source = place.part("source").await?;
    let store = runner.part("async_session_store").await?;
    let store = store.child("_store").await?.unwrap_or(store);
    let mut profile = profile.filter(|name| !name.is_empty() && name != "default");
    if profile.is_none() {
        let find = async {
            let Some(find) = super::objects::method(&store, "_resolve_profile_for_key").await?
            else {
                return Ok(None);
            };
            let name: Value = find.call("", [&source]).await?;
            let name = name.as_str().filter(|name| !strip(name).is_empty());
            Ok(name.map(ToOwned::to_owned))
        };
        let text = "Handoff: could not resolve profile namespace";
        profile = quiet(runner, "debug", text, find).await?.flatten();
    }
    let base = runner
        .other("functools:partial")
        .part_of(
            "",
            (
                runner.other("gateway.session_dm_threads:session_db_for_source"),
                store,
                &source,
            ),
        )
        .await?;
    let key_source = runner
        .other("gateway.session_dm_threads:dm_thread_key_source")
        .part_of("", (&source, extra, base))
        .await?;
    // The store of the gateway makes the key, so its rules count and not those of the profile.
    let named = json!({
        "group_sessions_per_user": runner.field::<Value>("config.group_sessions_per_user").await?,
        "thread_sessions_per_user": runner.field::<Value>("config.thread_sessions_per_user").await?,
        "profile": profile,
    });
    runner
        .other("gateway.run_startup:build_session_key")
        .call_named("", [key_source], named)
        .await
}

/// Moves one conversation, and lets the agent say in the new chat that it is there.
async fn move_chat(runner: &Live<'_>, row: &Value, profile: &Value) -> Step<()> {
    let id: Value = runner
        .call("_handoff_source_session_id", (row, profile))
        .await?;
    let place = runner
        .part_of("_handoff_resolve_destination", (row, profile))
        .await?;
    let key: Value = runner
        .call("_handoff_session_key", (&place, profile))
        .await?;
    let move_to = "_handoff_repoint_with_topic_binding";
    runner.make(move_to, (&place, &key, &id)).await?;
    // The next agent must read the conversation that moved here.
    for step in ["_evict_cached_agent", "_release_running_agent_state"] {
        runner.make(step, [&key]).await?;
    }
    let title = title(row, &id);
    let text = format!(
        "[Session was just handed off from CLI (\"{title}\") to this channel. The full prior conversation history is \
         loaded above. Briefly confirm you're working here and summarize what we were working on, so the user can \
         continue from this device.]"
    );
    let event = json!({"text": text, "source": place.child("source").await?, "internal": true});
    let event = runner
        .other("gateway.run_startup:MessageEvent")
        .part_of_named("", (), event)
        .await?;
    let name: String = place.field("platform_name").await?;
    let chat: Value = place.field("home.chat_id").await?;
    let thread: Value = place.field("effective_thread_id").await?;
    tracing::info!(
        "Handoff: dispatching synthetic turn for CLI session {} → {name} (home={}, thread={}, session_key={})",
        str_of(&id),
        str_of(&chat),
        str_of(&thread),
        str_of(&key)
    );
    let answer: Value = runner.call("_handle_message", [event]).await?;
    if !is_true(&answer) {
        // The live text can have the answer already.
        return Ok(());
    }
    let about = is_true(&thread).then(|| json!({"thread_id": thread}));
    let error = |text: String| {
        let text = format!("adapter.send failed: {text}");
        HermesError::new("builtins:RuntimeError", text)
    };
    let args = (place.part("platform").await?, str_of(&chat), answer, about);
    let result = match except(place.make("transport.send", args).await)? {
        Ok(result) => result,
        Err(cause) => return Err(error(cause.text()).because(&cause)),
    };
    let is_sent: Value = match &result {
        Some(result) => result.known_field("success").await?.unwrap_or(true.into()),
        None => true.into(),
    };
    if !is_true(&is_sent) {
        let why = "gateway.run_startup:_send_error";
        let why: Value = runner.function(why, [result]).await?;
        return Err(error(str_of(&why)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_of_a_home_chat_is_the_one_of_its_next_message() {
        let app = |name: &str| json!({"$enum": "gateway.config:Platform", "v": name});
        assert_eq!(chat_kind("room", &app("matrix")), "group");
        assert_eq!(chat_kind("dm", &app("discord")), "dm");
        assert_eq!(chat_kind("", &app("discord")), "group");
        assert_eq!(chat_kind("supergroup", &app("signal")), "supergroup");
        assert_eq!(chat_kind("", &app("signal")), "dm");
    }

    #[test]
    fn a_chat_without_a_name_has_the_start_of_its_number() {
        let id = json!("20261224_0113_abc");
        assert_eq!(title(&json!({"title": "Plan"}), &id), "Plan");
        assert_eq!(title(&json!({"title": null}), &id), "20261224");
    }
}
