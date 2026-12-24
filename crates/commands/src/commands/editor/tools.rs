//! Which tools of the editor a chat works with. A change of them is a change of the chat, as with `/model`.

use serde::Serialize;
use serde_json::{Map, Value, json};
use subtle::ConstantTimeEq;
use tracing::warn;

use super::{
    super::{
        discard::storage,
        loose::Pairs,
        picks::{BIND, of_policy},
        step::{Step, except, is_a, new, refusal},
    },
    check::{check_editor, check_servers, digest_of, to_json},
    held::{Kept, by_index, disconnect, held, scope_of},
};
use crate::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Plain, PlainRef, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(REBIND, |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::argument(&call, "policy");
        let Plain(servers) = call.get("servers")?;
        choose(&authority, &call.get::<String>("sid")?, &policy, &servers).await
    }),
    function!("gateway.session_local_mcp:bind_editor_mcp", |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::argument(&call, "policy");
        let Plain(servers) = call.get("servers")?;
        let chat: String = call.get("sid")?;
        async {
            if !is_true(&servers) {
                return Ok(json!(policy));
            }
            let args = (&authority, chat, policy, PlainRef(&servers));
            let policy = first(&authority.other(REBIND).part_of("", args).await?).await?;
            give(&authority, &policy, &servers).await?;
            Ok(json!(policy))
        }
        .await
    }),
    function!("gateway.session_local_mcp:attach_editor_mcp", |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::argument(&call, "policy");
        let Plain(servers) = call.get("servers")?;
        give(&authority, &policy, &servers)
            .await
            .map(|()| Value::Null)
    }),
    function!("gateway.session_local_mcp:resume_editor_mcp", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        let Plain(editor) = call.get("editor")?;
        resume(&authority, &chat, &editor)
            .await
            .map(|()| Value::Null)
    }),
    function!("gateway.session_local_mcp:install_editor_mcp", |call| {
        let authority = Live::argument(&call, "authority");
        let Plain(servers) = call.get("servers")?;
        let chat: String = call.get("sid")?;
        install(&authority, &chat, &servers)
            .await
            .map(|()| Value::Null)
    }),
    function!("gateway.session_local_mcp:announce_tools_changed", |call| {
        let Some(live) = Live::optional(&call, "live") else {
            return Some(Value::Null.into());
        };
        announce(&live, &Live::argument(&call, "result"))
            .await
            .map(|()| Value::Null)
    }),
    function!("gateway.session_local_mcp:prepare_editor_mcp", |call| {
        let authority = Live::argument(&call, "authority");
        let prepared: Value = call.get("prepared")?;
        let Plain(servers) = call.get("servers")?;
        prepare(&authority, &prepared, &servers).await
    })
    .in_step(),
    function!("gateway.session_local_mcp:refreeze_editor_mcp", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        renew_if_changed(&authority, &chat)
            .await
            .map(|()| Value::Null)
    })
    .in_step(),
    function!("gateway.session_local_mcp:_refreeze", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        renew(&authority, &chat).await.map(|()| Value::Null)
    })
    .in_step(),
    function!(PROBE, |call| {
        let authority = Live::argument(&call, "authority");
        let (Plain(kept), Plain(servers)) = (call.get("data")?, call.get("servers")?);
        probe(&authority, &kept, &servers, &call.get("cwd")?).await
    }),
    function!("gateway.session_local_mcp:_commit_refreeze", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        let Plain(servers) = call.get("servers")?;
        write(&authority, &chat, &servers)
            .await
            .map(|()| Value::Null)
    })
    .in_step(),
    function!("gateway.session_local_mcp:_child_secret_ref", |call| {
        let authority = Live::argument(&call, "authority");
        let parent = Live::argument(&call, "parent");
        let policy = json!(Live::argument(&call, "policy"));
        let child: String = call.get("child")?;
        with_secrets(&authority, &child, &parent, policy).await
    }),
    function!("gateway.session_local_mcp:prepare_branch_editor", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        let gate = Live::argument(&call, "gate");
        let Plain(servers) = call.get("servers")?;
        let servers = Some(servers).filter(|servers| !servers.is_null());
        branch(&authority, &chat, servers, &gate).await
    })
    .in_step(),
];

const REBIND: &str = "gateway.session_local_mcp:rebind_editor_mcp";
const PROBE: &str = "gateway.session_local_mcp:_refreeze.<locals>.probe";
pub(super) const BORROW: &str = "gateway.session_local_mcp:_borrowed";
/// The field of the owner with the lists of servers. They are only in the memory.
const LISTS: &str = "_local_editor_mcp";

