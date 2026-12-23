//! The start screens that the gateway keeps for some seconds. To make one takes long, because it asks each tool if it
//! can work. Two clients that ask at the same time get the same one.

use serde_json::{Value, json};

use super::super::super::{
    client::start,
    loose::text,
    step::{Step, except, is_a, new, read},
};
use super::{ALL, tool_names};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_local_inventory:_policy_inventory_key",
        |call| {
            match Live::optional(&call, "policy") {
                Some(policy) => of_policy(&policy).await,
                None => Ok(Value::Null),
            }
        }
    ),
    function!(
        "gateway.session_local_inventory:_agent_inventory_key",
        |call| {
            match Live::optional(&call, "agent") {
                Some(agent) => of_agent(&agent).await,
                None => Ok(Value::Null),
            }
        }
    ),
    function!(
        "gateway.session_local_inventory:_config_file_fingerprint",
        |call| {
            let any = Live::name(&call, "hermes_cli.config_backend:config_cache_version");
            of_settings(&any, &call.get("profile_id")?).await
        }
    ),
    function!(
        "gateway.session_local_inventory:_mcp_runtime_signature",
        |call| { of_servers(&Live::name(&call, "sys:modules")).await }
    ),
    function!(
        "gateway.session_local_inventory:_inventory_cache_key",
        |call| {
            let authority = Live::argument(&call, "authority");
            Screen {
                policy: Live::optional(&call, "policy"),
                agent: Live::optional(&call, "agent"),
                folder: call.get("cwd")?,
                authority: &authority,
            }
            .key()
            .await
            .map(|key| json!(key))
        }
    ),
    function!(READ_ERROR, |call| {
        let done = Live::argument(&call, "done");
        let read = async {
            if !is_true(&done.call("cancelled", ()).await?) {
                done.call::<Value>("exception", ()).await?;
            }
            Ok(Value::Null)
        };
        read.await
    }),
    function!(
        "gateway.session_local_inventory:_cached_session_inventory",
        |call| {
            let authority = Live::argument(&call, "authority");
            let screen = Screen {
                policy: Live::optional(&call, "policy"),
                agent: Live::optional(&call, "agent"),
                folder: call.get("cwd")?,
                authority: &authority,
            };
            let found = screen.get(call.get("max_age_s")?, call.get("serve_stale")?);
            found.await.map(|items| json!(Tuple { items }))
        }
    )
    .in_step(),
    function!(BUILD, |call| {
        let authority = Live::argument(&call, "authority");
        let screen = Screen {
            policy: Live::optional(&call, "policy"),
            agent: Live::optional(&call, "agent"),
            folder: call.get("cwd")?,
            authority: &authority,
        };
        screen.make(call.get("is_loaded")?).await
    })
    .in_step(),
];

const BUILD: &str = "gateway.session_local_inventory:_cached_session_inventory.<locals>._build";
const READ_ERROR: &str = "gateway.session_local_inventory:_consume_unobserved";
const MOST: usize = 32;
/// The age in seconds of a screen that a new client can still get.
pub(super) const OF_NEW: f64 = 30.0;
/// The same for a client that was away for a short time.
pub(super) const OF_OPEN: f64 = 300.0;

/// The value of a field, or `None` when the object does not have it.
fn maybe(of: &Live<'_>, name: &str) -> Value {
    new("builtins:getattr", (of, name, Value::Null), json!({}))
}

/// What the settings of the chat are. The screen changes when they change.
async fn of_policy(policy: &Live<'_>) -> Step<Value> {
    let is_usual: bool = policy
        .function("dataclasses:is_dataclass", [policy])
        .await?;
    if is_usual && !policy.is_one_of(&["builtins:type"]).await? {
        let names = [
            "source",
            "platform",
            "cwd",
            "model",
            "toolsets",
            "config_json",
            "request_json",
            "safe_mode",
            "ignore_user_config",
            "coding_posture",
            "editor_mcp_json",
        ];
        return read(policy, &names).await;
    }
    let mut items = vec![new("builtins:id", [policy], json!({}))];
    let names = ["source", "platform", "cwd", "model"];
    items.extend(names.map(|name| maybe(policy, name)));
    let groups = policy.child("toolsets").await?;
    let groups = groups.map_or_else(|| json!([]), |groups| json!(groups));
    items.push(new("builtins:tuple", [groups], json!({})));
    Ok(json!(Tuple { items }))
}

