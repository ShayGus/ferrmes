//! The agent of a turn: the one that the gateway kept from the last turn of the chat, or a new one. The kept agent is
//! better, because the service of the model still knows the start of the chat.

use serde_json::{Map, Value, json};

use super::{NONE, Step, fields, made};
use crate::gateway::{
    commands::step::{except, is_a},
    python::{first_letters, is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Tuple, members},
    },
    turn::tools::inside,
};

const PENDING: &str = "gateway.run:_AGENT_PENDING_SENTINEL";
const LOCKED: &str = "gateway.session_execution:api_runtime_locked";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_execution:_refresh_local_compaction",
        |call| async { shorten_as_today(&Live::argument(call, "agent")).await }
    ),
    flow!(
        "gateway.session_execution:GatewaySessionAgentMixin._skip_context_files",
        |call, platform_key: Value| async {
            let turn = Live::argument(call, "self");
            let known = (
                turn.part("_runner").await?,
                turn.child("_ctx.source").await?,
            );
            let policy = turn
                .other("gateway.session_policy:policy_for_source")
                .make("", known)
                .await?;
            if let Some(policy) = policy {
                return policy.field::<Value>("ignore_rules").await;
            }
            let part: Value = turn.call("_ctx.user_config.get", ["gateway"]).await?;
            // The setup writes a list of names here.
            let app = part
                .get("platforms")
                .and_then(|apps| apps.get(platform_key.as_str()?));
            Ok(json!(
                app.and_then(|app| app.get("skip_context_files"))
                    .is_some_and(is_true)
            ))
        }
    ),
    flow!(
        "gateway.session_execution:GatewaySessionAgentMixin._cached_sid_is_dead",
        |call| async {
            let turn = Live::argument(call, "self");
            let known = kept(&turn).await?;
            let old = match &known {
                Some((lock, agents)) => {
                    let key = turn.field::<Value>("_ctx.session_key").await?;
                    let entry = lock.hold("", agents.make("get", [key])).await?;
                    match entry {
                        Some(entry) if entry.is_true().await? && entry.length().await? > 3 => {
                            entry.value(3).await?
                        }
                        _ => Value::Null,
                    }
                }
                None => Value::Null,
            };
            let (key, id): (Value, Value) =
                fields(&turn, &["_ctx.session_key", "_ctx.session_id"]).await?;
            let mut is_dead = json!(false);
            if !old.is_null() && !id.is_null() && old != id {
                // The row of the old conversation is in the database of the profile of this chat.
                let check = turn
                    .part("_runner.session_store._is_session_ended_in_db")
                    .await;
                let done = match check {
                    Ok(check) => {
                        check
                            .call_named("", [&old], json!({"session_key": key}))
                            .await
                    }
                    Err(error) => Err(error),
                };
                is_dead = except(done)?.unwrap_or(is_dead);
            }
            Ok(Tuple {
                items: (old, is_dead),
            })
        }
    ),
    flow!(
        "gateway.session_execution:GatewaySessionAgentMixin._current_message_count",
        |call| async {
            let turn = Live::argument(call, "self");
            let store = turn.child("_runner.persistence").await?;
            let id: Value = turn.field("_ctx.session_id").await?;
            let Some(store) = store.filter(|_| is_true(&id)) else {
                return Ok(Value::Null);
            };
            let count = async {
                match store.make("sessions.get", [id]).await? {
                    Some(row) if row.is_true().await? => row.field("message_count").await,
                    _ => Ok(Value::Null),
                }
            };
            Ok(except(count.await)?.unwrap_or_default())
        }
    ),
    flow!(
        "gateway.session_execution:GatewaySessionAgentMixin._pop_cached_agent_for_eviction",
        |call| async {
            let turn = Live::argument(call, "self");
            let key: Value = turn.field("_ctx.session_key").await?;
            let Some(entry) = turn
                .make("_runner._agent_cache.pop", (key, Value::Null))
                .await?
            else {
                return Ok(None);
            };
            let is_entry = made(
                "builtins:isinstance",
                &(&entry, turn.other("builtins:tuple")),
            );
            if !turn.function::<bool>("builtins:bool", [is_entry]).await?
                || !entry.is_true().await?
            {
                return Ok(None);
            }
            let Some(agent) = entry.make("__getitem__", [0]).await? else {
                return Ok(None);
            };
            // An agent that is still in the making has only a mark here.
            let is_agent = agent.is_true().await? && !agent.same(&turn.other(PENDING)).await?;
            Ok(is_agent.then_some(agent))
        }
    ),
    flow!(
        "gateway.session_execution:GatewaySessionAgentMixin._lookup_cached_agent",
        |call, dead: Value, peek_sid: Value, msg_count: Value| async {
            let turn = Live::argument(call, "self");
            let found = turn.part_of("_CachedAgentLookup", NONE).await?;
            if let Some((lock, agents)) = kept(&turn).await? {
                let look = Look {
                    turn: &turn,
                    agents: &agents,
                    dead: is_true(&dead),
                    peek: peek_sid,
                    count: msg_count,
                };
                lock.hold("", look.run(&found)).await?;
            }
            Ok(found)
        }
    ),
    flow!(
        "gateway.session_execution:GatewaySessionAgentMixin._release_evicted_agent",
        |call| async {
            let turn = Live::argument(call, "self");
            let key: Value = turn.field("_ctx.session_key").await?;
            let name = format!("agent-xproc-evict-{}", first_letters(&str_of(&key), 24));
            let end = turn.part("_runner._release_evicted_agent_soft").await?;
            let agent = made("builtins:tuple", &[[turn.given("agent")]]);
            let named = json!({"inline_fallback": true, "session_key": key});
            turn.call_named::<Value>("_runner._spawn_release_thread", (end, agent, name), named)
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_execution:GatewaySessionAgentMixin._build_fresh_agent",
        |call, platform_key: Value, combined_ephemeral: Value, skip_context_files: Value| async {
            let turn = Live::argument(call, "self");
            build(&turn, platform_key, &combined_ephemeral, skip_context_files).await
        }
    ),
    flow!(
        "gateway.session_execution:GatewaySessionAgentMixin._resolve_turn_agent",
        |call, platform_key: Value, combined_ephemeral: Value| async {
            let turn = Live::argument(call, "self");
            resolve(&turn, platform_key, combined_ephemeral).await
        }
    ),
];