/// The tools of the editor in the settings of a chat.
pub(super) async fn kept(policy: &Live<'_>) -> Step<Option<(Value, Kept)>> {
    let text: Option<String> = policy.field("editor_mcp_json").await?;
    let Some(text) = text.filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    let bad = |error: serde_json::Error| HermesError::new("builtins:ValueError", error.to_string());
    let value: Value = serde_json::from_str(&text).map_err(bad)?;
    if !is_true(&value) {
        return Ok(None);
    }
    let kept = serde_json::from_value(value.clone()).map_err(bad)?;
    Ok(Some((value, kept)))
}

async fn first<'a>(pair: &Live<'a>) -> Step<Live<'a>> {
    let first = pair.item(0).await?;
    first.ok_or_else(|| HermesError::new("builtins:TypeError", "there are no settings"))
}

async fn thread<'a>(authority: &Live<'a>, args: impl Serialize) -> Step<Live<'a>> {
    authority.other("asyncio:to_thread").part_of("", args).await
}

/// What the database has about the start of a chat.
async fn receipt<'a>(authority: &Live<'a>, chat: &Live<'_>) -> Step<Live<'a>> {
    let read = storage(authority).await?.part("bindings.receipt").await?;
    let id: Value = chat.field("session_id").await?;
    thread(authority, (read, id)).await
}

async fn restored<'a>(authority: &Live<'a>, receipt: &Live<'_>) -> Step<Live<'a>> {
    let policy = [receipt.part("policy").await?];
    of_policy(authority, "restore_policy")
        .part_of("", policy)
        .await
}

/// The settings of the chat with the tools that these servers have now, and whether the tools are other ones. A server
/// that does not answer is left out.
async fn choose(
    authority: &Live<'_>,
    chat: &str,
    policy: &Live<'_>,
    servers: &Value,
) -> Step<Value> {
    let old = kept(policy).await?.map(|(_, kept)| kept);
    let Tuple { items: before }: Tuple<Vec<String>> = policy.field("toolsets").await?;
    let is_old = |name: &String| old.as_ref().is_some_and(|old| old.has(name));
    let mut all: Vec<_> = before
        .iter()
        .filter(|name| !is_old(name))
        .cloned()
        .collect();
    let mut found = None;
    let mut schemas = json!({});
    if is_true(servers) {
        let scope = scope_of(authority, chat).await?;
        let held = held(authority, &scope).await?;
        let close = async {
            if is_true(&held.field("users").await?) {
                return Err(refusal("session_busy"));
            }
            // An open connection has the tools of its first day.
            disconnect(&held, &scope).await
        };
        held.hold("lock", close).await?;
        let (names, tools) = discover(authority, chat, policy, servers, &scope).await?;
        all.extend(
            names
                .values()
                .filter_map(Value::as_str)
                .map(|name| format!("mcp-{name}")),
        );
        schemas = tools;
        found = Some(to_json(&json!({
            "scope": scope, "fingerprint": digest_of(servers)?, "schemas": schemas, "names": names,
        }))?);
    }
    all.sort_unstable();
    all.dedup();
    let old_schemas = old.map_or_else(|| json!({}), |old| old.schemas);
    let is_changed = !python::equal(&old_schemas, &schemas) || all != before;
    let changes = json!({"editor_mcp_json": found, "toolsets": Tuple { items: all }});
    let policy = new("gateway.session_local_mcp:replace", [policy], changes);
    Ok(json!(Tuple {
        items: (policy, is_changed)
    }))
}

/// Connects to the servers, and gives the names of those that answer and their tools.
async fn discover(
    authority: &Live<'_>,
    chat: &str,
    policy: &Live<'_>,
    servers: &Value,
    scope: &str,
) -> Step<(Map<String, Value>, Value)> {
    let name = authority.other("gateway.session_local_mcp:_server_names");
    let names: Pairs<usize, String> = name.call("", (scope, PlainRef(servers))).await?;
    let names = names.into_vec();
    let folder: Value = policy.field("cwd").await?;
    let args = (
        authority,
        scope,
        PlainRef(servers),
        by_index(&names),
        folder,
    );
    let borrow = authority.other(BORROW);
    let scope = borrow.open("", args, json!({"partial": true})).await?;
    let work = async {
        let (tools, connected) = borrowed(&scope.object()?).await?;
        let missing = names.iter().filter(|(index, _)| !connected.contains(index));
        for (index, _) in missing {
            let name = python::repr(&servers[index]["name"]);
            warn!("Editor MCP server {name} failed discovery; session {chat} continues without it");
        }
        let names = names.iter().filter(|(index, _)| connected.contains(index));
        let names = names.map(|(index, name)| (index.to_string(), name.as_str().into()));
        Ok((names.collect(), tools))
    };
    let done = work.await;
    scope.leave(done).await
}

