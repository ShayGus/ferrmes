//! The place of these chats among the chat apps. It sends nothing, because the clients read the events of the chat.

use serde_json::{Value, json};
use uuid::Uuid;

use super::super::{
    loose::{is_local, plain},
    step::{Step, read},
};
use crate::{
    commands::step::storage,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_local:LocalSessionAdapter.__init__",
        |call| {
            let adapter = Live::argument(&call, "self");
            start(&adapter).await.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.session_local:LocalSessionAdapter._source_key",
        |call| { key(&Live::argument(&call, "source")).await }
    ),
    function!(
        "gateway.session_local:LocalSessionAdapter._identity",
        |call| {
            let who = identity(&Live::argument(&call, "source")).await;
            who.map(|who| json!(who))
        }
    ),
    function!(
        "gateway.session_local:LocalSessionAdapter.authorize_source",
        |call| {
            let adapter = Live::argument(&call, "self");
            is_own(&adapter, &Live::argument(&call, "source")).await
        }
    ),
    function!(
        "gateway.session_local:LocalSessionAdapter.register_source",
        |call| {
            let (adapter, source) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "source"),
            );
            let noted = async {
                let who = json!(identity(&source).await?);
                let items = (&source, who);
                let note = (key(&source).await?, Tuple { items });
                adapter.call::<Value>("sources.__setitem__", note).await
            };
            noted.await
        }
    ),
    function!(
        "gateway.session_local:LocalSessionAdapter.kept_source",
        |call| {
            let adapter = Live::argument(&call, "self");
            let kept = kept(&adapter, Live::argument(&call, "source")).await;
            kept.map(|kept| json!(kept))
        }
    ),
    function!("gateway.session_local:LocalSessionAdapter.forget", |call| {
        let adapter = Live::argument(&call, "self");
        let forgotten = forget(&adapter, &Live::argument(&call, "source")).await;
        forgotten.map(|()| Value::Null)
    }),
    function!(
        "gateway.session_local:LocalSessionAdapter.connect",
        |call| {
            drop(call);
            Ok(true)
        }
    )
    .in_step(),
    function!(
        "gateway.session_local:LocalSessionAdapter.disconnect",
        |call| {
            let sources = Live::argument(&call, "self.sources");
            sources.call::<Value>("clear", ()).await
        }
    )
    .in_step(),
    function!("gateway.session_local:LocalSessionAdapter.send", |call| {
        // The chat has the text already.
        sent(&Live::argument(&call, "self"), new_id()).await
    })
    .in_step(),
    function!(
        "gateway.session_local:LocalSessionAdapter.edit_message",
        |call| {
            let id = call.get("message_id")?;
            sent(&Live::argument(&call, "self"), id).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_local:LocalSessionAdapter._record_delivery_obligation",
        |call| {
            drop(call);
            Ok(Value::Null)
        }
    )
    .in_step(),
    function!(
        "gateway.session_local:LocalSessionAdapter.send_typing",
        |call| {
            drop(call);
            Ok(Value::Null)
        }
    )
    .in_step(),
    function!(
        "gateway.session_local:LocalSessionAdapter.get_chat_info",
        |call| {
            let id: Value = call.get("chat_id")?;
            Ok(json!({"id": id, "type": "dm"}))
        }
    )
    .in_step(),
    function!(
        "gateway.session_local:LocalSessionAdapter.send_exec_approval",
        |call| {
            // The client gets the question as an event.
            sent(&Live::argument(&call, "self"), new_id()).await
        }
    )
    .in_step(),
    function!(
        "gateway.session_local:LocalSessionAdapter.send_clarify",
        |call| { ask(&Live::argument(&call, "self")).await }
    )
    .in_step(),
    function!(
        "gateway.session_local:LocalSessionAdapter._unanswerable_clarify",
        |call| {
            let adapter = Live::argument(&call, "self");
            why_nobody(&adapter, call.get("chat_id")?).await
        }
    ),
    function!("gateway.session_local:forget_live_session", |call| {
        let authority = Live::argument(&call, "authority");
        let live = Live::argument(&call, "live");
        let forgotten = forget_chat(&authority, call.get("session_id")?, &live).await;
        forgotten.map(|()| Value::Null)
    }),
    function!("gateway.session_local:authorize_local_source", |call| {
        let runner = Live::argument(&call, "runner");
        may_send(&runner, Live::optional(&call, "source")).await
    }),
];

const LOCAL: &str = "gateway.config:Platform.LOCAL";
/// What this class adds to.
const BASE: &str = "gateway.platforms.base:BasePlatformAdapter";

fn new_id() -> Value {
    Uuid::new_v4().simple().to_string().into()
}

