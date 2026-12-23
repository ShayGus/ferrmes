//! `/new`: ends the conversation, and the next message begins a new one.

use serde_json::{Value, json};

use super::{
    command::Place,
    discard::authority,
    step::{Step, except, is_a},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_reset_command",
        begin
    ),
    function!(FORGET_SUMMARY, |call| {
        forget_summary(&Live::argument(&call, "self"), call.get("session_id")?).await
    }),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._cleanup_old_agent_for_reset",
        |call| {
            let gateway = Live::argument(&call, "self");
            let closed = close_agent(&gateway, &call.get("session_key")?).await;
            closed.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._fire_session_reset_hooks",
        |call| {
            let place = Place::of_source(&call).await?;
            let chats = [call.get("old_sid")?, call.get("new_sid")?];
            let told = tell_hooks(&place, call.get("session_key")?, chats).await;
            told.map(|()| Value::Null)
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._fire_plugin_session_reset",
        |call| {
            let place = Place::of_source(&call).await?;
            let chats = [call.get("old_sid")?, call.get("new_sid")?];
            tell_plugins(&place, call.get("session_key")?, chats).await
        }
    )
    .in_step(),
];

/// It opens a database, so it runs in another thread.
const FORGET_SUMMARY: &str = "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_reset_command.<locals>.<lambda>";

async fn begin(place: &Place<'_>) -> Step<Value> {
    let (gateway, source, event) = (&place.gateway, &place.source, place.event());
    event.call::<Value>("accept_interrupt", ()).await?;
    let key = place.chat_key().await?;
    let arrival: Option<Value> = event.known_field("_relay_arrival").await?;
    let named = json!({"arrival": arrival});
    gateway
        .call_named::<Value>("_hm_stop_owner_turn", [&key], named)
        .await?;
    let why = json!({"reason": "session_reset"});
    gateway
        .call_named::<Value>("_invalidate_session_run_generation", [&key], why.clone())
        .await?;
    // The work that ends now has an old number, so it does not free its place by itself. Without this step, all later
    // messages would wait for it.
    place
        .ask::<Value>("_release_running_agent_state", [&key])
        .await?;
    let old = gateway.make("session_store._entries.get", [&key]).await?;
    forget_ready_summary(place, &key, old.as_ref()).await?;
    place
        .ask::<Value>("_cleanup_old_agent_for_reset", [&key])
        .await?;
    place.ask::<Value>("_evict_cached_agent", [&key]).await?;
    gateway
        .call_named::<Value>("_clear_conversation_scope", [&key], why)
        .await?;
    end_helpers(gateway, &key, old.as_ref()).await?;
    let old_id: Value = id_of(old.as_ref()).await?;
    let lock = "gateway.session_automation:route_owner_lock";
    let change = async {
        let new = "async_session_store.reset_session";
        let new = gateway.make(new, [&key]).await?;
        let wakes = "gateway.session_automation:move_route_wakes";
        place
            .function::<Value>(wakes, (gateway, &key, &old_id))
            .await?;
        let waiting = "gateway.slash_commands_session:paused_followers";
        let waiting: Value = place.function(waiting, (gateway, &old_id)).await?;
        Ok((new, waiting))
    };
    let lock = gateway.other(lock);
    let (new, waiting) = lock.within("", (gateway, &old_id), change).await?;
    let args = (source, &key, &old_id, id_of(new.as_ref()).await?);
    place
        .ask::<Value>("_fire_session_reset_hooks", args)
        .await?;
    let about = gateway.child("_reset_notice_session_info").await?;
    let about: Value = except(place.off_loop((about, source)).await)?.unwrap_or_default();
    let (new, header) = if let Some(new) = new {
        (new, "gateway.reset.header_default")
    } else {
        let make = "async_session_store.get_or_create_session";
        let new = json!({"force_new": true});
        let new = gateway.part_of_named(make, [source], new).await?;
        (new, "gateway.reset.header_new")
    };
    let own = gateway.child("_telegram_topic_new_header").await?;
    let own: Option<String> = place.off_loop((own, source)).await?;
    let mut header = match own.filter(|header| !header.is_empty()) {
        Some(own) => own,
        None => place.text(header, json!({})).await?,
    };
    let new_id: Value = new.field("session_id").await?;
    let title = place.args().await?;
    if !title.is_empty() && gateway.child("persistence").await?.is_some() {
        let args = (header, &new_id, title);
        header = place.ask("_reset_titled_header", args).await?;
    }
    keep_topic(place, &new).await?;
    let args = (source, &key, &old_id, &new_id);
    place
        .ask::<Value>("_fire_plugin_session_reset", args)
        .await?;
    let mut answer = header;
    if is_true(&about) {
        answer += "\n\n";
        answer += about.as_str().unwrap_or_default();
    }
    if is_true(&waiting) {
        answer += &left_messages(place, &waiting, &old_id).await?;
    }
    answer += &tip(place).await?;
    place.brief(answer).await
}