/// What the agent of the chat has.
async fn of_agent(agent: &Live<'_>) -> Step<Value> {
    let lists = ["builtins:list", "builtins:tuple"];
    let names = match agent.child("tools").await? {
        Some(tools) if tools.is_one_of(&lists).await? => {
            let items = match except(tool_names(&tools).await)? {
                Ok(names) => names,
                // Something there is not a usual tool.
                Err(_) => usual_names(&tools).await?,
            };
            json!(Tuple { items })
        }
        _ => Value::Null,
    };
    let prompt: Option<Value> = agent.known_field("_cached_system_prompt").await?;
    let prompt = prompt.filter(is_true).unwrap_or_else(|| json!(""));
    let mut items = vec![new("builtins:id", [agent], json!({})), names, prompt];
    let fields = ["provider", "requested_provider", "base_url", "model"];
    items.extend(fields.map(|name| maybe(agent, name)));
    let size = "context_compressor.context_length";
    items.push(agent.known_field(size).await?.unwrap_or_default());
    let sets = ["builtins:set", "builtins:frozenset"];
    items.push(match agent.child("enabled_toolsets").await? {
        Some(all) if all.is_one_of(&[lists, sets].concat()).await? => {
            let names = new("builtins:map", (all.other("builtins:str"), all), json!({}));
            let names = new("builtins:sorted", [names], json!({}));
            new("builtins:tuple", [names], json!({}))
        }
        _ => Value::Null,
    });
    Ok(json!(Tuple { items }))
}

async fn usual_names(tools: &Live<'_>) -> Step<Vec<Value>> {
    let tools: Vec<Value> = tools.function("builtins:list", [tools]).await?;
    let names = tools.into_iter().filter_map(|mut tool| {
        let name = tool.get_mut("function")?.get_mut("name")?;
        Some(name.take())
    });
    Ok(names.collect())
}

/// Which version of `config.yaml` the profile has.
async fn of_settings(any: &Live<'_>, profile: &Value) -> Step<Value> {
    if !is_true(profile) {
        return Ok(Value::Null);
    }
    let path = (text(profile), "config.yaml");
    let path = new("pathlib:Path", path, json!({}));
    let version = "hermes_cli.config_backend:config_cache_version";
    match any.made_by(version, [path]).await {
        Err(error) if is_a(any, &error, &["builtins:OSError", "builtins:ImportError"]).await? => {
            Ok(Value::Null)
        }
        version => Ok(json!(version?)),
    }
}

/// Which MCP servers work now. This never starts one.
async fn of_servers(modules: &Live<'_>) -> Step<Value> {
    let manager = modules.make("get", ["tools.mcp.manager"]).await?;
    let store = match manager {
        Some(manager) => manager.child("_store").await?,
        None => None,
    };
    let Some(store) = store else {
        let none = "gateway.session_local_inventory:_EMPTY_MCP_RUNTIME_SIG";
        return modules.other(none).field("").await;
    };
    let read = async {
        // Each set is made while nothing else can change the servers.
        let set = store.other("builtins:frozenset");
        let servers = [store.part_of("servers.items", ()).await?];
        let servers = store.made_by("builtins:list", servers).await?;
        let mut states = Vec::new();
        if let Some(servers) = &servers {
            for at in 0..servers.length().await? {
                if let Some(server) = servers.item(at).await? {
                    states.push(of_server(&server).await?);
                }
            }
        }
        let states = set.part_of("", [states]).await?;
        let starting = set.part_of("", [store.part("connecting").await?]).await?;
        let errors = store.part("connect_errors").await?;
        let texts = (
            errors.other("builtins:str"),
            errors.part_of("values", ()).await?,
        );
        let texts = new("builtins:map", texts, json!({}));
        let errors = new("builtins:zip", (errors, texts), json!({}));
        let errors = set.part_of("", [errors]).await?;
        let lazy = store.part("lazy_tool_names").await?;
        let sizes = (
            lazy.other("builtins:len"),
            lazy.part_of("values", ()).await?,
        );
        let sizes = new("builtins:map", sizes, json!({}));
        let sizes: Vec<Value> = lazy.function("builtins:list", [sizes]).await?;
        let names: Vec<Value> = lazy.function("builtins:list", [&lazy]).await?;
        let known = store.part("lazy_configs").await?;
        let known: Vec<Value> = known.function("builtins:list", [&known]).await?;
        let lazy = names.into_iter().zip(sizes);
        let lazy: Vec<_> = lazy
            .filter(|(name, _)| known.contains(name))
            .map(|items| Tuple { items })
            .collect();
        let lazy = set.part_of("", [lazy]).await?;
        let items = (states, starting, errors, lazy);
        Ok(json!(Tuple { items }))
    };
    store.hold("lock", read).await
}