/// A chat of the `hermes` command keeps its settings from its start. But how a long chat is made shorter follows the
/// settings of today, also for an agent from an earlier turn.
async fn shorten_as_today(agent: &Live<'_>) -> Step<()> {
    let Some(policy) = agent
        .other("gateway.session_execution:active_policy")
        .make("", NONE)
        .await?
    else {
        return Ok(());
    };
    let (is_bare, source): (Value, Value) =
        fields(&policy, &["ignore_user_config", "source"]).await?;
    if is_true(&is_bare) || !["cli", "tui", "gui"].contains(&source.as_str().unwrap_or_default()) {
        return Ok(());
    }
    // The turn can still move to a second model, or back from one.
    if agent.field::<Value>("api_mode").await? != "codex_responses"
        && !agent.is_on("_fallback_activated").await?
        && !agent.is_on("_fallback_chain").await?
    {
        return Ok(());
    }
    let read = async {
        let load = agent.other("gateway.session_execution:load_user_config_effective");
        let config = load
            .part_of_named("", NONE, json!({"fail_closed": true}))
            .await?;
        config.make("get", ("compression", json!({}))).await
    };
    let section = match read.await {
        Err(error) => {
            let classes = [
                "builtins:OSError",
                "builtins:ValueError",
                "builtins:TypeError",
                "ruamel.yaml.error:YAMLError",
            ];
            if error.is_cancel() || !is_a(agent, &error, &classes).await? {
                return Err(error);
            }
            tracing::debug!("Unreadable compression settings; keeping the last known policy");
            return Ok(());
        }
        Ok(section) => section,
    };
    let Some(section) = section else {
        return Ok(());
    };
    let class = agent.other("builtins:dict");
    if agent
        .function::<bool>("builtins:isinstance", (&section, class))
        .await?
    {
        let apply = "gateway.session_execution:apply_live_compaction_settings";
        agent.function::<Value>(apply, (agent, section)).await?;
    }
    Ok(())
}

