//! Another model for a chat of this computer. A change that costs much more, or that sends the chat to another company,
//! asks the person first. The secrets of the provider go into the private storage of the chat, and not into its
//! settings.

mod provider;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    super::{
        discard::storage,
        loose::{Pairs, dict, text},
        step::{Explain, Step, is_a, new, read, read_each, refusal, wrong},
    },
    policy::{id_of, of_policy, secrets, settings},
};
use crate::gateway::{
    python::{json_dumps, sorted, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};
pub(super) use provider::pairs;
use provider::{Frozen, Path, env_name, freeze, put};

pub(super) const OF_PROVIDER: &[Rule] = provider::RULES;
pub(super) const RULES: &[Rule] = &[
    function!(REFUSE_LEVEL, |call| {
        let any = Live::name(
            &call,
            "hermes_cli.reasoning_persistent:persistent_rejection",
        );
        let route =
            ["effort", "provider", "model", "base_url", "api_mode"].map(|name| any.given(name));
        check_level(&any, json!(route), call.get("field")?).await
    }),
    function!(ROUTE, |call| {
        let authority = Live::argument(&call, "authority");
        let live = Live::argument(&call, "live");
        route_now(&authority, &live, &Live::argument(&call, "old")).await
    }),
    function!(
        "gateway.session_mutation_model:resolve_model_pick",
        |call| {
            let any = Live::name(&call, "hermes_cli.model_switch:switch_model");
            resolve(&any, call.get("kwargs")?)
                .await
                .map(|found| json!(found))
        }
    ),
    function!(CHANGE, |call| {
        let change = Change {
            authority: Live::argument(&call, "authority"),
            live: Live::argument(&call, "live"),
            prepared: call.get("prepared")?,
        };
        change.prepare(call.get("payload")?).await
    })
    .in_step(),
    function!(SWITCH, |call| {
        let authority = Live::argument(&call, "authority");
        let switch = async {
            let pick = authority.other("gateway.session_mutation_model:resolve_model_pick");
            let pick = pick.part_of_named("", (), call.get("kwargs").unwrap_or_default());
            let pick = pick.await?;
            let key = authority.other("gateway.session_mutation_model:_alias_credential");
            let key = key.part_of("", (&authority, &pick)).await?;
            let items = (pick, key);
            Step::Ok(json!(Tuple { items }))
        };
        switch.await
    }),
    function!("gateway.session_mutation_model:is_model_reset", |call| {
        let payload: Params = call.get("payload")?;
        is_reset(&Live::argument(&call, "payload"), &payload).await
    }),
    function!(DEFAULT, |call| {
        let default = of_profile(&Live::argument(&call, "authority")).await;
        default.map(|items| json!(Tuple { items }))
    }),
    function!(RESET, |call| {
        let authority = Live::argument(&call, "authority");
        let old = Live::argument(&call, "old");
        reset(&authority, &old, &Live::argument(&call, "current")).await
    }),
    function!(SAVED_TOKENS, |call| {
        let authority = Live::argument(&call, "authority");
        let current = Live::argument(&call, "current");
        saved_tokens(&authority, &call.get("snapshot")?, &current).await
    }),
    function!(GUARD, |call| {
        let guard = Guard {
            authority: Live::argument(&call, "authority"),
            live: Live::optional(&call, "live"),
            current: Live::argument(&call, "current"),
            pick: Live::argument(&call, "result"),
        };
        guard
            .ask(&call.get("payload")?, &call.get("snapshot")?)
            .await
    })
    .in_step(),
];

pub(super) type Params = Map<String, Value>;

pub(super) const REFUSE_LEVEL: &str = "gateway.session_mutation_model:refuse_persistent";
pub(super) const ROUTE: &str = "gateway.session_mutation_model:_current_route";
pub(super) const GUARD: &str = "gateway.session_mutation_model:_selection_guard_refusal";
const CHANGE: &str = "gateway.session_mutation_model:prepare_model";
const SWITCH: &str = "gateway.session_mutation_model:prepare_model.<locals>.switch";
const DEFAULT: &str = "gateway.session_mutation_model:configured_default";
const RESET: &str = "gateway.session_mutation_model:_reset_payload";
const SAVED_TOKENS: &str = "gateway.session_mutation_model:_persisted_selection_context";

/// Refuses the level `persistent` for a model that does not have it.
async fn check_level(any: &Live<'_>, route: Value, field: Value) -> Step<Value> {
    let why: Value = any.call("", route).await?;
    if why.is_null() {
        return Ok(Value::Null);
    }
    Err(refusal("invalid_params").at(field).explain(why))
}

/// The configuration and the route that the chat has now, both from one read of the profile. A route that does not
/// work gives only the name of its provider, so that the person can leave it.
async fn route_now(authority: &Live<'_>, live: &Live<'_>, old: &Live<'_>) -> Step<Value> {
    let find = async {
        let config = old.part_of("config", [authority]).await?;
        let block: Value = config.call("get", ["model"]).await?;
        let of_block = |name: &str| or_empty(&block[name]);
        let named = json!({
            "source": live.child("source").await?, "session_key": live.field::<Value>("route").await?,
            "fallback": false,
        });
        let find = authority.part("runner").await?;
        let find = find.call_named("_resolve_session_agent_runtime", (), named);
        let found: Step<Tuple<(Value, Value)>> = find.await;
        let route = match found {
            Ok(found) => {
                let (model, runtime) = found.items;
                let first =
                    |one: &Value, two: &Value| or_empty(if is_true(one) { one } else { two });
                [
                    first(&block["provider"], &runtime["provider"]),
                    or_empty(&model),
                    or_empty(&runtime["base_url"]),
                    or_empty(&runtime["api_key"]),
                    first(&runtime["api_mode"], &block["api_mode"]),
                ]
            }
            Err(error) => {
                // A server of this computer that does not run gives a `ValueError`.
                let expected = ["hermes_cli.auth:AuthError", "builtins:ValueError"];
                if !is_a(authority, &error, &expected).await? {
                    return Err(error);
                }
                tracing::debug!(
                    "session model switch: current route unresolvable ({}); switching from the configured provider \
                     instead",
                    error.text()
                );
                let model: Value = old.call("current_model", [authority]).await?;
                [
                    of_block("provider"),
                    or_empty(&model),
                    of_block("base_url"),
                    "".into(),
                    of_block("api_mode"),
                ]
            }
        };
        let route = new("gateway.session_mutation_model:_Route", route, json!({}));
        let items = (config, route);
        Ok(json!(Tuple { items }))
    };
    let scope = of_policy(authority, "profile_read_scope");
    scope.within("", (old, authority), find).await
}

/// `value or ''` of Python.
pub(super) fn or_empty(value: &Value) -> Value {
    if is_true(value) {
        value.clone()
    } else {
        "".into()
    }
}

/// Finds the provider and the address of the model. A login that ended is an error that the client can show.
async fn resolve<'a>(switch: &Live<'a>, wish: Params) -> Step<Live<'a>> {
    let provider = wish.get("explicit_provider").cloned();
    let pick = switch.part_of_named("", (), wish.into()).await?;
    let mut slug: Value = pick.field("target_provider").await?;
    if !is_true(&slug) {
        let provider = provider.unwrap_or_default();
        let name = new(
            "hermes_cli.providers:normalize_provider",
            [provider],
            json!({}),
        );
        slug = pick
            .function("hermes_cli.providers:overlay_profile_id", [name])
            .await?;
    }
    let is_good = is_true(&pick.field("success").await?);
    if is_true(&slug) {
        let ended = pick.other("hermes_cli.model_switch_providers:expired_oauth_pools");
        let ended = ended.part_of("", [&slug]).await?;
        if let Some(ended) = ended.make("get", [&slug]).await?
            && ended.is_true().await?
        {
            // A key of the route works without the login.
            let key = if is_good {
                pick.child("api_key")
                    .await?
                    .map_or(Value::Null, |key| json!(key))
            } else {
                "".into()
            };
            if is_true(&ended.call("blocks", [key]).await?) {
                let why: Value = ended.call("message", ()).await?;
                let refused = refusal("provider_reauth_required");
                return Err(refused.at(slug).explain(why));
            }
        }
    }
    if !is_good {
        let why: Value = pick.field("error_message").await?;
        return Err(refusal("model_resolution_failed").explain(why));
    }
    Ok(pick)
}

