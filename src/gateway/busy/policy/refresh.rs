//! A person opens an old chat again. The chat then takes the settings of its profile as they are today: the tools, the
//! tool servers, the terminal. What the person chose for this chat stays.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::{
    Config, JsonText, POLICY, Path, Policy, REFUSED, Settings,
    create::{with_checkpoints, works_here},
    follow,
    keys::{Start, split},
    own, part, plain as config_of, present,
    read::{followed_by_all, is_pinned},
    secrets::{dictionary, have_moved, pairs, recover_all},
    surface, table,
    tools::{Kind, choose, server_name, servers_on},
};
use crate::gateway::{
    busy::{Step, made, partial, storage, tracked_write},
    commands::step::{except, is_a},
    python::{equal, is_true, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{answer, flow, for_python, inner, plain},
        values::{HermesPath, Plain, Record, Set, Tuple},
    },
};

const MODULE: &str = "gateway.session_policy_refresh:";
const IN_FLIGHT: &str = "_policy_refreshes";
const PENDING: &str = "_pending_adoptions";
const FORGET: &str = "gateway.session_policy_refresh:commit_refresh.<locals>.<lambda>";
const PUBLISH: &str = "gateway.session_policy_refresh:_commit_refresh.<locals>.<lambda>";
const SERVERS: &str = "mcp_servers";
/// These reasons are normal: a turn runs, or another change came first.
const BUSY: [&str; 3] = ["session_busy", "unknown_execution", "revision_conflict"];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    Rule::plain("gateway.session_policy_refresh:_follow", &[], |call| {
        let (Plain(Value::Object(mut target)), Plain(Value::Object(live))) =
            (call.get("target")?, call.get("live")?)
        else {
            return None;
        };
        follow(&mut target, &live, &call.get::<String>("key")?);
        let done = crate::gateway::rules::Answer::of(&())?;
        Some(done.changes("target", json!(Plain(Value::Object(target)))))
    }),
    Rule::flow(
        "gateway.session_policy_refresh:refreshed_policy",
        &[],
        |call| {
            Box::pin(async move {
                let policy: Policy = call.get("policy")?;
                let picked: Set<String> = call.get("picked").or_else(|| {
                    let items = call.get::<Tuple<Vec<String>>>("picked")?.items;
                    Some(Set {
                        items,
                        is_frozen: true,
                    })
                })?;
                let near = Live::argument(&call, "policy");
                let wish = Wish {
                    picked: picked.items,
                    servers_only: call.get("mcp_only")?,
                };
                answer(
                    async {
                        let live = config_of(call.get("live").unwrap_or_default())?;
                        let terminal = config_of(call.get("terminal").unwrap_or_default())?;
                        let fresh = refreshed(&near, &policy, live, terminal, &wish).await?;
                        Ok(fresh.map_or_else(
                            || {
                                json!(Tuple {
                                    items: (
                                        &near,
                                        json!({}),
                                        Set::<Value> {
                                            items: Vec::new(),
                                            is_frozen: false
                                        }
                                    )
                                })
                            },
                            Fresh::object,
                        ))
                    }
                    .await,
                )
            })
        },
    )
    .in_step(),
    plain!(
        "gateway.session_policy_refresh:_server_name",
        &[],
        |call, servers: Set<String>, name: String| {
            server_name(servers.items.iter(), &name).to_owned()
        }
    ),
    flow!(
        "gateway.session_policy_refresh:_prepare",
        |call, session_id: Value, mcp_only: bool, adopt_only: bool| async {
            prepare(
                &Live::argument(call, "authority"),
                &session_id,
                mcp_only,
                adopt_only,
            )
            .await
        }
    ),
    flow!(
        "gateway.session_policy_refresh:_rebind",
        |call, session_id: String, old: Policy, policy: Policy| async {
            let owner = Live::argument(call, "authority");
            let fresh = pairs(call.get("fresh").unwrap_or_default()).ok_or_else(for_python)?;
            let replaced = call.get::<Set<Value>>("replaced").ok_or_else(for_python)?;
            rebind(&owner, session_id, &old, policy, fresh, &replaced.items).await
        }
    ),
    flow!(
        "gateway.session_policy_refresh:_pending_adoptions",
        |call| async { table(&Live::argument(call, "authority"), PENDING, "builtins:set").await }
    ),
    flow!("gateway.session_policy_refresh:_in_flight", |call| async {
        table(
            &Live::argument(call, "authority"),
            IN_FLIGHT,
            "builtins:dict",
        )
        .await
    }),
    flow!(
        "gateway.session_policy_refresh:refresh_settled",
        |call, session_id: Value| async {
            settle(&Live::argument(call, "authority"), &session_id).await
        }
    ),
    flow!(
        "gateway.session_policy_refresh:commit_refresh",
        |call, mcp_only: bool, adopt_only: bool| async {
            let owner = Live::argument(call, "authority");
            let near = owner.given("ref");
            let id: Value = near.field("session_id").await?;
            let refreshes = table(&owner, IN_FLIGHT, "builtins:dict").await?;
            let task = loop {
                settle(&owner, &id).await?;
                let _gate = ONE_START.lock().await;
                if running(&refreshes, &id).await?.is_some() {
                    continue;
                }
                let work = made(
                    &format!("{MODULE}_commit_refresh"),
                    &(&owner, &near, mcp_only, adopt_only),
                );
                let track = owner.other("gateway.session_runtime_workers:track_mutation");
                let task = track.later("", (&owner, work)).await?;
                let task = task.ok_or_else(for_python)?;
                refreshes.put("", str_of(&id), &task).await?;
                break task;
            };
            let known = json!({"refreshes": refreshes, "session_id": id});
            let forget = owner.callback(FORGET, known, &["done"]).await?;
            task.call::<()>("add_done_callback", [forget]).await?;
            owner.other("asyncio:shield").make("", [task]).await
        }
    ),
    inner!(FORGET, |call, session_id: Value| async {
        let refreshes = Live::argument(call, "refreshes");
        if let Some(known) = refreshes.make("get", [&session_id]).await?
            && known.same(&refreshes.given("done")).await?
        {
            refreshes
                .call::<Value>("pop", (session_id, Value::Null))
                .await?;
        }
        Ok(())
    }),
    flow!(
        "gateway.session_policy_refresh:_commit_refresh",
        |call, mcp_only: bool, adopt_only: bool| async {
            let owner = Live::argument(call, "authority");
            commit(&owner, &owner.given("ref"), mcp_only, adopt_only).await
        }
    ),
    inner!(PUBLISH, |call, moved: bool| async {
        let owner = Live::argument(call, "authority");
        owner
            .function::<Value>(
                &format!("{MODULE}_publish"),
                (&owner, owner.given("ref"), moved),
            )
            .await
    }),
    flow!(
        "gateway.session_policy_refresh:refresh_resumed_policy",
        |call, attached: bool| async {
            let owner = Live::argument(call, "authority");
            let near = owner.given("ref");
            let id: Value = near.field("session_id").await?;
            if attached
                && !table(&owner, PENDING, "builtins:set")
                    .await?
                    .call::<bool>("__contains__", [&id])
                    .await?
            {
                return Ok(());
            }
            let commit = owner.other(&format!("{MODULE}commit_refresh"));
            let named = if attached {
                json!({"adopt_only": true})
            } else {
                json!({})
            };
            let Err(error) = except(commit.call_named::<Value>("", (&owner, near), named).await)?
            else {
                return Ok(());
            };
            let of = |name: &str| {
                Some(error.field(name))
                    .filter(|value| is_true(value))
                    .map(str_of)
            };
            let is_store = is_a(
                &owner,
                &error,
                &["persistence.core.errors:TransientStoreError"],
            )
            .await?;
            let mut reason = match of("reason").filter(|_| !is_store) {
                Some(reason) => reason,
                None => {
                    owner
                        .function("storage_user_copy:error_type_name", [&error])
                        .await?
                }
            };
            let is_busy = BUSY.contains(&reason.as_str());
            if let Some(field) = of("field") {
                let detail = of("detail").map_or_default(|detail| format!(": {detail}"));
                reason = format!("{reason}[{field}]{detail}");
            }
            let id = str_of(&id);
            if is_busy {
                tracing::info!("Session {id} keeps its stored policy on resume: {reason}");
            } else {
                tracing::warn!("Session {id} keeps its stored policy on resume: {reason}");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_policy_refresh:drop_session_terminal",
        |call| async {
            let owner = Live::argument(call, "authority");
            drop_terminal(&owner, &owner.given("ref")).await
        }
    ),
    flow!(
        "gateway.session_policy_refresh:_publish",
        |call, moved: bool| async {
            let owner = Live::argument(call, "authority");
            let near = owner.given("ref");
            let id: Value = near.field("session_id").await?;
            if moved {
                // It comes first: no turn must start with the terminal of the old settings.
                let drop = owner.other(&format!("{MODULE}drop_session_terminal"));
                let done = owner
                    .function::<Value>("asyncio:to_thread", (drop, &owner, &near))
                    .await;
                if let Err(error) = except(done)? {
                    let (id, error) = (str_of(&id), error.text());
                    tracing::warn!(
                        "Session {id} refreshed without dropping its terminal environment: {error}"
                    );
                }
            }
            owner
                .function::<Value>("gateway.session_local:publish_local_policy", (&owner, &id))
                .await?;
            // The queue can have stopped while the new settings were only in the database.
            owner.call::<Value>("_schedule", [&near]).await?;
            owner.call::<Value>("_publish_pending", [&near]).await?;
            owner
                .function::<Value>(
                    "gateway.session_local:publish_local_session_info",
                    (&owner, &near),
                )
                .await
                .map(drop)
        }
    ),
];

/// Only one caller at a time looks for a refresh that runs, and starts one.
static ONE_START: Mutex<()> = Mutex::const_new(());

/// What the person asks for when the chat opens again.
struct Wish {
    /// What the person changed in this chat after its start.
    picked: Vec<String>,
    /// Only the tool servers come from the settings of today.
    servers_only: bool,
}

/// New settings for a chat.
struct Fresh {
    policy: Policy,
    /// The keys of the parts that are new.
    secrets: Vec<(Path, Value)>,
    /// These parts are new. Nothing means the terminal.
    replaced: Vec<Value>,
}

impl Fresh {
    fn object(self) -> Value {
        let replaced = Set {
            items: self.replaced,
            is_frozen: false,
        };
        json!(Tuple {
            items: (self.policy, dictionary(&self.secrets), replaced)
        })
    }
}

/// The settings of a chat with those of its profile as they are today, or nothing when they are the same.
async fn refreshed(
    near: &Live<'_>,
    policy: &Policy,
    live: Config,
    terminal: Config,
    wish: &Wish,
) -> Step<Option<Fresh>> {
    let old = &policy.fields;
    let live = present(live);
    let mut config = old.config_json.value.clone();
    let (mut secrets, mut replaced) = (Vec::new(), Vec::new());
    let mut tools = old.toolsets.items.clone();
    let mut terminal = terminal;
    if wish.servers_only {
        terminal = old.terminal_json.value.clone();
    } else {
        tools = take_settings(near, old, &mut config, &live, &wish.picked).await?;
        let request = &old.request_json.value;
        let is_chosen = request.get("cwd_explicit") == Some(&json!(true));
        // The chat stays in its own folder.
        if is_chosen || wish.picked.iter().any(|name| name == "workspace") || works_here(&terminal)
        {
            terminal.insert("TERMINAL_CWD".to_owned(), json!(old.cwd));
        }
        let mut value = Value::Object(terminal);
        secrets = split(near, &mut value, &[Value::Null]).await?;
        terminal = config_of(json!(Plain(value)))?;
        replaced.push(Value::Null);
    }
    if old.editor_mcp_json.is_none()
        && let Some(found) = take_servers(near, old, &mut config, &live, &tools).await?
    {
        tools = found.0;
        secrets.extend(found.1);
        replaced.push(json!(SERVERS));
    }
    let is_same = |new: &Config, old: &JsonText| equal(&json!(new), &json!(old.value));
    if is_same(&config, &old.config_json)
        && tools == old.toolsets.items
        && is_same(&terminal, &old.terminal_json)
        && !have_moved(old.config_secret_ref.as_deref(), &secrets, &replaced)
            .ok_or_else(for_python)?
    {
        return Ok(None);
    }
    let fields = Settings {
        toolsets: Tuple { items: tools },
        config_json: JsonText::new(config)?,
        terminal_json: JsonText::new(terminal)?,
        ..old.clone()
    };
    Ok(Some(Fresh {
        policy: Record {
            class: POLICY.into(),
            fields,
        },
        secrets,
        replaced,
    }))
}

/// Takes the limits, the thinking, the check points and the tools. The answer is the tools.
///
/// It is `gateway.session_policy_refresh:_settings` of Hermes. `gateway.session_policy_refresh:_terminal` of Hermes is
/// in the caller.
async fn take_settings(
    near: &Live<'_>,
    old: &Settings,
    config: &mut Config,
    live: &Config,
    picked: &[String],
) -> Step<Vec<String>> {
    let empty = Config::new();
    let live_agent = part(live, "agent").unwrap_or(&empty);
    let mut agent = part(config, "agent").cloned().unwrap_or_default();
    let mut keys = Vec::new();
    if !old.has_asked("max_turns") {
        keys.push("max_turns");
    }
    let is_asked = old.has_asked("reasoning") || picked.iter().any(|name| name == "reasoning");
    if !is_pinned(config, "reasoning", is_asked) {
        keys.extend(["reasoning_effort", "reasoning_overrides"]);
    }
    let mut tools = old.toolsets.items.clone();
    if !old.has_asked("toolsets") && old.editor_mcp_json.is_none() {
        keys.push("disabled_toolsets");
        follow(config, live, "platform_toolsets");
        tools = choose(near, None, &mut live.clone(), Kind::from(old))
            .await?
            .into_iter()
            .collect();
    }
    for key in keys {
        follow(&mut agent, live_agent, key);
    }
    if !agent.is_empty() || config.contains_key("agent") {
        config.insert("agent".to_owned(), Value::Object(agent));
    }
    if !old.has_asked("max_turns") {
        follow(config, live, "max_turns");
    }
    follow(config, live, "checkpoints");
    if old.request_json.value.get("checkpoints") == Some(&json!(true)) {
        with_checkpoints(config);
    }
    Ok(tools)
}

/// Takes the tool servers of the profile, as far as this chat uses them. The answer is the tools and the keys of the
/// servers, or nothing when the tools that the client chose are not good any more.
///
/// It is `gateway.session_policy_refresh:_mcp_servers` of Hermes.
async fn take_servers(
    near: &Live<'_>,
    old: &Settings,
    config: &mut Config,
    live: &Config,
    tools: &[String],
) -> Step<Option<(Vec<String>, Vec<(Path, Value)>)>> {
    let names = |config: &Config| {
        part(config, SERVERS).map_or_else(Vec::new, |servers| servers.keys().cloned().collect())
    };
    let (before, now) = (names(config), names(live));
    let known: Vec<String> = [before.as_slice(), &now].concat();
    let is_on = servers_on(near, live).await?;
    let mut wish = old
        .request_json
        .value
        .get("toolsets")
        .filter(|wish| !wish.is_null())
        .cloned();
    let mut picked = BTreeSet::new();
    if let Some(wish) = &mut wish {
        // The servers that the client chose are a limit. When all of them are gone, the chat has none.
        let Value::Array(wish) = wish else {
            return Err(for_python());
        };
        let server = |name: &Value| {
            name.as_str()
                .map(|name| server_name(known.iter(), name).to_owned())
        };
        picked.extend(
            wish.iter()
                .filter_map(server)
                .filter(|name| known.contains(name)),
        );
        wish.retain(|name| {
            server(name).is_none_or(|name| !picked.contains(&name) || is_on.contains(&name))
        });
    }
    let selected = match choose(near, wish.as_ref(), &mut live.clone(), Kind::from(old)).await {
        Err(error) if error.is(REFUSED) => return Ok(None),
        selected => selected?,
    };
    // A server that the client chose stays in the list also when it is gone, so that its name keeps its meaning.
    let gone: Vec<_> = picked.iter().filter(|name| !now.contains(name)).collect();
    let mut secrets = Vec::new();
    if live.contains_key(SERVERS) || !gone.is_empty() {
        let mut servers = if gone.is_empty() {
            live[SERVERS].clone()
        } else {
            let mut servers = part(live, SERVERS).cloned().unwrap_or_default();
            servers.extend(
                gone.into_iter()
                    .map(|name| (name.clone(), json!({"enabled": false}))),
            );
            Value::Object(servers)
        };
        secrets = split(near, &mut servers, &[json!(SERVERS)]).await?;
        config.insert(SERVERS.to_owned(), servers);
    } else {
        config.shift_remove(SERVERS);
    }
    let servers = selected
        .into_iter()
        .filter(|name| is_on.contains(name) && (picked.is_empty() || picked.contains(name)));
    let mut tools: BTreeSet<String> = tools
        .iter()
        .filter(|name| !known.contains(name))
        .cloned()
        .collect();
    tools.extend(servers);
    Ok(Some((tools.into_iter().collect(), secrets)))
}

/// The new settings of a chat, from the database and the files of its profile, or nothing when all is the same.
///
/// `adopt_only` is for a chat of a bot from an older gateway: it only begins to follow its profile.
async fn prepare(
    owner: &Live<'_>,
    id: &Value,
    servers_only: bool,
    adopt_only: bool,
) -> Step<Option<Value>> {
    let store = storage(owner).await?;
    let count: Value = store
        .part_of("sessions.get", [id])
        .await?
        .field("runtime_generation")
        .await?;
    let stored = store
        .part_of("bindings.receipt", [id])
        .await?
        .part("policy")
        .await?;
    let old = own(owner, "restore_policy").part_of("", [&stored]).await?;
    let now: Policy = old.field("").await?;
    if now.fields.ignore_user_config || surface(&now.fields.source).is_none() {
        return Ok(None);
    }
    let home: HermesPath = store.field("scope.profile_dir").await?;
    let mut terminal = Config::new();
    if !servers_only && !adopt_only {
        let read = "terminal_backends.terminal_scope:build_profile_terminal_scope";
        terminal = config_of(owner.function(read, [&home]).await?)?;
    }
    let live = owner
        .other("gateway.session_local:load_profile_config")
        .part_of("", [&home])
        .await?;
    let picked = store.part_of("runtime.policy_picks", [id]).await?;
    let mut base = old.clone();
    if !servers_only {
        let module = "gateway.session_local_migration:";
        let follow = owner.other(&format!("{module}follow_bot_chat"));
        base = follow
            .part_of("", (owner, id, &old, &live, &picked))
            .await?;
        base = owner
            .other(&format!("{module}desktop_bot_chat"))
            .part_of("", (owner, id, &base))
            .await?;
    }
    let is_old = base.same(&old).await?;
    let nothing = || {
        json!(Set::<Value> {
            items: Vec::new(),
            is_frozen: false
        })
    };
    if adopt_only {
        return Ok((!is_old).then(|| {
            json!(Tuple {
                items: (stored, old, base, json!({}), nothing(), count)
            })
        }));
    }
    let picked: Vec<String> = owner.function("builtins:list", [picked]).await?;
    let wish = Wish {
        picked,
        servers_only,
    };
    let start: Policy = base.field("").await?;
    let Some(fresh) = refreshed(
        owner,
        &start,
        config_of(live.field("").await?)?,
        terminal,
        &wish,
    )
    .await?
    else {
        return Ok((!is_old).then(|| {
            json!(Tuple {
                items: (stored, old, base, json!({}), nothing(), count)
            })
        }));
    };
    let replaced = Set {
        items: fresh.replaced,
        is_frozen: false,
    };
    let known = (
        stored,
        old,
        fresh.policy,
        dictionary(&fresh.secrets),
        replaced,
        count,
    );
    Ok(Some(json!(Tuple { items: known })))
}

/// Gives the new settings the keys of the chat. The parts that are new have their keys from the profile of today.
async fn rebind(
    owner: &Live<'_>,
    session: String,
    old: &Policy,
    policy: Policy,
    fresh: Vec<(Path, Value)>,
    replaced: &[Value],
) -> Step<Policy> {
    let mut skip = Vec::new();
    if policy.fields.follows() {
        skip.extend(followed_by_all().into_iter().map(Value::from));
    }
    skip.extend_from_slice(replaced);
    let mut secrets = Vec::new();
    if old
        .fields
        .config_secret_ref
        .as_ref()
        .is_some_and(|name| !name.is_empty())
    {
        secrets = recover_all(owner, old, &skip).await?.values;
    }
    for (path, value) in fresh {
        match secrets.iter_mut().find(|(known, _)| *known == path) {
            Some(known) => known.1 = value,
            None => secrets.push((path, value)),
        }
    }
    let key: Option<String> = own(owner, "launch_key").call("", (owner, old)).await?;
    Start {
        owner,
        session,
        key,
        is_of_owner: false,
    }
    .bind(policy, secrets)
    .await
}

/// The refresh of a chat that runs now.
async fn running<'a>(refreshes: &Live<'a>, id: &Value) -> Step<Option<Live<'a>>> {
    let Some(task) = refreshes.make("get", [id]).await? else {
        return Ok(None);
    };
    Ok((!task.call::<bool>("done", ()).await?).then_some(task))
}