/// The lock and the list of the kept agents, from the arguments. A test can have none.
async fn kept<'a>(turn: &Live<'a>) -> Step<Option<(Live<'a>, Live<'a>)>> {
    let (Some(lock), Some(agents)) = (
        turn.given_or_none("cache_lock"),
        turn.given_or_none("cache"),
    ) else {
        return Ok(None);
    };
    Ok(lock.is_true().await?.then_some((lock, agents)))
}

/// Looks for the agent of the last turn. It is good only when nobody else wrote into the conversation since then.
struct Look<'a, 'b> {
    turn: &'b Live<'a>,
    agents: &'b Live<'a>,
    /// The conversation of the kept agent ended.
    dead: bool,
    /// The conversation that `dead` is about.
    peek: Value,
    count: Value,
}

impl Look<'_, '_> {
    async fn run(self, found: &Live<'_>) -> Step<()> {
        let turn = self.turn;
        let (key, id): (Value, Value) =
            fields(turn, &["_ctx.session_key", "_ctx.session_id"]).await?;
        let Some(entry) = self.agents.make("get", [&key]).await? else {
            return Ok(());
        };
        if !entry.is_true().await? {
            return Ok(());
        }
        let remove = async || {
            let old = turn.make("_pop_cached_agent_for_eviction", NONE).await?;
            found.set("evicted", old).await
        };
        let is_same = made(
            "operator:ne",
            &(entry.part_of("__getitem__", [1]).await?, turn.given("sig")),
        );
        if turn.function("builtins:bool", [is_same]).await? {
            // The turn uses another model or key, so the kept agent goes away.
            return remove().await;
        }
        let length = entry.length().await?;
        let old_count = if length > 2 {
            entry.value(2).await?
        } else {
            Value::Null
        };
        let old_id = if length > 3 {
            entry.value(3).await?
        } else {
            Value::Null
        };
        // The numbers of two conversations say nothing about each other.
        let is_other = !old_id.is_null() && !id.is_null() && old_id != id;
        let (chat, old) = (str_of(&key), str_of(&old_id));
        if is_other && self.dead && old_id == self.peek {
            tracing::info!(
                "Agent cache invalidated for session {chat}: cached agent's session_id {old} is ended in state.db \
                 (stale self-heal artifact, #54878 x #54947) — discarding instead of reusing across the routing recovery"
            );
            return remove().await;
        }
        if !is_other && !old_count.is_null() && !self.count.is_null() && self.count != old_count {
            let (before, now) = (str_of(&old_count), str_of(&self.count));
            tracing::info!(
                "Agent cache invalidated for session {chat}: message_count changed ({before} -> {now}), possible \
                 cross-process write"
            );
            return remove().await;
        }
        let agent = entry.part_of("__getitem__", [0]).await?;
        found.set("agent", &agent).await?;
        if self.agents.child("move_to_end").await?.is_some()
            && let Err(error) = self.agents.call::<Value>("move_to_end", [&key]).await
            && !error.is("builtins:KeyError")
        {
            return Err(error);
        }
        let depth: Value = turn.field("_ctx._interrupt_depth").await?;
        turn.call::<Value>("_runner._init_cached_agent_for_turn", (&agent, depth))
            .await?;
        // The settings can have changed since the last turn.
        agent
            .set("max_iterations", turn.given("max_iterations"))
            .await?;
        tracing::debug!("Reusing cached agent for session {chat}");
        found.set("reused", true).await
    }
}

/// The names for the agent, and the names in the settings.
const SERVICES: [(&str, &str); 6] = [
    ("providers_allowed", "only"),
    ("providers_ignored", "ignore"),
    ("providers_order", "order"),
    ("provider_sort", "sort"),
    ("provider_require_parameters", "require_parameters"),
    ("provider_data_collection", "data_collection"),
];
const PERSON: [&str; 7] = [
    "user_id",
    "user_id_alt",
    "user_name",
    "chat_id",
    "chat_name",
    "chat_type",
    "thread_id",
];