/// Whether the person wants the model of the profile again: `/model reset`.
async fn is_reset(any: &Live<'_>, payload: &Params) -> Step<bool> {
    let word: String = any
        .other("hermes_cli.model_switch:MODEL_SWITCH_RESET_TOKEN")
        .field("")
        .await?;
    let model = payload.get("model").map_or_else(String::new, text);
    if strip(&model).to_lowercase() != word {
        return Ok(false);
    }
    if payload
        .keys()
        .any(|name| name != "model" && name != "confirm")
    {
        let code = any.other("hermes_cli.model_switch:MODEL_SWITCH_ERR_RESET_WITH_FLAGS");
        let all = any.other("hermes_cli.model_switch:MODEL_SWITCH_ERROR_TEXT");
        let why: Value = all.call("__getitem__", [code]).await?;
        return Err(wrong("payload").explain(why));
    }
    Ok(true)
}

/// The model and the provider in the settings of the profile. `auto` is no provider.
async fn of_profile(authority: &Live<'_>) -> Step<[Value; 2]> {
    let profile = of_policy(authority, "profile_config");
    let profile = profile.part_of("", [authority]).await?;
    let block: Value = profile.call("get", ["model"]).await?;
    if !is_true(&block) {
        return Ok(["".into(), "".into()]);
    }
    let provider = or_empty(&block["provider"]);
    let provider = text(&provider);
    let is_auto = provider.to_lowercase() == "auto";
    let model = "gateway.run:_resolve_gateway_model";
    let model: Value = authority.function(model, [profile]).await?;
    let provider = if is_auto { String::new() } else { provider };
    Ok([model, provider.into()])
}