/// The state of a server: its name is the first thing of `server`, and the server is the second.
async fn of_server(server: &Live<'_>) -> Step<Value> {
    let name: Value = server.value(0).await?;
    let Some(server) = server.item(1).await? else {
        return Ok(Value::Null);
    };
    let why = match server.child("_park_reason").await? {
        Some(why) => server.function("builtins:str", [why]).await?,
        None => Value::Null,
    };
    let count = match server.child("_registered_tool_names").await? {
        Some(names) => names.length().await?,
        None => 0,
    };
    let is_open = server.child("session").await?.is_some();
    let waits = server.child("_auth_park").await?.is_some();
    let items = (name, is_open, why, waits, count);
    Ok(json!(Tuple { items }))
}

/// The start screen of a chat with these settings.
pub(super) struct Screen<'a, 'b> {
    pub(super) authority: &'b Live<'a>,
    pub(super) policy: Option<Live<'a>>,
    pub(super) agent: Option<Live<'a>>,
    pub(super) folder: Value,
}

impl<'a> Screen<'a, '_> {
    /// Another key means another screen.
    async fn key(&self) -> Step<Live<'a>> {
        let authority = self.authority;
        let mut items = vec![json!(if is_true(&self.folder) {
            text(&self.folder)
        } else {
            String::new()
        })];
        items.push(match &self.policy {
            Some(policy) => of_policy(policy).await?,
            None => Value::Null,
        });
        items.push(match &self.agent {
            Some(agent) => of_agent(agent).await?,
            None => Value::Null,
        });
        let version = authority.other("tools.registry:registry._generation");
        items.push(version.field("").await?);
        let checks = "tools.registry:check_fn_cache_epoch";
        items.push(authority.function(checks, ()).await?);
        let profile: Option<Value> = authority.known_field("profile_id").await?;
        items.push(of_settings(authority, &profile.unwrap_or_default()).await?);
        let task: Value = authority
            .function("os:environ.get", ["HERMES_KANBAN_TASK"])
            .await?;
        items.push(is_true(&task).into());
        items.push(of_servers(&authority.other("sys:modules")).await?);
        let tuple = authority.other("builtins:tuple");
        tuple.part_of("", [items]).await
    }

    async fn seconds(&self) -> Step<f64> {
        let clock = "gateway.session_local_inventory:time.monotonic";
        self.authority.function(clock, ()).await
    }

    /// The kept screens and the screens that are not ready yet.
    async fn all(&self) -> Step<(Live<'a>, Live<'a>)> {
        let make = async |field: &str, class: &str| {
            if let Some(known) = self.authority.child(field).await? {
                return Ok(known);
            }
            let made = self.authority.other(class).part_of("", ()).await?;
            self.authority.set(field, &made).await?;
            Step::Ok(made)
        };
        let kept = make("_inventory_cache", "collections:OrderedDict").await?;
        let open = make("_inventory_inflight", "builtins:dict").await?;
        Ok((kept, open))
    }

    async fn copy(&self, screen: impl serde::Serialize) -> Step<Live<'a>> {
        let copy = self.authority.other("copy:deepcopy");
        copy.part_of("", [screen]).await
    }

    /// A screen that is not older than these seconds, or a new one. `true` is a kept one. With `is_quick`, an old one
    /// is good too, and the new one comes for the next client.
    pub(super) async fn get(&self, seconds: f64, is_quick: bool) -> Step<(Live<'a>, bool)> {
        let authority = self.authority;
        let (kept, open) = self.all().await?;
        let key = self.key().await?;
        let now = self.seconds().await?;
        let old = kept.make("get", [&key]).await?;
        if let Some(old) = &old
            && now - old.value::<f64>(0).await? < seconds
        {
            kept.call::<Value>("move_to_end", [&key]).await?;
            return Ok((self.copy(old.item(1).await?).await?, true));
        }
        let task = match open.later("get", [&key]).await? {
            Some(task) if self.is_good(&task).await? => task,
            task => {
                if task.is_some() {
                    open.later("pop", (&key, Value::Null)).await?;
                }
                let modules = authority.other("sys:modules");
                let is_loaded: bool = modules.call("__contains__", ["tools.schemas"]).await?;
                let known = json!({
                    "authority": authority, "policy": self.policy, "agent": self.agent, "cwd": self.folder,
                    "key": key, "is_loaded": is_loaded,
                });
                let build = authority.callback(BUILD, known, &[]).await?;
                let build = match build {
                    Some(build) => build.later("", ()).await?,
                    None => None,
                };
                let task = start(authority, build).await?;
                let read = authority.other(READ_ERROR);
                task.call::<Value>("add_done_callback", [read]).await?;
                open.call::<Value>("__setitem__", (&key, &task)).await?;
                task
            }
        };
        if let (true, Some(old)) = (is_quick, &old) {
            return Ok((self.copy(old.item(1).await?).await?, true));
        }
        // The other clients wait for the same task, so the end of this one must not stop it.
        let shield = authority.other("asyncio:shield");
        let made = shield.part_of("", [task]).await?;
        Ok((self.copy(made).await?, false))
    }

    /// Whether the task still works, in this event loop.
    async fn is_good(&self, task: &Live<'_>) -> Step<bool> {
        let events = self.authority.other("asyncio:get_running_loop");
        let events = events.part_of("", ()).await?;
        let of_task = task.part_of("get_loop", ()).await?;
        Ok(of_task.same(&events).await? && !is_true(&task.call("done", ()).await?))
    }

    /// Makes the screen in another thread and keeps it. The first screen loads the tools, and that changes the key.
    async fn make(&self, is_loaded: bool) -> Step<Value> {
        let authority = self.authority;
        let (kept, open) = self.all().await?;
        let key = authority.given("key");
        let build = async {
            let args = (
                authority.other(ALL),
                authority,
                &self.policy,
                &self.agent,
                &self.folder,
            );
            let made = authority.other("asyncio:to_thread");
            let made = made.part_of("", args).await?;
            let new_key = self.key().await?;
            let is_same = authority.function("operator:eq", (&new_key, &key));
            if !is_loaded || is_true(&is_same.await?) {
                let items = (self.seconds().await?, self.copy(&made).await?);
                let entry = Tuple { items };
                kept.call::<Value>("__setitem__", (&new_key, entry)).await?;
                kept.call::<Value>("move_to_end", [&new_key]).await?;
                while kept.length().await? > MOST {
                    let first = json!({"last": false});
                    kept.call_named::<Value>("popitem", (), first).await?;
                }
            }
            Ok(json!(made))
        };
        let made = build.await;
        let task = authority
            .other("asyncio:current_task")
            .later("", ())
            .await?;
        if let (Some(task), Some(of_key)) = (task, open.later("get", [&key]).await?)
            && task.same(&of_key).await?
        {
            open.later("pop", (&key, Value::Null)).await?;
        }
        made
    }
}
