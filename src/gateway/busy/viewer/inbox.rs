//! The results of timed jobs that the person did not see yet, and how the person goes on with one of them. The first
//! message to a finished result makes it a normal chat: from then on it has the tools and the prompt of the client.

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::{Step, fields, partial, session_of, storage, tracked_write},
    commands::step::{reason, refusal, wrong},
    delivery::objects::in_thread,
    python::str_of,
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Dict, Tuple, is_true},
    },
};

/// The mark of a result, and the mark of a result that the person went on with.
const MARKER: &str = "cron_inbox";
const CONTINUED: &str = "cron_inbox_continued";
/// Clients that can go on with a result.
const GOES_ON: &str = "gateway.session_inbox:CONTINUE_SOURCES";
const MOST: u64 = 200;

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_inbox:handlers", |call| async {
        let door = Live::argument(call, "connection");
        let way = async |name: &str| {
            let way = door.other(&format!("gateway.session_inbox:{name}"));
            partial(&door, (way, &door), json!({})).await
        };
        Ok(json!({
            "inbox.list": way("list_items").await?, "inbox.read": way("mark_read").await?,
        }))
    }),
    flow!("gateway.session_inbox:continuing_surface", |call| async {
        let (actor, door) = (
            Live::optional(call, "actor"),
            Live::optional(call, "transport"),
        );
        let mut is_window = false;
        if let Some(door) = &door {
            if door.is_on("desktop_local").await? {
                return Ok("gui");
            }
            let identity: Option<Value> = door.known_field("auth_identity").await?;
            let identity = identity.filter(is_true).unwrap_or_else(|| json!({}));
            let is_set = |name| identity.get(name) == Some(&Value::Bool(true));
            let inner = "hermes_cli.dashboard_auth.ws_tickets:INTERNAL_PROVIDER";
            let inner: Value = door.function("builtins:str", [door.other(inner)]).await?;
            // A ticket of this computer is a terminal, but not when the dashboard made it for a window.
            let is_native = is_set("native_bootstrap") && !is_set("relayed_login");
            is_window = !is_native && identity.get("provider") != Some(&inner);
        } else {
            is_window |= true;
        }
        let is_operator = match actor {
            Some(actor) if is_window => match actor.child("capabilities").await? {
                Some(rights) => rights.call("__contains__", ["session:operator"]).await?,
                None => false,
            },
            _ => false,
        };
        Ok(if is_operator { "gui" } else { "cli" })
    }),
    flow!(
        "gateway.session_inbox:_item",
        |call, session_id: Value| async { item(&Live::argument(call, "store"), &session_id).await }
    ),
    flow!("gateway.session_inbox:_list", |call, limit: usize| async {
        let store = Live::argument(call, "store");
        let find = "sessions.recent_model_config_key_ids";
        let ids = store.part_of(find, (MARKER, MOST)).await?;
        let ids: Vec<Value> = store.function("builtins:list", [ids]).await?;
        let mut items = Vec::new();
        for id in ids {
            let read = "gateway.session_inbox:_item";
            let item: Option<Dict> = store.function(read, (&store, id)).await?;
            items.extend(item.map(|item| item.0));
        }
        let time = |item: &Map<String, Value>| {
            item.get("delivered_at")
                .and_then(Value::as_f64)
                .unwrap_or_default()
        };
        items.sort_by(|a, b| time(b).total_cmp(&time(a)));
        let is_new = |item: &&Map<String, Value>| item.get("unread").is_some_and(is_true);
        let count = items.iter().filter(is_new).count();
        items.truncate(limit);
        Ok(json!({"items": items, "unread_count": count}))
    }),
    flow!(
        "gateway.session_inbox:list_items",
        |call, params: Dict| async {
            let owner = allowed(call, "session:read").await?;
            let limit = params.0.get("limit").map_or(Some(50), Value::as_u64);
            let Some(limit) = limit.filter(|limit| (1..=MOST).contains(limit)) else {
                let detail = format!("must be an integer 1..{MOST}");
                return Err(wrong("limit").with("detail", detail));
            };
            let list = json!([storage(&owner).await?, limit]);
            in_thread::<Value>(call, "gateway.session_inbox:_list", list).await
        }
    ),
    flow!(
        "gateway.session_inbox:_mark",
        |call, session_id: Value, read: bool| async {
            let store = Live::argument(call, "store");
            let find = "gateway.session_inbox:_item";
            let found: Value = store.function(find, (&store, &session_id)).await?;
            if found.is_null() {
                return Err(refusal("not_found"));
            }
            store
                .call::<Value>("sessions.set_read", (&session_id, read))
                .await?;
            Ok(json!({"session_id": session_id, "unread": !read}))
        }
    ),
    flow!(
        "gateway.session_inbox:mark_read",
        |call, params: Dict| async {
            let owner = allowed(call, "session:control").await?;
            let session = params.0.get("session_id").filter(|id| id.is_string());
            let read = params.0.get("read").unwrap_or(&Value::Bool(true));
            let (Some(session), true) = (session, read.is_boolean()) else {
                return Err(refusal("invalid_params"));
            };
            let mark = json!([storage(&owner).await?, session, read]);
            in_thread::<Value>(call, "gateway.session_inbox:_mark", mark).await
        }
    ),
    flow!(
        "gateway.session_inbox:_continuable",
        |call, session_id: Value| async {
            finished(&Live::argument(call, "store"), &session_id).await
        }
    ),
    flow!("gateway.session_inbox:_interactive_policy", |call| async {
        policy_of(call).await
    }),
    flow!(
        "gateway.session_inbox:_clear_prompt_snapshot",
        |call, session_id: Value| async {
            let store = Live::argument(call, "store");
            let receipt = store.part_of("bindings.receipt", [&session_id]).await?;
            let target: Value = receipt.field("current_target").await?;
            let nothing = (&target, Value::Null);
            store
                .call::<Value>("sessions.update_system_prompt", &nothing)
                .await?;
            store
                .call::<Value>("sessions.update_tool_pin", &nothing)
                .await?;
            let mark = (session_id, json!({CONTINUED: true}));
            store
                .call::<Value>("sessions.patch_model_config_at_tip", mark)
                .await
                .map(drop)
        }
    ),
    flow!("gateway.session_inbox:continue_if_inbox", |call| async {
        go_on(call).await
    }),
    inner!(PUBLISH, |call| async {
        let owner = Live::argument(call, "authority");
        let publish = "gateway.session_policy_refresh:_publish";
        let known = (&owner, owner.given("ref"));
        owner.function::<Value>(publish, known).await
    }),
];