async fn build<'a>(
    turn: &Live<'a>,
    app: Value,
    prompt: &Value,
    skip_files: Value,
) -> Step<Live<'a>> {
    let runner = turn.part("_runner").await?;
    let source = turn.part("_ctx.source").await?;
    let policy = turn
        .other("gateway.session_policy:policy_for_source")
        .make("", (&runner, &source))
        .await?;
    let policy = match policy {
        Some(policy) if policy.is_true().await? => Some(policy),
        _ => None,
    };
    let route = turn.given("turn_route");
    let or_nothing = |value: Value| if is_true(&value) { value } else { Value::Null };
    let map = async |value: Value| {
        turn.function::<Map<String, Value>>("builtins:dict", [value])
            .await
    };
    let mut named = map(route.call("__getitem__", ["runtime"]).await?).await?;
    let config: Value = turn.field("_ctx.user_config").await?;
    named.extend(map(made("gateway.run:_checkpoint_agent_kwargs", &[config])).await?);
    let start: Value = match &policy {
        Some(policy) => {
            let owner = made("gateway.session_authorities:active_authority", &[&runner]);
            let chat: Value = source.field("chat_id").await?;
            turn.function(
                "gateway.session_worker_construct:session_prefill",
                (owner, policy, chat),
            )
            .await?
        }
        None => runner.field("_prefill_messages").await?,
    };
    let of_policy = async |name: &str| match &policy {
        Some(policy) => policy.field::<Value>(name).await,
        None => Ok(Value::Null),
    };
    let ignores = is_true(&of_policy("ignore_rules").await?);
    let locked: Value = turn.function(LOCKED, NONE).await?;
    let second = if locked.is_null() {
        runner.call("_refresh_fallback_model", NONE).await?
    } else {
        Value::Null
    };
    let parts: [(&str, Value); 21] = [
        ("model", route.call("__getitem__", ["model"]).await?),
        ("max_iterations", json!(turn.given("max_iterations"))),
        ("quiet_mode", json!(!is_true(&of_policy("verbose").await?))),
        ("verbose_logging", json!(false)),
        (
            "enabled_toolsets",
            turn.field("_ctx.enabled_toolsets").await?,
        ),
        (
            "disabled_toolsets",
            turn.field("_ctx.disabled_toolsets").await?,
        ),
        ("ephemeral_system_prompt", or_nothing(prompt.clone())),
        ("prefill_messages", or_nothing(start)),
        (
            "reasoning_config",
            json!(turn.given_or_none("reasoning_config")),
        ),
        ("service_tier", route.call("get", ["service_tier"]).await?),
        (
            "request_overrides",
            route.call("get", ["request_overrides"]).await?,
        ),
        ("session_id", turn.field("_ctx.session_id").await?),
        ("platform", app),
        ("gateway_session_key", turn.field("_ctx.session_key").await?),
        ("persistence", json!(runner.child("persistence").await?)),
        ("fallback_model", second),
        ("skip_context_files", skip_files),
        // The character of the agent is one small file, and it stays.
        ("load_soul_identity", json!(!ignores)),
        ("skip_memory", json!(ignores)),
        (
            "pass_session_id",
            json!(is_true(&of_policy("pass_session_id").await?)),
        ),
        ("run_budget_seconds", of_policy("run_budget_seconds").await?),
    ];
    named.extend(parts.map(|(name, value)| (name.to_owned(), value)));
    named.extend(services(&turn.given("pr")).await?);
    let person: Vec<Value> = fields(&source, &PERSON).await?;
    named.extend(PERSON.into_iter().map(str::to_owned).zip(person));
    let agent = turn
        .part_of_named("_ctx.AIAgent", NONE, Value::Object(named))
        .await?;
    if let Some(policy) = &policy {
        give_key(turn, &runner, policy, &agent).await?;
    }
    Ok(agent)
}