/// The id of a chat, or `null` without one.
async fn id_of(chat: Option<&Live<'_>>) -> Step<Value> {
    match chat {
        Some(chat) => chat.field("session_id").await,
        None => Ok(Value::Null),
    }
}

/// The agent can have a summary of the chat ready for later. It must not be saved when the agent closes.
async fn forget_ready_summary(place: &Place<'_>, key: &Value, old: Option<&Live<'_>>) -> Step<()> {
    let gateway = &place.gateway;
    let agent = "gateway.run:_cached_agent_for_hygiene";
    let agent = gateway.made_by(agent, (gateway, key)).await?;
    let forget = "agent.prepared_compaction:forget_for_agent";
    place.function::<Value>(forget, [agent]).await?;
    if let Some(old) = old {
        // An agent that was closed before can have saved it.
        let id: Value = old.field("session_id").await?;
        let known = json!({"self": gateway, "session_id": id});
        let forget = gateway.callback(FORGET_SUMMARY, known, &[]).await?;
        place.off_loop::<Value>([forget]).await?;
    }
    Ok(())
}

async fn forget_summary(gateway: &Live<'_>, id: Value) -> Step<Value> {
    let store = "session_store._persistence_for_session_id";
    let store = gateway.make(store, [&id]).await?;
    let forget = "agent.prepared_compaction:forget_saved";
    gateway.function(forget, (store, id)).await
}

/// Ends the helpers of the old conversation. Nobody would read what they find.
async fn end_helpers(gateway: &Live<'_>, key: &Value, old: Option<&Live<'_>>) -> Step<()> {
    let end = async {
        let id: Option<Value> = match old {
            Some(old) => old.known_field("session_id").await?,
            None => None,
        };
        let id = id.as_ref().map_or_else(String::new, super::loose::text);
        let named = json!({
            "session_key": key, "reason": "session_reset", "parent_session_id": id,
        });
        gateway
            .other("agent.subagents.background:interrupt_for_session")
            .call_named::<Value>("", (), named)
            .await
    };
    except(end.await)?.ok();
    // The tools can have got keys and files for this conversation only.
    for clear in [
        "terminal_backends.env_passthrough:clear_env_passthrough",
        "terminal_backends.credential_files:clear_credential_files",
    ] {
        except(gateway.function::<Value>(clear, ()).await)?.ok();
    }
    Ok(())
}

/// In a topic of Telegram the next message must find the new conversation, not the old one.
async fn keep_topic(place: &Place<'_>, new: &Live<'_>) -> Step<()> {
    let is_topic = place.gateway.child("_is_telegram_topic_lane").await?;
    let is_topic: Value = place.off_loop((is_topic, &place.source)).await?;
    if is_true(&is_topic) {
        let keep = place
            .gateway
            .child("_record_telegram_topic_binding")
            .await?;
        let kept = place.off_loop::<Value>((keep, &place.source, new));
        if except(kept.await)?.is_err() {
            tracing::debug!("Failed to rebind Telegram topic after /new");
        }
    }
    Ok(())
}

async fn tip(place: &Place<'_>) -> Step<String> {
    let tip = async {
        let tip: Value = place.function("hermes_cli.tips:get_random_tip", ()).await?;
        place.text("gateway.reset.tip", json!({"tip": tip})).await
    };
    Ok(except(tip.await)?.unwrap_or_default())
}