/// The tools of the open connections, and the places of the servers.
pub(super) async fn borrowed(both: &Live<'_>) -> Step<(Value, Vec<usize>)> {
    let Plain(tools) = both.value(0).await?;
    Ok((tools, both.value(1).await?))
}

/// Gives the list of servers to the owner of the chat. It must be the list that the chat was started with.
async fn give(authority: &Live<'_>, policy: &Live<'_>, servers: &Value) -> Step<()> {
    check_servers(authority, servers).await?;
    match kept(policy).await? {
        Some((_, kept)) if is_same(&kept, servers)? => put(authority, &kept.scope, servers).await,
        _ => Err(refusal("acp_mcp_policy_conflict")),
    }
}

fn is_same(kept: &Kept, servers: &Value) -> Step<bool> {
    let digest = digest_of(servers)?;
    Ok(kept.fingerprint.as_bytes().ct_eq(digest.as_bytes()).into())
}

async fn lists<'a>(authority: &Live<'a>) -> Step<Live<'a>> {
    if let Some(lists) = authority.child(LISTS).await? {
        return Ok(lists);
    }
    authority.set(LISTS, json!({})).await?;
    authority.part(LISTS).await
}

async fn put(authority: &Live<'_>, scope: &str, servers: &Value) -> Step<()> {
    lists(authority)
        .await?
        .put("", scope, PlainRef(servers))
        .await
}

/// The list of servers for these tools, if an editor gave it since the start of the gateway.
pub(super) async fn list_of(authority: &Live<'_>, kept: &Kept) -> Step<Option<Value>> {
    let Some(lists) = authority.child(LISTS).await? else {
        return Ok(None);
    };
    let list: Option<Plain> = lists.call("get", [&kept.scope]).await?;
    Ok(list.map(|Plain(list)| list))
}

/// An editor opens a chat again. An empty list keeps the servers of the chat, because each editor sends one.
async fn resume(authority: &Live<'_>, chat: &Live<'_>, editor: &Value) -> Step<()> {
    let servers = editor.get("mcp_servers");
    if editor.is_null() || servers.is_some_and(|servers| *servers == json!([])) {
        return Ok(());
    }
    let id: Value = chat.field("session_id").await?;
    let live = authority.part_of("sessions.__getitem__", [id]).await?;
    let find = of_policy(authority, "policy_for_source");
    let args = (authority.part("runner").await?, live.child("source").await?);
    let Some(policy) = find.make("", args).await? else {
        return Err(refusal("acp_mcp_policy_conflict"));
    };
    check_editor(authority, &policy.field("source").await?, editor).await?;
    match servers.filter(|servers| is_true(servers)) {
        Some(servers) => give(authority, &policy, servers).await,
        None => Ok(()),
    }
}

/// After a saved change of the servers, the owner has the new list.
async fn install(authority: &Live<'_>, chat: &str, servers: &Value) -> Step<()> {
    let store = storage(authority).await?;
    let receipt = store.part_of("bindings.receipt", [chat]).await?;
    let policy = restored(authority, &receipt).await?;
    match kept(&policy).await? {
        None => {
            let scope = scope_of(authority, chat).await?;
            let lists = lists(authority).await?;
            lists
                .call::<Value>("pop", (scope, Value::Null))
                .await
                .map(drop)
        }
        Some((_, kept)) if is_same(&kept, servers)? => put(authority, &kept.scope, servers).await,
        Some(_) => Ok(()),
    }
}

/// Tells the open programs that the chat has other tools now.
async fn announce(live: &Live<'_>, result: &Live<'_>) -> Step<()> {
    if !is_true(&result.call("get", ["tools_changed"]).await?) {
        return Ok(());
    }
    let item = async |name: &str| result.call::<Value>("__getitem__", [name]).await;
    let news = json!({
        "mcp_servers": item("mcp_servers").await?, "execution_generation": item("execution_generation").await?,
    });
    let id = live.given("session_id");
    let named = json!({"event_type": "session.tools_changed"});
    live.call_named::<Value>("event_stream.publish", (id, news), named)
        .await
        .map(drop)
}