/// The pick for `/model reset`. The chat keeps its messages.
async fn reset(authority: &Live<'_>, old: &Live<'_>, current: &Live<'_>) -> Step<Value> {
    let say = async |key: &str, named: Value| {
        let say = authority.other("agent.i18n:t");
        say.call_named::<Value>("", [key], named).await
    };
    let is_alone = is_true(&old.field("ignore_user_config").await?);
    let [model, provider] = if is_alone {
        ["".into(), "".into()]
    } else {
        let default: Tuple<[Value; 2]> = authority.function(DEFAULT, [authority]).await?;
        default.items
    };
    if !is_true(&model) {
        let why = say("cli.model.reset_no_default", json!({})).await?;
        return Err(wrong("payload.model").explain(why));
    }
    let now: Tuple<(Value, Value)> = read(current, &["model", "provider"]).await?;
    if model == now.items.0 && (provider == "" || provider == now.items.1) {
        let note = say("cli.model.reset_none", json!({"model": model})).await?;
        return Ok(json!({"status": "noop", "model": model, "note": note}));
    }
    let mut pick = json!({"model": model});
    if is_true(&provider) {
        pick["provider"] = provider;
    }
    Ok(pick)
}

/// The change of the model of one chat.
struct Change<'a> {
    authority: Live<'a>,
    live: Live<'a>,
    prepared: Value,
}

/// What the person picked, and what the chat had before.
struct Picked<'a> {
    pick: Live<'a>,
    provider: Value,
    old: Live<'a>,
    /// The configuration of the chat now.
    config: Value,
    /// The configuration in which the gateway looked for the provider.
    all: Value,
    follows: bool,
    /// The key in a short name for a model: the variable, the path and the key itself.
    key: Tuple<(Value, Option<Path>, Value)>,
}

impl<'a> Change<'a> {
    async fn thread<T: serde::de::DeserializeOwned>(&self, work: Value) -> Step<T> {
        self.authority.function("asyncio:to_thread", work).await
    }

    async fn prepare(&self, mut payload: Params) -> Step<Value> {
        let authority = &self.authority;
        let old = settings(authority, &self.prepared).await?;
        let found = authority.other(ROUTE);
        let found = found.part_of("", (authority, &self.live, &old)).await?;
        let config: Value = found.value(0).await?;
        let Some(current) = found.item(1).await? else {
            return Err(HermesError::new("builtins:TypeError", "there is no route"));
        };
        let is_reset = is_reset(authority, &payload).await?;
        if is_reset {
            let args = json!([authority.other(RESET), authority, old, current]);
            payload = self.thread(args).await?;
            if payload.contains_key("status") {
                return Ok(payload.into());
            }
        }
        let follows = is_true(&old.field("follows_profile").await?);
        let all: Value = if follows {
            config.clone()
        } else {
            let find =
                authority.other("gateway.session_mutation_model:_provider_resolution_config");
            let is_alone: Value = old.field("ignore_user_config").await?;
            self.thread(json!([find, authority, config, is_alone]))
                .await?
        };
        let (pick, key) = self.find(&payload, &current, &all).await?;
        if let Some(level) = payload.get("reasoning") {
            let route: Tuple<Vec<Value>> = read(
                &pick,
                &["target_provider", "new_model", "base_url", "api_mode"],
            )
            .await?;
            let mut args = vec![level.clone()];
            args.extend(route.items);
            args.push("payload.reasoning".into());
            authority.function::<Value>(REFUSE_LEVEL, args).await?;
        }
        if !is_reset {
            let snapshot = &self.prepared["snapshot"];
            let args = (authority, &self.live, &payload, snapshot, &current, &pick);
            let guard = authority.other(GUARD);
            if let Some(refused) = guard.make("", args).await? {
                return Ok(json!(refused));
            }
        }
        let picked = Picked {
            provider: pick.field("target_provider").await?,
            key: key.field("").await?,
            pick,
            old,
            config,
            all,
            follows,
        };
        self.with(picked, payload.get("reasoning")).await
    }