/// Waits until no refresh of this chat runs. The end of a sandbox can take 15 seconds.
async fn settle(owner: &Live<'_>, id: &Value) -> Step<()> {
    let refreshes = table(owner, IN_FLIGHT, "builtins:dict").await?;
    while let Some(task) = running(&refreshes, id).await? {
        let id = str_of(id);
        tracing::debug!("Session {id} waits for its policy refresh to publish");
        owner.other("asyncio:wait").make("", [[task]]).await?;
    }
    Ok(())
}

async fn commit(
    owner: &Live<'_>,
    near: &Live<'_>,
    servers_only: bool,
    adopt_only: bool,
) -> Step<bool> {
    let id: Value = near.field("session_id").await?;
    let prepare = owner.other(&format!("{MODULE}_prepare"));
    let known = (prepare, owner, &id, servers_only, adopt_only);
    let prepared = owner.other("asyncio:to_thread").make("", known).await?;
    let pending = if servers_only {
        None
    } else {
        Some(table(owner, PENDING, "builtins:set").await?)
    };
    let forget = async || match &pending {
        Some(pending) => pending.call::<Value>("discard", [&id]).await.map(drop),
        None => Ok(()),
    };
    let Some(prepared) = prepared else {
        forget().await?;
        return Ok(false);
    };
    let stored = prepared.part_of("__getitem__", [0]).await?;
    let rest = owner
        .other("operator:itemgetter")
        .part_of("", [1, 2, 3, 4, 5])
        .await?;
    let rest: Tuple<(Policy, Policy, Value, Set<Value>, Value)> =
        rest.call("", [&prepared]).await?;
    let (old, policy, secrets, replaced, count) = rest.items;
    let starts = policy.fields.follows() && !old.fields.follows();
    if let Some(pending) = pending
        .as_ref()
        .filter(|_| starts || policy.fields.platform != old.fields.platform)
    {
        pending.call::<Value>("add", [&id]).await?;
    }
    let of = |policy: &Policy| json!(policy.fields.terminal_json.value);
    let moved = !equal(&of(&policy), &of(&old));
    let secrets = pairs(secrets).ok_or_else(for_python)?;
    let policy = rebind(owner, str_of(&id), &old, policy, secrets, &replaced.items).await?;
    let write = storage(owner)
        .await?
        .part("runtime.commit_refreshed_policy")
        .await?;
    let epoch: Value = owner.field("epoch").await?;
    let new = made("dataclasses:asdict", &[policy]);
    let named = json!({"session_id": id, "old": stored, "new": new, "generation": count});
    let write = partial(owner, (write, epoch), named).await?;
    let known = json!({"authority": owner, "ref": near, "moved": moved});
    let then = owner.callback(PUBLISH, known, &["_generation"]).await?;
    tracked_write::<Value>(owner, write, json!({"then": then})).await?;
    forget().await?;
    Ok(true)
}

