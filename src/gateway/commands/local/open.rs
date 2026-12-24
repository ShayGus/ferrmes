//! The event `on_session_open` of the plugins: a client opened a chat of this computer. For each chat, one event is with
//! the plugins and one more waits. The next answer of the chat waits a short time until the plugins know it.

use serde_json::{Value, json};

use super::super::{
    loose::text,
    step::{Step, except, new, read},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_open:_reason", |call| {
        let store = Live::argument(&call, "store");
        kind(&store, call.get("session_id")?).await
    }),
    function!("gateway.session_open:_Open.__init__", |call| {
        let open = Live::argument(&call, "self");
        let chat = Live::argument(&call, "ref");
        let store = Live::argument(&call, "store");
        let ahead = Live::optional(&call, "ahead");
        let fill = async {
            let fields = json!({
                "ref": chat, "store": store, "ahead": ahead, "callback_timeout": 0.0, "started": false,
                "coalesced": false, "unsettled": new("builtins:set", (), json!({})), "opened": null,
            });
            let fill = "__dict__.update";
            open.call_named::<Value>(fill, (), fields).await?;
            let run = open.later("_run", ()).await?;
            let start = open.other("asyncio:ensure_future");
            open.set("task", start.later("", [run]).await?).await
        };
        fill.await.map(|()| Value::Null)
    }),
    function!("gateway.session_open:_Open.joinable", |call| {
        let open = Live::argument(&call, "self");
        can_join(&open).await
    }),
    function!("gateway.session_open:_Open._run", |call| {
        let open = Live::argument(&call, "self");
        run(&open).await.map(|()| Value::Null)
    })
    .in_step(),
    function!("gateway.session_open:_Open._deliver", |call| {
        let open = Live::argument(&call, "self");
        let policy = Live::argument(&call, "policy");
        let route = call.get("route")?;
        deliver(&open, &policy, route).await.map(|()| Value::Null)
    }),
    function!("gateway.session_open:_Gate.__init__", |call| {
        let gate = Live::argument(&call, "self");
        let open = Live::argument(&call, "delivery");
        let fill = async {
            let events = gate.other("asyncio:get_running_loop");
            let events = events.part_of("", ()).await?;
            let end = events.later("create_future", ()).await?;
            gate.set("delivery", &open).await?;
            gate.set("future", &end).await?;
            open.call::<Value>("unsettled.add", [end]).await
        };
        fill.await
    }),
    function!("gateway.session_open:_Gate.fire", |call| {
        let gate = Live::argument(&call, "self");
        let policy = Live::optional(&call, "policy");
        let route: Value = call.get("route")?;
        let fire = async {
            let is_done = is_true(&gate.call("future.done", ()).await?);
            if let Some(policy) = policy.filter(|_| !is_done) {
                // A chat without the settings of the person has no plugins.
                if !is_true(&policy.field("ignore_user_config").await?) {
                    let items = vec![json!(policy), route];
                    let open = gate.part("delivery").await?;
                    open.set("opened", Tuple { items }).await?;
                }
            }
            gate.call::<Value>("release", ()).await
        };
        fire.await
    }),
    function!("gateway.session_open:_Gate.release", |call| {
        let gate = Live::argument(&call, "self");
        let release = async {
            if !is_true(&gate.call("future.done", ()).await?) {
                gate.call::<Value>("future.set_result", [Value::Null])
                    .await?;
            }
            let end = gate.part("future").await?;
            gate.call::<Value>("delivery.unsettled.discard", [end])
                .await
        };
        release.await
    }),
    function!("gateway.session_open:open_local", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        opened(&authority, &chat).await.map(|gate| json!(gate))
    }),
    function!(AT_END, |call| {
        let open = Live::argument(&call, "mine");
        let key: Value = call.get("key")?;
        let forget = async {
            let all = open.other(PENDING);
            let is_last = match all.make("get", [&key]).await? {
                Some(last) => last.same(&open).await?,
                None => false,
            };
            if is_last {
                all.call::<Value>("pop", [key]).await?;
            }
            Step::Ok(Value::Null)
        };
        forget.await
    }),
    function!("gateway.session_open:_live", |call| {
        let key = Live::argument(&call, "key");
        let items: Tuple<Vec<Value>> = call.get("key")?;
        let open = running(&key, &items).await;
        open.map(|open| json!(open))
    }),
    function!("gateway.session_open:settled", |call| {
        let chat = Live::argument(&call, "ref");
        settled(&chat).await.map(|()| Value::Null)
    })
    .in_step(),
];