    /// Finds the provider of the model in another thread, because it can ask the network.
    async fn find(
        &self,
        payload: &Params,
        current: &Live<'a>,
        all: &Value,
    ) -> Step<(Live<'a>, Live<'a>)> {
        let authority = &self.authority;
        let provider = payload.get("provider").cloned();
        let custom = "hermes_cli.config:get_compatible_custom_providers";
        let wish = json!({
            "raw_input": payload.get("model"), "current_provider": current.field::<Value>("provider").await?,
            "current_model": current.field::<Value>("model").await?,
            "current_base_url": current.field::<Value>("base_url").await?, "current_api_key": current.child("api_key").await?,
            "explicit_provider": provider.unwrap_or_else(|| "".into()), "is_global": false,
            "user_providers": all["providers"], "custom_providers": new(custom, [all], json!({})),
        });
        let known = json!({"authority": authority, "kwargs": wish});
        let switch = authority.callback(SWITCH, known, &[]).await?;
        let thread = authority.other("asyncio:to_thread");
        let found = thread.part_of("", [switch]).await?;
        match (found.item(0).await?, found.item(1).await?) {
            (Some(pick), Some(key)) => Ok((pick, key)),
            _ => Err(HermesError::new("builtins:TypeError", "there is no model")),
        }
    }

    /// The prepared change with the new model in the settings of the chat.
    async fn with(&self, picked: Picked<'a>, level: Option<&Value>) -> Step<Value> {
        let authority = &self.authority;
        let mut config: Params = picked.old.call("config", ()).await?;
        let frozen = if picked.follows {
            picked.follow(&mut config).await?;
            Frozen::default()
        } else {
            freeze(authority, &picked.all, &mut config, &picked.provider).await?
        };
        // It can read the list of the models from the disk.
        let select = authority.other("hermes_cli.model_switch:apply_model_selection");
        let block: Value = self
            .thread(json!([select, config.get("model"), picked.pick]))
            .await?;
        config.insert("model".to_owned(), block);
        if let Some(level) = level {
            let object = authority
                .other("builtins:dict")
                .part_of("", [&config])
                .await?;
            let pin = of_policy(authority, "pin_reasoning_effort");
            let named = json!({"session": true});
            pin.call_named::<Value>("", (&object, level), named).await?;
            config = object.field("").await?;
        }
        if picked.follows {
            // The pick ends when the person changes the model of the profile.
            let store = storage(authority).await?;
            let file = store
                .part_of("scope.profile_dir.joinpath", ["config.yaml"])
                .await?;
            let load = authority.other("gateway.run:_load_gateway_config");
            let profile: Value = self.thread(json!([load, file])).await?;
            let profile = new(
                "gateway.session_policy:present_sections",
                [profile],
                json!({}),
            );
            let target = new(
                "gateway.session_policy:profile_target",
                [profile],
                json!({}),
            );
            let target: Value = authority.function("builtins:list", [target]).await?;
            config["model"]["selection_profile"] = target;
        }
        let (env, source, _) = &picked.key.items;
        let env = if is_true(env) {
            env.clone()
        } else {
            env_name(&picked.all, &picked.provider)
        };
        let block = &mut config["model"];
        if is_true(&env) {
            block["key_env"] = env;
        }
        if let Some(source) = source {
            block["api_key"] = Value::Null;
            block["api_key_from"] = json!(source.items);
        } else if block.get("api_key").is_none()
            && let Some(block) = block.as_object_mut()
        {
            block.shift_remove("api_key_from");
        }
        self.bind(&picked, &config, frozen).await
    }