async fn start(adapter: &Live<'_>) -> Step<()> {
    let config = adapter.other("gateway.config:PlatformConfig");
    let is_on = json!({"enabled": true});
    let config = config.part_of_named("", (), is_on).await?;
    let base = adapter.other(&format!("{BASE}.__init__"));
    let app = adapter.other(LOCAL);
    base.call::<Value>("", (adapter, config, app)).await?;
    let authority = adapter.given("authority");
    let runner = authority.child("runner").await?;
    // Without the runner, work of the agent that starts by itself does not come to the chat.
    let fields = json!({
        "authority": authority, "gateway_runner": runner, "sources": {}, "policies": {},
    });
    let set = adapter.call_named::<Value>("__dict__.update", (), fields);
    set.await.map(|_| ())
}

/// The name of the place. A chat that went on in another chat keeps its id, so it has a name of its own.
async fn key(source: &Live<'_>) -> Step<Value> {
    let route = "gateway.session_detached:detached_route_of";
    let route: Value = source.function(route, [source]).await?;
    if is_true(&route) {
        return Ok(route);
    }
    source.field("chat_id").await
}

type Identity = Tuple<(Value, Value, Value, Value, Value)>;

async fn identity(source: &Live<'_>) -> Step<Identity> {
    let names = ["platform", "chat_id", "user_id", "profile", "chat_type"];
    read(source, &names).await
}

/// Whether a chat of this gateway has exactly this place. A copy with the same values does not count.
async fn is_own(adapter: &Live<'_>, source: &Live<'_>) -> Step<bool> {
    let key = key(source).await?;
    let Some(saved) = adapter.make("sources.get", [key]).await? else {
        return Ok(false);
    };
    let is_first = match saved.item(0).await? {
        Some(first) => first.same(source).await?,
        None => false,
    };
    if !is_first || json!(identity(source).await?) != saved.value::<Value>(1).await? {
        return Ok(false);
    }
    let chats = adapter.part("authority.sessions").await?;
    let chats = chats.make("values", ()).await?;
    let get = adapter.other("operator:attrgetter");
    let get = get.part_of("", ["source"]).await?;
    let places = adapter.made_by("builtins:map", (get, chats)).await?;
    let same = (adapter.other("operator:is_"), source);
    let same = adapter.made_by("functools:partial", same).await?;
    let same = adapter.made_by("builtins:map", (same, places)).await?;
    adapter.function("builtins:any", [same]).await
}

/// The place that the gateway knows for this chat. Work in the background still has that one.
async fn kept<'a>(adapter: &Live<'a>, source: Live<'a>) -> Step<Live<'a>> {
    let saved = adapter.make("sources.get", [key(&source).await?]).await?;
    let first = match saved {
        Some(saved) => saved.item(0).await?,
        None => None,
    };
    let Some(first) = first else {
        return Ok(source);
    };
    let one: Value = first.call("to_dict", ()).await?;
    let is_same = one == source.call::<Value>("to_dict", ()).await?;
    Ok(if is_same { first } else { source })
}

/// The chat is deleted.
async fn forget(adapter: &Live<'_>, source: &Live<'_>) -> Step<()> {
    let key = key(source).await?;
    let sources = adapter.part("sources").await?;
    if let Some(saved) = sources.make("get", [&key]).await?
        && let Some(first) = saved.item(0).await?
        && first.same(source).await?
    {
        sources.call::<Value>("__delitem__", [&key]).await?;
    }
    if key == source.field::<Value>("chat_id").await? && is_local(&source.field("platform").await?)
    {
        let none = Value::Null;
        adapter.call::<Value>("policies.pop", (key, &none)).await?;
        let route = adapter.given("route");
        let after = "_post_delivery_callbacks.pop";
        adapter.call::<Value>(after, (route, none)).await?;
    }
    Ok(())
}

async fn sent(adapter: &Live<'_>, id: Value) -> Step<Value> {
    let result = adapter.other("gateway.platforms.base:SendResult");
    let named = json!({"success": true, "message_id": id});
    let result = result.make_named("", (), named).await;
    result.map(|result| json!(result))
}

/// Asks a question of the agent. When nobody can answer it, the agent learns this at once and does not wait.
async fn ask(adapter: &Live<'_>) -> Step<Value> {
    let chat = adapter.given("chat_id");
    let why: Value = adapter.call("_unanswerable_clarify", [&chat]).await?;
    if why.is_null() {
        let base = adapter.other(&format!("{BASE}.send_clarify"));
        let names = [
            "question",
            "choices",
            "clarify_id",
            "session_key",
            "metadata",
        ];
        let mut args = vec![json!(adapter), json!(chat)];
        args.extend(names.map(|name| json!(adapter.given(name))));
        return base.make("", args).await.map(|asked| json!(asked));
    }
    let code: Value = adapter
        .other("gateway.relay.egress:EGRESS_DECLINE_CODE")
        .field("")
        .await?;
    let result = adapter.other("gateway.platforms.base:SendResult");
    let named = json!({
        "success": false, "error": why, "error_kind": "forbidden",
        "raw_response": {"success": false, "code": code, "error": why},
    });
    let result = result.make_named("", (), named).await;
    result.map(|result| json!(result))
}