const PUBLISH: &str = "gateway.session_inbox:continue_if_inbox.<locals>.<lambda>";

/// The profile of the client, when the client has this right.
async fn allowed<'a>(call: &'a Call, right: &str) -> Step<Live<'a>> {
    let door = Live::argument(call, "connection");
    let rights = door.part("actor.capabilities").await?;
    if !rights.call("__contains__", [right]).await? {
        return Err(refusal("permission_denied"));
    }
    door.part("authority").await
}

/// The settings that a chat has only as a mark, such as the mark of a result.
async fn marks(record: &Live<'_>) -> Step<Map<String, Value>> {
    let config: Option<Dict> = record.field("model_config").await?;
    Ok(config.unwrap_or_default().0)
}

/// A result in the list. `None`: the chat is not the result of a timed job.
async fn item(store: &Live<'_>, id: &Value) -> Step<Option<Value>> {
    let Some(record) = store.make("sessions.get", [id]).await? else {
        return Ok(None);
    };
    let config = marks(&record).await?;
    let Some(marker) = config.get(MARKER).and_then(Value::as_object) else {
        return Ok(None);
    };
    let named = json!({"compact_rows": true});
    let summary = store.make_named("sessions.summary", [id], named).await?;
    let (last_read, end): (Value, Value) = fields(&record, &["last_read_at", "ended_at"]).await?;
    // The person already talks in it, so new turns do not make it a new result again.
    let is_chat = config.get(CONTINUED).is_some_and(is_true);
    let is_new = match summary {
        _ if is_chat => last_read.as_f64() == Some(0.0),
        Some(summary) => summary.is_on("unread").await?,
        None => false,
    };
    let given = |name| marker.get(name).filter(|value| is_true(value));
    let text = |name| given(name).map_or_default(str_of);
    let name = given("job_name").or_else(|| given("job_id"));
    let time = given("delivered_at").cloned().unwrap_or_else(|| json!(0));
    let time: Value = store.function("builtins:float", [time]).await?;
    Ok(Some(json!({
        "session_id": str_of(id), "job_id": text("job_id"),
        "job_name": name.map_or_default(str_of), "delivered_at": time,
        "preview": text("preview"), "unread": is_new,
        "running": end.is_null() && !is_chat,
    })))
}

type Finished<'a> = Tuple<(Value, Live<'a>, Value)>;

/// A finished result that still has the settings of its job. When the text of a chat became too long, the first part
/// keeps the settings, and the last part has the mark and the end.
async fn finished<'a>(store: &Live<'a>, id: &Value) -> Step<Option<Finished<'a>>> {
    let parts = store.part_of("lineage.lineage", [id]).await?;
    let parts: Vec<Value> = store.function("builtins:list", [parts]).await?;
    let first = parts.into_iter().next().unwrap_or_else(|| id.clone());
    let last: Value = store.call("lineage.tip", [&first]).await?;
    let last = if is_true(&last) { &last } else { &first };
    let Some(record) = store.make("sessions.get", [last]).await? else {
        return Ok(None);
    };
    let is_running = record.field::<Value>("ended_at").await?.is_null();
    if is_running
        || !marks(&record)
            .await?
            .get(MARKER)
            .is_some_and(Value::is_object)
    {
        return Ok(None);
    }
    let receipt = store.part_of("bindings.receipt", [&first]).await?;
    let stored = receipt.part("policy").await?;
    if stored.call::<Value>("get", ["source"]).await? != "cron" {
        return Ok(None);
    }
    let record = store.part_of("sessions.get", [&first]).await?;
    let count = record.field("runtime_generation").await?;
    let items = (first, stored, count);
    Ok(Some(Tuple { items }))
}