/// The line about messages that wait in the old conversation, behind one that a restart cut.
async fn left_messages(place: &Place<'_>, count: &Value, id: &Value) -> Step<String> {
    let id: Value = match authority(&place.gateway).await? {
        Some(authority) => authority.call("logical_owner", [id]).await?,
        None => id.clone(),
    };
    let values = json!({
        "count": count, "discard": place.from.discard_command(), "session_id": id,
    });
    place.text("gateway.reset.paused_left", values).await
}

/// Closes what the old agent uses, such as a browser. That can hang, so `/new` waits only for a while.
async fn close_agent(gateway: &Live<'_>, key: &Value) -> Step<()> {
    let Some(agent) = gateway.make("_cached_agent_for", [key]).await? else {
        return Ok(());
    };
    let limit = "gateway.slash_commands_session:_RESET_CLEANUP_TIMEOUT_S";
    let limit: Value = gateway.other(limit).field("").await?;
    let close = async {
        // The close needs the settings and the keys of the profile that the chat belongs to.
        let run = gateway.child("_run_release_in_profile_scope").await?;
        let close = gateway.child("_cleanup_agent_resources").await?;
        let args = (run, close, Tuple { items: [agent] }, key);
        let work = gateway.later("_run_housekeeping_in_executor", args).await?;
        gateway
            .other("asyncio:wait_for")
            .call_named::<Value>("", [work], json!({"timeout": limit}))
            .await
    };
    let Err(error) = except(close.await)? else {
        return Ok(());
    };
    let key = super::loose::to_text(key);
    if is_a(gateway, &error, &["builtins:TimeoutError"]).await? {
        tracing::warn!(
            "Agent resource cleanup for session {key} exceeded {limit}s during /new reset; proceeding with reset (the \
             worker thread is left to finish on its own). (#35994)"
        );
    } else {
        tracing::warn!(
            "Agent resource cleanup for session {key} failed during /new reset: {} (#35994)",
            error.text()
        );
    }
    Ok(())
}

/// Tells the plugins and the hooks of the user that a conversation ended and another one began.
async fn tell_hooks(place: &Place<'_>, key: Value, [old, new]: [Value; 2]) -> Step<()> {
    let (gateway, app) = (&place.gateway, place.from.app());
    let plugins = async {
        let named = json!({
            "session_id": old, "platform": app, "reason": "new_session", "old_session_id": old,
            "new_session_id": new, "session_key": key,
        });
        let last = gateway.make_named("_finalize_session_off_loop", (), named);
        let last = last.await?;
        let named = json!({"source": place.source, "session_key": key});
        gateway
            .call_named::<Value>("_deliver_session_end_messages", [last], named)
            .await
    };
    except(plugins.await)?.ok();
    // The hooks are those of the profile that the old conversation belongs to.
    let home = match gateway.child("session_store").await? {
        Some(store) => store.make("_profile_home_for_key", [&key]).await?,
        None => None,
    };
    let about = json!({"platform": app, "user_id": place.from.user_id, "session_key": key});
    let tell = async {
        for event in ["session:end", "session:reset"] {
            gateway.call::<Value>("hooks.emit", (event, &about)).await?;
        }
        Ok(())
    };
    match home {
        Some(home) if home.is_true().await? => {
            let profile = gateway.other("gateway.run:_async_profile_runtime_scope");
            profile.within("", [home], tell).await
        }
        _ => {
            let profile = "_async_profile_scope_for_source";
            gateway.within(profile, [&place.source], tell).await
        }
    }
}

async fn tell_plugins(place: &Place<'_>, key: Value, [old, new]: [Value; 2]) -> Step<Value> {
    let named = json!({
        "session_key": key, "session_id": new, "reason": "new_session",
        "platform": place.from.app(), "old_session_id": old, "new_session_id": new,
    });
    let tell = "_reset_session_off_loop";
    place.gateway.call_named::<Value>(tell, (), named).await?;
    Ok(Value::Null)
}