/// Why nobody can answer a question in this chat. `null` means that somebody can.
async fn why_nobody(adapter: &Live<'_>, chat: Value) -> Step<Value> {
    let Some(policy) = adapter.make("policies.get", [&chat]).await? else {
        return Ok(Value::Null);
    };
    if policy.field::<Value>("source").await? == "bot_room" {
        return Ok("Clarification is unavailable in hosted rooms".into());
    }
    let is_forward = "gateway.session_a2a:is_forward_policy";
    if is_true(&adapter.function(is_forward, [policy]).await?) {
        return Ok("Clarification is unavailable to a forwarded peer".into());
    }
    let authority = adapter.part("authority").await?;
    let Some(live) = authority.make("sessions.get", [&chat]).await? else {
        return Ok(Value::Null);
    };
    let has_person = async {
        let clients = live.part_of("subscribers.values", ()).await?;
        let clients = live.other("builtins:list").part_of("", [clients]).await?;
        for index in 0..clients.length().await? {
            let client = clients.part_of("__getitem__", [index]).await?;
            let may = "capabilities.__contains__";
            if client.call(may, ["session:respond"]).await? {
                return Ok(true);
            }
        }
        Ok(false)
    };
    let stream = live.part("event_stream").await?;
    if stream.hold("lock", has_person).await? {
        return Ok(Value::Null);
    }
    let store = storage(&authority).await?;
    let rows = json!({"session_id": chat});
    let rows = store.part_of_named("admissions.list", (), rows).await?;
    for index in 0..rows.length().await? {
        let row = rows.part_of("__getitem__", [index]).await?;
        if plain(&row.field("status").await?) != "started" {
            continue;
        }
        // The person of this turn can come back and answer. A turn that started by itself has no person.
        let is_automatic = "payload.__contains__";
        if row.call(is_automatic, ["local_automation_v1"]).await? {
            return Ok("Clarification is unavailable: no viewer can answer this chat".into());
        }
        break;
    }
    Ok(Value::Null)
}

async fn forget_chat(authority: &Live<'_>, id: Value, live: &Live<'_>) -> Step<()> {
    let start = "launch_sources.pop";
    authority.call::<Value>(start, (id, Value::Null)).await?;
    let Some(source) = live.child("source").await? else {
        return Ok(());
    };
    if !is_local(&source.field("platform").await?) {
        return Ok(());
    }
    let all = "gateway.session_local_recovery:local_adapter_map";
    let all = authority.other(all).part_of("", [authority]).await?;
    if let Some(adapter) = all.make("get", [authority.other(LOCAL)]).await? {
        let route: Value = live.field("route").await?;
        adapter.call::<Value>("forget", (source, route)).await?;
    }
    Ok(())
}

/// Whether the message comes from a chat of this computer. `null` means a chat app, which has its own rules.
async fn may_send(runner: &Live<'_>, source: Option<Live<'_>>) -> Step<Value> {
    let Some(source) = source else {
        return Ok(Value::Null);
    };
    if !is_local(&source.field("platform").await?) {
        return Ok(Value::Null);
    }
    let owners = "gateway.session_authorities:all_authorities";
    let owners = runner.made_by(owners, [runner]).await?;
    let owners = runner.other("builtins:list").part_of("", [owners]).await?;
    let profile: Value = source.field("profile").await?;
    let adapters = runner.part_of("_adapters_for_profile", [profile]).await?;
    let adapter = adapters.make("get", [runner.other(LOCAL)]).await?;
    let class = "gateway.session_local:LocalSessionAdapter";
    let adapter = match adapter {
        Some(adapter) if adapter.is_one_of(&[class]).await? => adapter,
        // The profile is not here. The rules of a chat app could let the message through, so this must say no.
        _ if owners.length().await? > 0 => return Ok(false.into()),
        _ => return Ok(Value::Null),
    };
    let own = adapter.child("authority").await?;
    for index in 0..owners.length().await? {
        let owner = owners.part_of("__getitem__", [index]).await?;
        if let Some(own) = &own
            && own.same(&owner).await?
        {
            return adapter.call("authorize_source", [source]).await;
        }
    }
    Ok(false.into())
}