    /// Puts the settings and the secrets into the prepared change.
    async fn bind(&self, picked: &Picked<'a>, config: &Params, frozen: Frozen) -> Step<Value> {
        let authority = &self.authority;
        let (_, source, own_key) = &picked.key.items;
        let kept = secrets(authority, &picked.old).await?;
        let kept: Pairs<Path, Value> = kept.field("").await?;
        let block = &config["model"];
        let mut secrets = Vec::new();
        for (path, value) in kept.into_vec() {
            let path = frozen.moved(path);
            if !frozen.is_gone(&path) {
                put(&mut secrets, path, value);
            }
        }
        for (path, value) in frozen.secrets {
            put(&mut secrets, path, value);
        }
        // A secret of a field that went away must not come back.
        secrets.retain(|(path, _)| {
            let is_of_model = path.items.len() == 2 && path.items[0] == "model";
            !is_of_model
                || path.items[1]
                    .as_str()
                    .is_some_and(|name| block.get(name).is_some())
        });
        if let Some(source) = source {
            let of_model = [json!("model"), json!("api_key")];
            secrets.retain(|(path, _)| path.items != of_model);
            put(&mut secrets, source.clone(), own_key.clone());
        }
        let text = new("json:dumps", [config], json!({}));
        let model: Value = picked.pick.field("new_model").await?;
        let fields = json!({"model": model, "config_json": text});
        let replace = "gateway.session_mutation_model:replace";
        let mut policy = new(replace, [&picked.old], fields);
        // The key of `--api-key` is for one address. It must not go to another one.
        let key = of_policy(authority, "route_launch_key");
        let mut key = key
            .make("", (authority, &picked.old, &picked.config))
            .await?;
        let is_same = match &key {
            Some(_) => {
                let holds = "gateway.session_policy:bound_route_holds";
                let args = (
                    &picked.config["model"],
                    &picked.config,
                    block,
                    &picked.config,
                );
                is_true(&authority.function(holds, args).await?)
            }
            None => false,
        };
        if !is_same {
            key = None;
            policy = new(replace, [policy], json!({"credential_ref": null}));
        }
        let secrets: Vec<_> = secrets
            .iter()
            .map(|(path, value)| json!([path, value]))
            .collect();
        let secrets = new("builtins:dict", [secrets], json!({}));
        let args = (authority, id_of(&self.prepared), policy, key);
        let policy = of_policy(authority, "bind_launch_key");
        let named = json!({"config_secrets": secrets});
        let policy = policy.part_of_named("", args, named).await?;
        let policy = new("dataclasses:asdict", [policy], json!({}));
        let prepared = [authority.given("prepared")];
        Ok(new("builtins:dict", prepared, json!({"policy": policy})))
    }
}

impl Picked<'_> {
    /// Takes the route that the profile has now. The key of an older pick stays only while the route is the same.
    async fn follow(&self, config: &mut Params) -> Step<()> {
        let now = dict(&self.config["model"]).cloned().unwrap_or_default();
        let holds = "gateway.session_policy:bound_route_holds";
        let args = (config.get("model"), &*config, &now, &self.config);
        let holds = is_true(&self.old.function(holds, args).await?);
        let names = self
            .old
            .other("gateway.session_mutation_model:ROUTE_BOUND_KEYS");
        let names: Tuple<Vec<String>> = names.field("").await?;
        let is_key = |name: &str| ["api_key", "api", "api_key_from"].contains(&name);
        let of_route: Vec<_> = names
            .items
            .into_iter()
            .filter(|name| !holds || !is_key(name))
            .collect();
        let mut block = config
            .get("model")
            .and_then(dict)
            .cloned()
            .unwrap_or_default();
        block.retain(|name, _| !of_route.contains(name));
        for name in of_route.iter().filter(|name| !is_key(name)) {
            // The secrets of the profile stay in the profile.
            if let Some(value) = now.get(name) {
                block.insert(name.clone(), value.clone());
            }
        }
        config.insert("model".to_owned(), block.into());
        Ok(())
    }
}

// ---- The question before an expensive change ----

/// How many tokens the chat has, from the last answer that it saved.
async fn saved_tokens(authority: &Live<'_>, snapshot: &Value, current: &Live<'_>) -> Step<Value> {
    let target = match &snapshot["target"] {
        target if is_true(target) => target,
        _ => &snapshot["receipt"]["session_id"],
    };
    let store = storage(authority).await?;
    let rows = store.make("messages.read_conversation", [target]).await?;
    let shape = new("operator:methodcaller", ["as_openai_message"], json!({}));
    let lines = new("builtins:map", (shape, rows), json!({}));
    let lines = new("builtins:list", [lines], json!({}));
    let count = authority.other("agent.usage_anchor:persisted_anchor_tokens");
    let args = (&store, target, lines);
    let count: Value = count
        .call_named("", args, json!({"persistence": store}))
        .await?;
    if !is_true(&count) {
        return Ok(Value::Null);
    }
    let model: Value = current.field("model").await?;
    let named = json!({"context_tokens": count, "current_model": Some(model).filter(is_true)});
    let class = "hermes_cli.model_selection_guards:SelectionContext";
    Ok(new(class, (), named))
}