/// Closes the terminals of a chat, because its settings for them changed. A terminal that chats share stays.
async fn drop_terminal(owner: &Live<'_>, near: &Live<'_>) -> Step<()> {
    let id: Value = near.field("session_id").await?;
    let receipt = storage(owner)
        .await?
        .part_of("bindings.receipt", [&id])
        .await?;
    let mut ids = vec![id.clone(), receipt.field("current_target").await?];
    ids.dedup();
    let route: Value = owner
        .part_of("sessions.__getitem__", [&id])
        .await?
        .field("route")
        .await?;
    let terminals = |name: &str| owner.other(&format!("tools.terminal_tool:{name}"));
    let work = async {
        let mut keys: Vec<Value> = Vec::new();
        for name in [json!(format!("session:{}", str_of(&route)))]
            .iter()
            .chain(&ids)
        {
            let key = terminals("_qualify_task_key").call("", [name]).await?;
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        for name in [&route].into_iter().chain(&ids) {
            own(owner, "unbind_turn_workspace")
                .call::<Value>("", [name])
                .await?;
            terminals("clear_session_cwd")
                .call::<Value>("", [name])
                .await?;
        }
        let forget = "gateway.session_terminal_cwd:forget_turn_cwd";
        owner
            .function::<Value>(forget, (owner.part("runner").await?, &route))
            .await?;
        Ok(keys)
    };
    let scope = owner.other("gateway.session_authorities:owner_scope");
    for key in scope.within("", [owner], work).await? {
        owner
            .function::<Value>("terminal_backends.lifecycle:cleanup_vm", [key])
            .await?;
    }
    Ok(())
}