/// A person changes the servers of an open chat.
async fn prepare(authority: &Live<'_>, prepared: &Value, servers: &Value) -> Step<Value> {
    let receipt = &prepared["snapshot"]["receipt"];
    let restore = of_policy(authority, "restore_policy");
    let old = restore.part_of("", [&receipt["policy"]]).await?;
    if old.field::<Value>("source").await? != "acp" {
        return Err(refusal("invalid_params"));
    }
    let choose = authority.other(REBIND);
    let args = (
        choose,
        authority,
        &receipt["session_id"],
        &old,
        PlainRef(servers),
    );
    let found = thread(authority, args).await?;
    let policy = first(&found).await?;
    let places = kept(&policy)
        .await?
        .map_or_default(|(_, kept)| kept.places());
    let usable: Vec<_> = places.iter().map(|index| &servers[index]["name"]).collect();
    let args = (authority, authority.given("prepared"), old, policy);
    let named = json!({"tools_changed": found.value::<bool>(1).await?, "mcp_servers": usable});
    let bound = authority.other(BIND).part_of_named("", args, named).await?;
    Ok(json!(bound))
}

/// Before an answer starts: if a server has other tools now, the chat takes them. An error here never stops the answer.
async fn renew_if_changed(authority: &Live<'_>, chat: &Live<'_>) -> Step<()> {
    match authority.child(LISTS).await? {
        Some(lists) if lists.is_true().await? => {}
        // No chat has servers of an editor.
        _ => return Ok(()),
    }
    let renew = authority.other("gateway.session_local_mcp:_refreeze");
    if let Err(error) = except(renew.call::<Value>("", (authority, chat)).await)? {
        let id: String = chat.field("session_id").await?;
        warn!(
            "Editor MCP re-check of session {id} failed; the turn runs on its frozen manifest: {}: {error}",
            error.class_name(),
        );
    }
    Ok(())
}

async fn renew(authority: &Live<'_>, chat: &Live<'_>) -> Step<()> {
    let policy = restored(authority, &receipt(authority, chat).await?).await?;
    let Some((data, kept)) = kept(&policy).await? else {
        return Ok(());
    };
    // Without the list the answer itself says what is missing.
    let Some(servers) = list_of(authority, &kept).await? else {
        return Ok(());
    };
    let folder: Value = policy.field("cwd").await?;
    let known = json!({
        "authority": authority, "data": PlainRef(&data), "servers": PlainRef(&servers), "cwd": folder,
    });
    let ask = authority.callback(PROBE, known, &[]).await?;
    let found: Tuple<(Plain, bool, Value)> = authority.function("asyncio:to_thread", [ask]).await?;
    let (Plain(tools), is_complete, is_drifted) = found.items;
    // A server that is down now is a fault of the answer. The chat does not lose its tools.
    if !is_complete || (python::equal(&tools, &kept.schemas) && !is_true(&is_drifted)) {
        return Ok(());
    }
    let commit = authority.other("gateway.session_local_mcp:_commit_refreeze");
    commit
        .call::<Value>("", (authority, chat, PlainRef(&servers)))
        .await
        .map(drop)
}

/// The tools that the servers have now, whether all servers answer, and whether one has other tools than before.
async fn probe(authority: &Live<'_>, data: &Value, servers: &Value, folder: &Value) -> Step<Value> {
    let names = authority.other("gateway.session_local_mcp:_frozen_names");
    let names = names
        .part_of("", (PlainRef(data), PlainRef(servers)))
        .await?;
    let owner = &data["scope"];
    let args = (authority, owner, PlainRef(servers), &names, folder);
    let scope = authority
        .other(BORROW)
        .open("", args, json!({"partial": true}))
        .await?;
    let work = async {
        let (tools, connected) = borrowed(&scope.object()?).await?;
        let mut is_changed = false;
        let is_complete = connected.len() == names.length().await?;
        if is_complete {
            // An open connection has the tools of its start. So ask the server.
            let ask = "gateway.session_local_mcp:_live_tools_changed";
            is_changed = authority.function(ask, (owner, &names)).await?;
        }
        Ok(json!(Tuple {
            items: (Plain(tools), is_complete, is_changed)
        }))
    };
    let done = work.await;
    scope.leave(done).await
}