/// The services that the person allows for a model.
async fn services(chosen: &Live<'_>) -> Step<Map<String, Value>> {
    let mut named = Map::new();
    for (name, key) in SERVICES {
        let missing = if key == "require_parameters" {
            json!(false)
        } else {
            Value::Null
        };
        named.insert(name.to_owned(), chosen.call("get", (key, missing)).await?);
    }
    Ok(named)
}

/// The key that the client gave at the start of the chat.
async fn give_key(
    turn: &Live<'_>,
    runner: &Live<'_>,
    policy: &Live<'_>,
    agent: &Live<'_>,
) -> Step<()> {
    if policy.field::<Value>("credential_ref").await?.is_null() {
        return Ok(());
    }
    let owner = made("gateway.session_authorities:active_authority", &[runner]);
    let find = "gateway.session_policy:launch_key";
    match turn.function::<Value>(find, (owner, policy)).await {
        Ok(key) => agent.set("_launch_api_key", key).await,
        // After a restart, the gateway does not have the key any more. Then the turn uses another one.
        Err(error) if is_a(turn, &error, &["persistence.core.errors:AuthorityRefusal"]).await? => {
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// The agent for this turn, and whether it is the one of the last turn.
async fn resolve(turn: &Live<'_>, app: Value, prompt: Value) -> Step<Value> {
    let runner = turn.part("_runner").await?;
    let skip: Value = turn.call("_skip_context_files", [&app]).await?;
    let device = turn
        .other("gateway.session_execution:turn_device")
        .make("", [turn])
        .await?;
    let sign = signature(turn, &runner, device.as_ref(), &prompt, &skip).await?;
    let (lock, agents) = (
        runner.child("_agent_cache_lock").await?,
        runner.child("_agent_cache").await?,
    );
    let peek: Value = turn.call("_cached_sid_is_dead", (&lock, &agents)).await?;
    let peek = members(&peek).cloned().unwrap_or_default();
    let [old, is_dead] = peek.as_slice() else {
        return Err(HermesError::new(
            "builtins:ValueError",
            "not enough values to unpack",
        ));
    };
    let count: Value = turn.call("_current_message_count", NONE).await?;
    let steps = turn.given("max_iterations");
    let known = (&sign, &lock, &agents, &steps, old, is_dead, &count);
    let found = turn.part_of("_lookup_cached_agent", known).await?;
    let key: Value = turn.field("_ctx.session_key").await?;
    let locked: Value = turn.function(LOCKED, NONE).await?;
    let agent = match found.child("agent").await? {
        Some(agent) if locked_out(&found, &agent, !locked.is_null()).await? => {
            if let (Some(lock), Some(agents)) = (&lock, &agents) {
                let remove = agents.call::<Value>("pop", (&key, Value::Null));
                lock.hold("", remove).await?;
            }
            None
        }
        agent => agent,
    };
    if let Some(agent) = &agent
        && found.is_on("reused").await?
    {
        // The settings for the second model can be new. To read them must not hold the lock.
        let second = if locked.is_null() {
            runner.call("_refresh_fallback_model", NONE).await?
        } else {
            Value::Null
        };
        let apply = "_runner._apply_fallback_chain_to_agent";
        turn.call::<Value>(apply, (agent, second)).await?;
        let shorten = "gateway.session_execution:_refresh_local_compaction";
        turn.function::<Value>(shorten, [agent]).await?;
    }
    let old = found.child("evicted").await?;
    turn.set("_displaced_agent", &old).await?;
    if let Some(old) = old {
        turn.call::<Value>("_release_evicted_agent", [old]).await?;
    }
    let agent = if let Some(agent) = agent {
        agent
    } else {
        let agent = make(turn, device.as_ref(), app, prompt, skip).await?;
        if let (Some(lock), Some(agents)) = (&lock, &agents)
            && lock.is_true().await?
        {
            let id: Value = turn.field("_ctx.session_id").await?;
            let entry = Tuple {
                items: (&agent, &sign, count, id),
            };
            let work = async {
                agents.call::<Value>("__setitem__", (&key, entry)).await?;
                runner.call::<Value>("_enforce_agent_cache_cap", NONE).await
            };
            lock.hold("", work).await?;
        }
        let (chat, sign) = (str_of(&key), str_of(&sign.field::<Value>("").await?));
        tracing::debug!("Created new agent for session {chat} (sig={sign})");
        agent
    };
    // The chat itself, because a copy of it does not know the profile that its bot belongs to.
    let known = ["_ctx.source", "_ctx.user_config"].map(|field| inside(turn, field));
    let quiet: Value = runner.call("_idle_compact_after_for_source", known).await?;
    agent
        .set("compression_idle_compact_after_seconds", quiet)
        .await?;
    let is_reused: Value = found.field("reused").await?;
    Ok(json!(Tuple {
        items: (agent, is_reused)
    }))
}

/// A kept agent that moved to its second model is not good when this turn must have the first one.
async fn locked_out(found: &Live<'_>, agent: &Live<'_>, is_locked: bool) -> Step<bool> {
    if !is_locked || !found.is_on("reused").await? || !agent.is_on("_fallback_activated").await? {
        return Ok(false);
    }
    let change = json!({"evicted": agent, "reused": false});
    found.call::<Value>("__dict__.update", [change]).await?;
    Ok(true)
}

/// What must be the same so that a kept agent is still good.
async fn signature<'a>(
    turn: &Live<'a>,
    runner: &Live<'a>,
    device: Option<&Live<'a>>,
    prompt: &Value,
    skip: &Value,
) -> Step<Live<'a>> {
    let config: Value = turn.field("_ctx.user_config").await?;
    let mut parts = json!(
        runner
            .part_of("_extract_cache_busting_config", [config])
            .await?
    );
    if let Some(device) = device
        && device.is_true().await?
    {
        // Its tools are in the agent, so another computer of the person needs a new agent.
        let known: Map<String, Value> = turn.function("builtins:dict", [parts]).await?;
        let mut known = known;
        let sum = made("gateway.session_execution:device_fingerprint", &[device]);
        known.insert("user_device.fingerprint".to_owned(), sum);
        parts = json!(known);
    }
    let of_person = async |field: &str| {
        let path = format!("_ctx.source.{field}");
        turn.known_field::<Value>(&path).await
    };
    let named = json!({
        "cache_keys": parts,
        "user_id": of_person("user_id").await?,
        "user_id_alt": of_person("user_id_alt").await?,
        "skip_context_files": skip,
    });
    let route = turn.given("turn_route");
    let known = (
        route.part_of("__getitem__", ["model"]).await?,
        route.part_of("__getitem__", ["runtime"]).await?,
        turn.field::<Value>("_ctx.enabled_toolsets").await?,
        prompt,
    );
    runner
        .part_of_named("_agent_config_signature", known, named)
        .await
}

/// Makes a new agent. The first list of its tools reads how the helpers of this chat work, and it keeps that.
async fn make<'a>(
    turn: &Live<'a>,
    device: Option<&Live<'a>>,
    app: Value,
    prompt: Value,
    skip: Value,
) -> Step<Live<'a>> {
    let (config, interim): (Value, Value) = fields(
        turn,
        &[
            "_ctx.user_config",
            "_ctx.interim_assistant_messages_enabled",
        ],
    )
    .await?;
    let inline = turn.other("agent.subagents.config:gateway_delegation_inline");
    let inline: Value = inline
        .call_named("", (config, &app), json!({"interim_enabled": interim}))
        .await?;
    let given = ["turn_route", "max_iterations", "reasoning_config", "pr"]
        .map(|name| turn.given_or_none(name));
    let [route, steps, thinking, services] = &given;
    let build = turn.part_of(
        "_build_fresh_agent",
        (route, app, prompt, steps, thinking, services, skip),
    );
    let of_device = turn.other("gateway.session_execution:user_device_build_scope");
    let of_helpers = turn.other("agent.subagents.config:gateway_delegation_inline_scope");
    of_helpers
        .within("", [inline], of_device.within("", [device], build))
        .await
}