struct Guard<'a> {
    authority: Live<'a>,
    live: Option<Live<'a>>,
    /// The route of the chat now.
    current: Live<'a>,
    pick: Live<'a>,
}

impl<'a> Guard<'a> {
    /// The agent of the chat, when it is in memory.
    async fn agent(&self) -> Step<Option<Live<'a>>> {
        let Some(live) = &self.live else {
            return Ok(None);
        };
        let runner = self.authority.child("runner").await?;
        let Some(runner) = runner else {
            return Ok(None);
        };
        for name in ["_resident_agent_for", "_cached_agent_for"] {
            if let Some(find) = runner.child(name).await? {
                let route: Value = live.field("route").await?;
                return find.make("", [route]).await;
            }
        }
        Ok(None)
    }

    /// The question for the person, or `None` when the change needs none. A `confirm` that belongs to exactly this
    /// change is the yes of the person.
    async fn ask(&self, payload: &Params, snapshot: &Value) -> Step<Value> {
        let authority = &self.authority;
        let thread = authority.other("asyncio:to_thread");
        let context = "hermes_cli.model_selection_guards:selection_context_for_agent";
        let mut context = authority.made_by(context, [self.agent().await?]).await?;
        if context.is_none() {
            let saved = authority.other(SAVED_TOKENS);
            let args = (saved, authority, snapshot, &self.current);
            context = thread.make("", args).await?;
        }
        let pick: Tuple<[Value; 4]> = read(
            &self.pick,
            &["new_model", "target_provider", "base_url", "api_mode"],
        )
        .await?;
        let [model, provider, address, mode] = pick.items;
        let now: Tuple<[Value; 3]> =
            read(&self.current, &["model", "provider", "base_url"]).await?;
        let [old_model, old_provider, old_address] = now.items;
        let key = (
            &self.pick,
            self.current.child("api_key").await?,
            &old_address,
        );
        let key = authority
            .made_by("gateway.session_mutation_model:switch_probe_key", key)
            .await?;
        let named = json!({
            "provider": provider, "base_url": if is_true(&address) { &address } else { &old_address }, "api_key": key,
            "model_info": self.pick.child("model_info").await?, "selection_context": context,
        });
        let check = authority.other("hermes_cli.model_selection_guards:selection_warnings");
        let found = thread.make_named("", (check, &model), named).await?;
        let Some(found) = found else {
            return Ok(Value::Null);
        };
        if !found.is_true().await? {
            return Ok(Value::Null);
        }
        let warnings: Vec<Tuple<[Value; 3]>> =
            read_each(&found, &["kind", "title", "message"]).await?;
        let plain = async |address: &Value| {
            let plain = "hermes_cli.route_identity:normalize_route_base_url";
            authority.function::<Value>(plain, [address]).await
        };
        let mut kinds: Vec<_> = warnings
            .iter()
            .map(|warning| text(&warning.items[0]))
            .collect();
        kinds.sort();
        let change = json!({
            "target": [model, provider, plain(&address).await?, or_empty(&mode)],
            "current": [old_model, old_provider, plain(&old_address).await?],
            "session": [snapshot["target"], snapshot["target_revision"]], "guards": kinds,
        });
        let change = json_dumps(&sorted(change))
            .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
        let token = base16ct::lower::encode_string(&Sha256::digest(change));
        if payload.get("confirm").is_some_and(|given| *given == token) {
            return Ok(Value::Null);
        }
        let all = "hermes_cli.model_selection_guards:combined_message";
        let all: Value = authority.function(all, [&found]).await?;
        let warnings = warnings.into_iter().map(|warning| {
            let [kind, title, message] = warning.items;
            json!({"kind": kind, "title": title, "message": message})
        });
        // Without `model`, because an old client would show it as the model of the chat.
        Ok(json!({
            "status": "confirmation_required", "confirm_required": true, "confirm": token, "target_model": model,
            "target_provider": provider, "confirm_message": all, "warnings": warnings.collect::<Vec<_>>(),
        }))
    }
}