const PENDING: &str = "gateway.session_open:_PENDING";
const AT_END: &str = "gateway.session_open:open_local.<locals>.<lambda>";
const EVENT: &str = "on_session_open";

/// Whether the client made a new chat or came back to one with messages.
async fn kind(store: &Live<'_>, chat: Value) -> Step<&'static str> {
    // After `/new` the messages are in another row, and the binding of the chat has its id.
    let target = async {
        let receipt = store.part_of("bindings.receipt", [&chat]).await?;
        receipt.call("entry.__getitem__", ["session_id"]).await
    };
    let target: Value = except(target.await)?.unwrap_or(chat);
    let Some(row) = store.make("sessions.get", [target]).await? else {
        return Ok("create");
    };
    let has_messages = is_true(&row.field("message_count").await?);
    Ok(if has_messages { "resume" } else { "create" })
}

/// Whether a new event can go together with this one, because it still waits for the one before it.
async fn can_join(open: &Live<'_>) -> Step<bool> {
    if is_true(&open.field("started").await?) {
        return Ok(false);
    }
    let Some(ahead) = open.child("ahead").await? else {
        return Ok(false);
    };
    Ok(!is_true(&ahead.call("task.done", ()).await?))
}

/// Waits for the event before this one and for the clients, and then tells the plugins.
async fn run(open: &Live<'_>) -> Step<()> {
    let wait = open.other("asyncio:wait");
    // A `child` would keep the event before this one in memory until this one ends.
    let ahead = (open.given("self.ahead"), Value::Null);
    if open.function("operator:is_not", ahead).await? {
        let task = open.given("self.ahead.task");
        wait.make("", [[task]]).await?;
    }
    open.set("started", true).await?;
    open.set("ahead", Value::Null).await?;
    let not_ready = open.part("unsettled").await?;
    while not_ready.is_true().await? {
        let all = new("builtins:set", [&not_ready], json!({}));
        wait.make("", [all]).await?;
    }
    // The plugins of the profile of this chat. Without one for this event, no thread starts.
    let home = open.other("hermes_constants:set_hermes_home_override");
    let home = home.make("", [open.field::<Value>("ref.profile_id").await?]);
    let home = home.await?;
    let is_unused = "hermes_cli.lifecycle:hook_known_unused";
    let is_unused: Step<Value> = open.function(is_unused, [EVENT]).await;
    let back = "hermes_constants:reset_hermes_home_override";
    open.function::<Value>(back, [home]).await?;
    let is_unused = is_true(&is_unused?);
    if let Some(told) = open.child("opened").await?.filter(|_| !is_unused) {
        let work = (
            open.part("_deliver").await?,
            told.item(0).await?,
            told.value::<Value>(1).await?,
        );
        let work = new("functools:partial", work, json!({}));
        let thread = "gateway.session_commands:_on_own_thread";
        open.function::<Value>(thread, [work]).await?;
    }
    Ok(())
}

/// Tells the plugins of the profile. An error of a plugin does not stop the chat.
async fn deliver(open: &Live<'_>, policy: &Live<'_>, route: Value) -> Step<()> {
    let known: Tuple<(Value, Value)> = read(open, &["ref.profile_id", "ref.session_id"]).await?;
    let (profile, id) = known.items;
    let tell = async {
        let has_plugin = "hermes_cli.lifecycle:has_hook";
        if !is_true(&open.function(has_plugin, [EVENT]).await?) {
            return Ok(());
        }
        let limit = "hermes_cli.plugins:_resolve_hook_callback_timeout";
        let limit: Value = open.function(limit, ()).await?;
        open.set("callback_timeout", limit).await?;
        let source: Value = policy.field("source").await?;
        let platforms = open.other("gateway.session_policy:SURFACES");
        let platform: Value = platforms.call("get", (&source, &source)).await?;
        let why = "gateway.session_open:_reason";
        let why: Value = open.function(why, (open.part("store").await?, &id)).await?;
        let named = json!({"session_id": id, "platform": platform, "reason": why});
        let hook = open.other("hermes_cli.lifecycle:invoke_hook");
        hook.make_named("", [EVENT], named).await?;
        Ok(())
    };
    let home = open.other("gateway.run:_profile_runtime_scope");
    let path = new("pathlib:Path", [profile], json!({}));
    let key = open.other("gateway.session_context:scoped_session_key");
    let told = home.within("", [path], key.within("", [route], tell)).await;
    if let Err(error) = except(told)? {
        let id = text(&id);
        tracing::warn!("on_session_open delivery failed for {id}: {}", error.text());
    }
    Ok(())
}

/// Notes that a client opens the chat. The client ends the gate when it has the chat, or when it could not open it.
async fn opened<'a>(authority: &Live<'a>, chat: &Live<'a>) -> Step<Option<Live<'a>>> {
    let key: Tuple<Vec<Value>> = read(chat, &["profile_id", "session_id"]).await?;
    let now = running(authority, &key).await?;
    let joined = match &now {
        Some(open) if can_join(open).await? => Some(open.clone()),
        _ => None,
    };
    let open = if let Some(open) = joined {
        if !is_true(&open.field("coalesced").await?) {
            open.set("coalesced", true).await?;
            let id = key.items.last().map(text);
            let id = id.unwrap_or_default();
            tracing::warn!(
                "on_session_open for {id}: an earlier delivery is still running; the opens meanwhile fire once, \
                 after it"
            );
        }
        open
    } else {
        let store = "gateway.session_persistence:authority_persistence";
        let store = authority.made_by(store, [authority]).await?;
        let args = (chat, store, now);
        let class = authority.other("gateway.session_open:_Open");
        let open = class.part_of("", args).await?;
        let all = authority.other(PENDING);
        all.call::<Value>("__setitem__", (&key, &open)).await?;
        let known = json!({"key": key, "mine": open});
        let at_end = open.callback(AT_END, known, &["_done"]).await?;
        open.call::<Value>("task.add_done_callback", [at_end])
            .await?;
        open
    };
    authority
        .made_by("gateway.session_open:_Gate", [open])
        .await
}

/// The last event of the chat. One of an event loop that ended never comes to an end.
async fn running<'a>(any: &Live<'a>, key: &Tuple<Vec<Value>>) -> Step<Option<Live<'a>>> {
    let all = any.other(PENDING);
    let Some(open) = all.make("get", [key]).await? else {
        return Ok(None);
    };
    let of_task = open.part_of("task.get_loop", ()).await?;
    let of_now = any
        .other("asyncio:get_running_loop")
        .part_of("", ())
        .await?;
    if of_task.same(&of_now).await? {
        return Ok(Some(open));
    }
    all.call::<Value>("pop", (key, Value::Null)).await?;
    Ok(None)
}

/// Waits until the plugins know that the chat is open, but not without end.
async fn settled(chat: &Live<'_>) -> Step<()> {
    let key: Tuple<Vec<Value>> = read(chat, &["profile_id", "session_id"]).await?;
    let Some(open) = running(chat, &key).await? else {
        return Ok(());
    };
    let task = open.part("task").await?;
    let wait = chat.other("asyncio:wait");
    let is_late = async |seconds: f64| {
        let ended = wait.part_of_named("", [[&task]], json!({"timeout": seconds}));
        let late: Option<Live<'_>> = ended.await?.item(1).await?;
        match late {
            Some(late) => late.is_true().await,
            None => Ok(false),
        }
    };
    let short = chat.other("gateway.session_open:_UNBOUNDED_TURN_WAIT_S");
    let short: f64 = short.field("").await?;
    let mut late = is_late(short).await?;
    if late {
        let limit: f64 = open.field("callback_timeout").await?;
        if limit > short {
            late = is_late(limit - short).await?;
        }
    }
    if late {
        let id = key.items.last().map(text);
        let id = id.unwrap_or_default();
        tracing::warn!("on_session_open for {id} still running; its turn proceeds");
    }
    Ok(())
}