/// Saves the new tools as a change of the chat, in the name of its owner.
async fn write(authority: &Live<'_>, chat: &Live<'_>, servers: &Value) -> Step<()> {
    let receipt = receipt(authority, chat).await?;
    let owner: Value = receipt.field("principal_id").await?;
    let read = storage(authority).await?.part("sessions.get").await?;
    let id: Value = chat.field("session_id").await?;
    let row = thread(authority, (read, &id)).await?;
    check_servers(authority, servers).await?;
    let request = json!({
        "session_id": id,
        "request_id": format!("editor-mcp-refreeze:{}", uuid::Uuid::new_v4().simple()),
        "expected_revision": row.field::<Value>("runtime_revision").await?,
        "expected_generation": row.field::<Value>("runtime_generation").await?,
        "operation": "editor_mcp",
        "payload": {"mcp_servers": {"fingerprint": digest_of(servers)?}},
    });
    let args = (authority, chat, request, PlainRef(servers));
    let named = json!({"principal_id": owner});
    let write = authority.other("gateway.session_mutations:write_mutation");
    write.call_named::<Value>("", args, named).await.map(drop)
}

/// The name of the saved secrets has the digest of the settings in it. So a branch with its own servers needs a new one.
async fn with_secrets(
    authority: &Live<'_>,
    child: &str,
    parent: &Live<'_>,
    policy: Value,
) -> Step<Value> {
    let of = |name| authority.other(&format!("gateway.session_policy_credentials:{name}"));
    let known: Option<String> = parent.field("config_secret_ref").await?;
    let start: String = of("PREFIX").field("").await?;
    if !known.is_some_and(|known| known.starts_with(&start)) {
        return Ok(policy);
    }
    let skip = json!({"skip": Tuple { items: [Value::Null; 0] }});
    let secrets = of("recover_config_secrets")
        .part_of_named("", (authority, parent), skip)
        .await?;
    let reference = new(
        "gateway.session_policy_credentials:config_reference",
        (authority, child, &policy, secrets),
        json!({}),
    );
    let changes = json!({"config_secret_ref": reference});
    Ok(new("gateway.session_local_mcp:replace", [policy], changes))
}

/// A branch of a chat gets its own connections: to the servers in the request, or to those of the first chat. `gate`
/// checks the request before a server starts.
async fn branch(
    authority: &Live<'_>,
    chat: &Live<'_>,
    servers: Option<Value>,
    gate: &Live<'_>,
) -> Step<Value> {
    let nothing = || {
        json!(Tuple {
            items: (Value::Null, Value::Null)
        })
    };
    let saved = match receipt(authority, chat).await {
        // It is a chat of a chat app. The branch itself refuses it.
        Err(error)
            if is_a(
                authority,
                &error,
                &["persistence.core.errors:AuthorityRefusal"],
            )
            .await? =>
        {
            return Ok(nothing());
        }
        saved => saved?,
    };
    let parent = restored(authority, &saved).await?;
    let servers = if let Some(servers) = servers {
        if parent.field::<Value>("source").await? != "acp" {
            return Err(refusal("invalid_params"));
        }
        servers
    } else {
        let Some((_, kept)) = kept(&parent).await? else {
            return Ok(nothing());
        };
        let list = list_of(authority, &kept).await?;
        list.ok_or_else(|| refusal("launch_credentials_unavailable"))?
    };
    let gated = gate.part_of("", ()).await?;
    let is_new: bool = gated.call("__contains__", ["snapshot"]).await?;
    if !is_new {
        // The same request came before, and this is its answer.
        return Ok(json!(Tuple {
            items: (gated, Plain(servers))
        }));
    }
    let request = format!("branch:{}", uuid::Uuid::new_v4().simple());
    let id = authority.other("persistence.authority.bindings:local_session_id");
    let profile: Value = saved.field("profile_id").await?;
    let principal: Value = saved.field("principal_id").await?;
    let child: String = id.call("", (profile, principal, &request)).await?;
    let args = (
        authority.other(REBIND),
        authority,
        &child,
        &parent,
        PlainRef(&servers),
    );
    let policy = first(&thread(authority, args).await?).await?;
    // A branch asks before each edit again.
    let policy = authority
        .other("gateway.session_local_mcp:replace")
        .part_of_named("", [policy], json!({"edit_approval_policy": "ask"}))
        .await?;
    let secrets = authority.other("gateway.session_local_mcp:_child_secret_ref");
    let policy = secrets
        .part_of("", (authority, &child, &parent, policy))
        .await?;
    let more = json!({
        "request_id": request, "child": child,
        "parent_editor_mcp_json": parent.field::<Value>("editor_mcp_json").await?,
        "editor_mcp_json": policy.field::<Value>("editor_mcp_json").await?,
        "toolsets": policy.field::<Tuple<Vec<Value>>>("toolsets").await?.items,
        "config_secret_ref": policy.field::<Value>("config_secret_ref").await?,
    });
    let prepared = new("builtins:dict", [gated], more);
    Ok(json!(Tuple {
        items: (prepared, Plain(servers))
    }))
}