/// The settings of a new chat for this client, in the folder of the job.
async fn policy_of(call: &Call) -> Step<Live<'_>> {
    let owner = Live::argument(call, "authority");
    let surface: Value = call.get("surface").unwrap_or_default();
    let stored = Live::argument(call, "stored");
    let home = storage(&owner).await?.part("scope.profile_dir").await?;
    let scope = owner.other("gateway.session_local:profile_env_scope");
    let load = owner.other("gateway.session_local:load_profile_config");
    let config = scope.within("", [&home], load.part_of("", [&home])).await?;
    let secrets = owner.other("builtins:dict").part_of("", ()).await?;
    let start = json!({
        "source": surface, "cwd": stored.call::<Value>("__getitem__", ["cwd"]).await?,
    });
    let build = owner.other("gateway.session_policy:build_policy");
    let named = json!({"private_secrets": secrets});
    let mut policy = build.part_of_named("", (start, config), named).await?;
    let replace = owner.other("dataclasses:replace");
    if policy.field::<Value>("model").await?.is_null() {
        let find = "gateway.run:_resolve_gateway_model";
        let config = policy.part_of("config", ()).await?;
        let model: Value = owner.function(find, [config]).await?;
        let named = json!({"model": Some(model).filter(is_true)});
        policy = replace.part_of_named("", [&policy], named).await?;
    }
    if call
        .get("desktop_local")
        .is_some_and(|is_local: Value| is_true(&is_local))
        && surface == "gui"
    {
        let config: Value = policy.field("config_json").await?;
        let mut config: Dict = owner.function("json:loads", [config]).await?;
        let mark = "gateway.session_policy:LOCAL_DESKTOP_CHAT";
        let mark: String = owner.function("builtins:str", [owner.other(mark)]).await?;
        config.0.insert(mark, true.into());
        let config: Value = owner.function("json:dumps", [config.0]).await?;
        let named = json!({"config_json": config});
        policy = replace.part_of_named("", [&policy], named).await?;
    }
    let bind = owner.other("gateway.session_policy:bind_launch_key");
    let known = (&owner, owner.given("session_id"), policy, Value::Null);
    bind.part_of_named("", known, json!({"config_secrets": secrets}))
        .await
}

/// Before a message: makes a finished result a normal chat of the client, one time.
async fn go_on(call: &Call) -> Step<()> {
    const FIND: &str = "gateway.session_inbox:_continuable";
    let door = Live::argument(call, "connection");
    let near = Live::argument(call, "ref");
    let owner = door.part("authority").await?;
    let store = storage(&owner).await?;
    let to_thread = owner.other("gateway.session_inbox:asyncio.to_thread");
    let session = session_of(&near).await?;
    let find = async || {
        to_thread
            .make("", (owner.other(FIND), &store, &session))
            .await
    };
    let Some(found) = find().await? else {
        return Ok(());
    };
    let transport = door.child("transport").await?;
    let surface = "gateway.session_inbox:continuing_surface";
    let known = (door.part("actor").await?, &transport);
    let surface: Value = owner.function(surface, known).await?;
    if !owner
        .other(GOES_ON)
        .call("__contains__", [&surface])
        .await?
    {
        // The result stays closed for this client.
        return Ok(());
    }
    let first: Value = found.value(0).await?;
    let stored = found.part_of("__getitem__", [1]).await?;
    let count: Value = found.value(2).await?;
    let is_local = match &transport {
        Some(transport) => transport.is_on("desktop_local").await?,
        None => false,
    };
    let make = owner.other("gateway.session_inbox:_interactive_policy");
    let work = to_thread.part_of("", (make, &owner, &first, &stored, surface, is_local));
    let scope = owner.other("gateway.session_authorities:owner_scope");
    let policy = scope.within("", [&owner], work).await?;
    let clear = owner.other("gateway.session_inbox:_clear_prompt_snapshot");
    to_thread.call::<Value>("", (clear, &store, &first)).await?;
    let new = owner
        .other("dataclasses:asdict")
        .part_of("", [policy])
        .await?;
    let commit = store.part("runtime.commit_refreshed_policy").await?;
    let epoch: Value = owner.field("epoch").await?;
    let named = json!({"session_id": first, "old": stored, "new": new, "generation": count});
    let write = partial(&owner, (commit, epoch), named).await?;
    let known = json!({"authority": owner, "ref": near});
    let then = owner.callback(PUBLISH, known, &["generation"]).await?;
    let done: Step<Value> = tracked_write(&owner, write, json!({"then": then})).await;
    match done {
        // Two first messages at the same time: the other one did it, and this one comes after it.
        Err(error) if reason(&error) == Some("revision_conflict") && find().await?.is_none() => {
            Ok(())
        }
        done => done.map(drop),
    }
}
