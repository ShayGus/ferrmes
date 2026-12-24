//! What a turn reads from the settings of its chat. Some chats follow their profile: they read its settings again for
//! each turn, but the choices of the person stay.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
    Config, Policy, Settings, at, follow, is_stored_as_local, own, part, part_mut, present,
    read_settings,
    route::{held_pick, model_name, model_of, serves, target},
    secrets::{Secrets, recover},
    settings_file, surface,
    tools::choose,
};
use crate::gateway::{
    busy::Step,
    commands::step::except,
    python::{equal, is_true, parse},
    rules::{
        Answer, Rule,
        live::Live,
        macros::{answer, flow, for_python, plain},
        values::{Plain, Record, Tuple},
    },
};

/// The parts of the settings that say which model answers.
const MODEL_PARTS: [&str; 6] = [
    "model",
    "providers",
    "custom_providers",
    "fallback_providers",
    "fallback_model",
    "model_aliases",
];
const TOOL_PART: &str = "platform_toolsets";
const SERVER_PART: &str = "mcp_servers";
/// What a chat follows in the `agent` part.
const AGENT_KEYS: [&str; 5] = [
    "reasoning_effort",
    "reasoning_overrides",
    "service_tier",
    "disabled_toolsets",
    "coding_context",
];
/// A chat of a bot that an older gateway made follows its profile too.
const FOLLOW_ADOPTED: &str = "follow_adopted";
/// The choices of the person after the start of the chat.
const SESSION_PINS: &str = "session_pins";

/// A method or a property of `LocalSessionPolicy`. All its settings come with the call.
macro_rules! of_policy {
    ($name:literal, |$policy:ident| $value:expr) => {
        Rule::plain(
            concat!("gateway.session_policy:LocalSessionPolicy.", $name),
            &[],
            |call| {
                let $policy: Policy = call.get("self")?;
                Answer::of(&$value)
            },
        )
    };
    ($name:literal, |$near:ident, $policy:ident| $work:expr) => {
        Rule::flow(
            concat!("gateway.session_policy:LocalSessionPolicy.", $name),
            &[],
            |call| {
                Box::pin(async move {
                    let policy: Policy = call.get("self")?;
                    let ($near, $policy) = (&Live::argument(&call, "self"), &policy);
                    answer($work.await)
                })
            },
        )
        .in_step()
    };
    ($name:literal, |$near:ident, $policy:ident, $call:ident| $work:expr) => {
        Rule::flow(
            concat!("gateway.session_policy:LocalSessionPolicy.", $name),
            &[],
            |call| {
                Box::pin(async move {
                    let policy: Policy = call.get("self")?;
                    let ($near, $policy, $call) = (&Live::argument(&call, "self"), &policy, &call);
                    answer($work.await)
                })
            },
        )
        .in_step()
    };
}

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_policy:session_pinned",
        &[],
        |call, config: Plain, field: String, launched: bool| {
            is_pinned(config.0.as_object()?, &field, launched)
        }
    ),
    Rule::plain("gateway.session_policy:pin_reasoning_effort", &[], |call| {
        let Plain(Value::Object(mut config)) = call.get("config")? else {
            return None;
        };
        let Plain(effort) = call.get("effort")?;
        pin_effort(&mut config, effort, call.get("session")?).ok()?;
        changed(config)
    }),
    Rule::plain("gateway.session_policy:unpin_reasoning", &[], |call| {
        let Plain(Value::Object(mut config)) = call.get("config")? else {
            return None;
        };
        let Plain(profile) = call.get("profile")?;
        let empty = Config::new();
        let live = part(profile.as_object()?, "agent").unwrap_or(&empty);
        let agent = part_mut(&mut config, "agent").ok()?;
        for key in ["reasoning_effort", "reasoning_overrides"] {
            follow(agent, live, key);
        }
        pin(&mut config, false);
        changed(config)
    }),
    flow!("gateway.session_policy:profile_config", |call| async {
        let owner = Live::argument(call, "authority");
        let config = read_settings(&owner, &settings_file(&owner).await?).await?;
        Ok(Plain(Value::Object(present(config))))
    }),
    flow!(
        "gateway.session_policy:_read_profile_config",
        |call| async {
            read(&Live::argument(call, "authority"))
                .await
                .map(|config| config.map(Value::Object).map(Plain))
        }
    ),
    plain!(
        "gateway.session_policy:secret_skip",
        &[],
        |call, policy: Policy, live: Value| {
            Tuple {
                items: skipped(&policy.fields, !live.is_null()),
            }
        }
    ),
    plain!(
        "gateway.session_policy:created_surface",
        &[],
        |call, label: Option<String>| {
            let label = label.filter(|label| !["", "local", "unknown"].contains(&label.as_str()));
            label.map(|label| match surface(&label) {
                Some(surface) if is_stored_as_local(&label) => surface.to_owned(),
                _ => label,
            })
        }
    ),
    plain!(
        "gateway.session_policy:LocalSessionPolicy.client_env",
        &["client_env_json"],
        |call| {
            match call.need::<Option<String>>("client_env_json")? {
                Some(text) => Some(Plain(parse(&text).ok()?)),
                None => None,
            }
        }
    ),
    flow!(
        "gateway.session_policy:LocalSessionPolicy.client_env_scope",
        |call| async {
            let this = Live::argument(call, "self");
            let rules: Option<String> = this.field("client_env_rules_json").await?;
            let is_remote: bool = this.field("client_env_remote").await?;
            let rules = rules.map(|rules| parse(&rules).map_err(|_| for_python()));
            let named = json!({"local": !is_remote, "rules": rules.transpose()?.map(Plain)});
            let sent: Value = this.call("client_env", ()).await?;
            this.other("agent.session_client_env:client_env_scope")
                .make_named("", [sent], named)
                .await
        }
    ),
    flow!(
        "gateway.session_policy:LocalSessionPolicy.config",
        |call, secrets: bool| async {
            let this = Live::argument(call, "self");
            let known = this.part_of_named(
                "effective",
                [this.given_or_none("authority")],
                json!({"secrets": secrets}),
            );
            known.await?.make("__getitem__", [0]).await
        }
    ),
    Rule::flow(
        "gateway.session_policy:LocalSessionPolicy.effective",
        &[],
        |call| {
            Box::pin(async move {
                let policy: Policy = call.get("self")?;
                let owner = Live::optional(&call, "authority");
                let near = Live::argument(&call, "self");
                let run = effective(&near, &policy, owner.as_ref(), call.get("secrets")?).await;
                let run = run.map(|(config, model)| Tuple {
                    items: (Plain(Value::Object(config)), model),
                });
                answer(run)
            })
        },
    )
    .in_step(),
    Rule::plain(
        "gateway.session_policy:LocalSessionPolicy.follows_profile",
        &[],
        |call| Answer::of(&call.get::<Policy>("self")?.fields.follows()),
    ),
    Rule::plain(
        "gateway.session_policy:LocalSessionPolicy.follows_mcp",
        &[],
        |call| Answer::of(&call.get::<Policy>("self")?.fields.follows_servers()),
    ),
    Rule::plain(
        "gateway.session_policy:LocalSessionPolicy.followed_sections",
        &[],
        |call| {
            let policy: Policy = call.get("self")?;
            Answer::of(&Tuple {
                items: policy.fields.followed(),
            })
        },
    ),
    of_policy!("read_profile", |near, policy, call| async {
        let owner = near.given_or_none("authority");
        let for_turn = call.get("for_turn").unwrap_or_default();
        let live = read_profile(near, policy, owner.as_ref(), for_turn).await?;
        Ok(live.map(Value::Object).map(Plain))
    }),
    of_policy!("current_toolsets", |near, policy, call| async {
        let Some(Plain(Value::Object(config))) = call.get("config") else {
            return Err(for_python());
        };
        Ok(Tuple {
            items: current_tools(near, &policy.fields, &config).await?,
        })
    }),
    of_policy!("current_reasoning_config", |near, policy, call| async {
        let gateway = near.given("runner");
        let key = call.get::<Option<String>>("session_key").flatten();
        if let Some(state) = chat_state(&gateway, key).await? {
            let chosen: Value = state.field("conversation.reasoning_override").await?;
            if !chosen.is_null() {
                return Ok(chosen);
            }
        }
        if !policy.fields.follows() {
            return near.field("reasoning_config").await;
        }
        let owner = gateway
            .made_by("gateway.session_authorities:active_authority", [&gateway])
            .await?;
        let (config, model) = effective(near, policy, owner.as_ref(), false).await?;
        reasoning(near, &config, model).await
    }),
    of_policy!("current_service_tier", |near, policy, call| async {
        let gateway = near.given("runner");
        let key = call.get::<Option<String>>("session_key").flatten();
        if let Some(state) = chat_state(&gateway, key).await? {
            let chosen = state.child("conversation.service_tier_override").await?;
            let unset = gateway.other("gateway.session_state:SERVICE_TIER_UNSET");
            let is_chosen = match &chosen {
                Some(chosen) => !chosen.same(&unset).await?,
                None => true,
            };
            if is_chosen {
                return state.field("conversation.service_tier_override").await;
            }
        }
        let owner = gateway
            .made_by("gateway.session_authorities:active_authority", [&gateway])
            .await?;
        let (config, _) = effective(near, policy, owner.as_ref(), false).await?;
        let tier = part(&config, "agent").and_then(|agent| agent.get("service_tier"));
        near.function::<Value>("agent.fast_mode:parse_service_tier", [tier])
            .await
    }),
    of_policy!("current_model", |near, policy| async {
        let owner = near.given_or_none("authority");
        Ok(effective(near, policy, owner.as_ref(), false).await?.1)
    }),
    of_policy!("provider", |near, policy| async {
        in_model(near, policy, "provider").await
    }),
    of_policy!("base_url", |near, policy| async {
        in_model(near, policy, "base_url").await
    }),
    of_policy!("ignore_rules", |policy| {
        if policy.fields.safe_mode {
            json!(true)
        } else {
            policy.fields.asked("ignore_rules")
        }
    }),
    of_policy!("yolo", |policy| policy.fields.asked("yolo")),
    of_policy!("pass_session_id", |policy| policy
        .fields
        .asked("pass_session_id")),
    of_policy!("verbose", |policy| policy.fields.asked("verbose")),
    of_policy!("checkpoints_enabled", |near, policy| async {
        let (config, _) = effective(near, policy, None, true).await?;
        Ok(match config.get("checkpoints") {
            Some(Value::Object(part)) => part.get("enabled").is_some_and(is_true),
            other => other.is_some_and(is_true),
        })
    }),
    of_policy!("max_turns", |near, policy| async {
        let (config, _) = effective(near, policy, None, true).await?;
        let own = part(&config, "agent").and_then(|agent| agent.get("max_turns"));
        let limit = own.or_else(|| config.get("max_turns"));
        near.function::<Value>("hermes_cli.config:resolve_turn_limit", [limit])
            .await
    }),
    of_policy!("run_budget_seconds", |near, policy| async {
        let (config, _) = effective(near, policy, None, true).await?;
        let budget = part(&config, "agent").and_then(|agent| agent.get("run_budget_seconds"));
        near.function::<Value>("agent.agent_init:_normalize_run_budget_seconds", [budget])
            .await
    }),
    of_policy!("reasoning_config", |near, policy| async {
        let (config, _) = effective(near, policy, None, true).await?;
        reasoning(near, &config, policy.fields.model.clone()).await
    }),
];

/// The answer of a function that changes the dictionary `config`.
fn changed(config: Config) -> Option<Answer> {
    Some(Answer::of(&())?.changes("config", json!(Plain(Value::Object(config)))))
}

/// Whether a setting is the choice of the person. The last change of the chat counts more than its start.
pub(super) fn is_pinned(config: &Config, field: &str, launched: bool) -> bool {
    let pin = part(config, SESSION_PINS).and_then(|pins| pins.get(field)?.as_bool());
    pin.unwrap_or(launched)
}

fn pin(config: &mut Config, is_chosen: bool) {
    let mut pins = part(config, SESSION_PINS).cloned().unwrap_or_default();
    pins.insert("reasoning".to_owned(), json!(is_chosen));
    config.insert(SESSION_PINS.to_owned(), Value::Object(pins));
}

/// The person chose how long the model thinks. It counts more than the setting for one model.
pub(super) fn pin_effort(config: &mut Config, effort: Value, is_later: bool) -> Step<()> {
    let agent = part_mut(config, "agent")?;
    agent.insert("reasoning_effort".to_owned(), effort);
    agent.shift_remove("reasoning_overrides");
    if is_later {
        pin(config, true);
    }
    Ok(())
}

/// The settings of the profile as they are now, or nothing when nobody can read them.
async fn read(owner: &Live<'_>) -> Step<Option<Config>> {
    let file = settings_file(owner).await?;
    let config = read_settings(owner, &file).await?;
    if !config.is_empty() {
        return Ok(Some(present(config)));
    }
    // The gateway also reads a broken file as an empty one, but a chat must not lose its settings for it.
    let check = async {
        if !owner
            .function::<bool>("hermes_cli.config_backend:config_exists", [&file])
            .await?
        {
            return Ok(false);
        }
        let load = owner.other("hermes_cli.config_effective:load_user_config_effective");
        let strict = json!({"fail_closed": true, "backup": false});
        load.make_named("", [&file], strict).await?;
        Ok(true)
    };
    match except(check.await)? {
        Ok(is_there) => Ok(is_there.then(Config::new)),
        Err(error) => {
            let path = file.path.display();
            tracing::debug!(
                "Profile config {path} unreadable; falling back to frozen policy: {}",
                error.text()
            );
            Ok(None)
        }
    }
}

impl Settings {
    fn asked(&self, name: &str) -> Value {
        self.request_json
            .value
            .get(name)
            .cloned()
            .unwrap_or(Value::Bool(false))
    }

    pub(super) fn has_asked(&self, name: &str) -> bool {
        self.request_json.value.contains_key(name)
    }

    /// Whether the chat reads the settings of its profile for each turn.
    pub(super) fn follows(&self) -> bool {
        let is_on = |config: &Config, name: &str| config.get(name) == Some(&json!(true));
        is_on(&self.request_json.value, "follow_profile_config")
            || is_on(&self.config_json.value, FOLLOW_ADOPTED)
    }

    /// Whether it also takes the tools and the tool servers from the profile.
    pub(super) fn follows_servers(&self) -> bool {
        self.follows()
            && surface(&self.source).is_some()
            && self.editor_mcp_json.is_none()
            && !self.has_asked("toolsets")
    }

    /// The parts of the settings that come from the profile.
    pub(super) fn followed(&self) -> Vec<&'static str> {
        let mut parts = MODEL_PARTS.to_vec();
        if self.source == "bot_room" && !self.ignore_user_config {
            return parts; // the tools and the permissions of a room stay as they are
        }
        if !self.follows() {
            return Vec::new();
        }
        parts.push(TOOL_PART);
        if self.follows_servers() {
            parts.push(SERVER_PART);
        }
        parts
    }
}

/// The parts whose old keys nobody needs, because new ones come from the profile.
pub(super) fn skipped(settings: &Settings, has_profile: bool) -> Vec<&'static str> {
    if has_profile {
        return settings.followed();
    }
    if settings.follows() {
        followed_by_all()
    } else {
        Vec::new()
    }
}

/// The parts that each chat follows when it follows its profile.
pub(super) fn followed_by_all() -> Vec<&'static str> {
    MODEL_PARTS.into_iter().chain([TOOL_PART]).collect()
}

/// The settings of the profile, for a chat that follows it. In a turn, all steps use the same look at the file.
pub(super) async fn read_profile(
    near: &Live<'_>,
    policy: &Policy,
    owner: Option<&Live<'_>>,
    for_turn: bool,
) -> Step<Option<Config>> {
    let Some(owner) = owner.filter(|_| !policy.fields.followed().is_empty()) else {
        return Ok(None);
    };
    let held: Option<Tuple<(Value, Value)>> = own(near, "_TURN_PROFILE").call("get", ()).await?;
    if let Some(Tuple {
        items: (known, live),
    }) = held
        && equal(&known, &json!(policy))
    {
        return if live.is_null() {
            Ok(None)
        } else {
            super::plain(live).map(Some)
        };
    }
    // To make a room or to read its history uses the stored settings.
    if policy.fields.source == "bot_room" && !for_turn {
        return Ok(None);
    }
    let config: Value = own(near, "_read_profile_config").call("", [owner]).await?;
    if config.is_null() {
        Ok(None)
    } else {
        super::plain(config).map(Some)
    }
}

/// The settings and the model of the next turn. Both come from one look at the profile, so that a model never gets the
/// address of another one.
pub(super) async fn effective(
    near: &Live<'_>,
    policy: &Policy,
    owner: Option<&Live<'_>>,
    with_secrets: bool,
) -> Step<(Config, Option<String>)> {
    let settings = &policy.fields;
    let mut config = present(settings.config_json.value.clone());
    let live = read_profile(near, policy, owner, false).await?;
    if let Some(owner) = owner.filter(|_| with_secrets && settings.config_secret_ref.is_some()) {
        let secrets = recover(owner, policy, &skipped(settings, live.is_some())).await?;
        put_secrets(&mut config, &secrets)?;
        secrets.disable_lost(owner, &mut config).await?;
    }
    let mut model = settings.model.clone();
    if let Some(live) = live {
        model = follow_profile(near, settings, &mut config, &live)
            .await?
            .or(model);
    }
    if let Some(Value::Object(block)) = config.get("model")
        && let Some(Value::Array(path)) = block.get("api_key_from")
        && !path.is_empty()
    {
        // The person picked a short name of a model, and the key is in the entry of this name.
        let key = at(&json!(config), path).cloned().unwrap_or_default();
        part_mut(&mut config, "model")?.insert("api_key".to_owned(), key);
    }
    Ok((config, model))
}

/// The model of a turn that has this look at the profile.
pub(super) async fn model_for(
    near: &Live<'_>,
    policy: &Policy,
    live: Option<Config>,
) -> Step<Option<String>> {
    let model = policy.fields.model.clone();
    let Some(live) = live else { return Ok(model) };
    let mut config = present(policy.fields.config_json.value.clone());
    Ok(follow_profile(near, &policy.fields, &mut config, &live)
        .await?
        .or(model))
}

fn put_secrets(config: &mut Config, secrets: &Secrets) -> Step<()> {
    for (path, value) in &secrets.values {
        let [first, rest @ ..] = path.as_slice() else {
            continue;
        };
        // Nothing in the first place means a value of the terminal.
        let Some(first) = first.as_str() else {
            continue;
        };
        let mut target = config.entry(first).or_insert_with(|| json!({}));
        for step in rest {
            target = match target {
                Value::Array(items) => {
                    let index = step.as_u64().and_then(|index| usize::try_from(index).ok());
                    index
                        .and_then(|index| items.get_mut(index))
                        .ok_or_else(for_python)?
                }
                // An entry that came after the start of the chat is not in its settings.
                Value::Object(map) => {
                    let name = step.as_str().ok_or_else(for_python)?;
                    map.entry(name).or_insert_with(|| json!({}))
                }
                _ => return Err(for_python()),
            };
        }
        *target = value.clone();
    }
    Ok(())
}

/// Takes the settings of the profile, but keeps the choices of the person. The answer is the model of the profile, when
/// no pick of the person counts.
async fn follow_profile(
    near: &Live<'_>,
    settings: &Settings,
    config: &mut Config,
    live: &Config,
) -> Step<Option<String>> {
    let frozen = model_of(config);
    let (name, provider) = target(live);
    let is_held = frozen.get("selection_profile") == Some(&json!([name, provider]))
        && serves(near, Some(&frozen), &json!(live)).await?;
    let mut pinned = HashSet::new();
    if settings.has_asked("toolsets") {
        pinned.extend(["platform_toolsets", "disabled_toolsets"]);
    }
    if is_pinned(config, "reasoning", settings.has_asked("reasoning")) {
        pinned.extend(["reasoning_effort", "reasoning_overrides"]);
    }
    if settings.has_asked("service_tier") {
        pinned.insert("service_tier");
    }
    for key in settings
        .followed()
        .into_iter()
        .filter(|key| !pinned.contains(key))
    {
        follow(config, live, key);
    }
    let model = if is_held {
        let pick = held_pick(near, &frozen, &model_of(config)).await?;
        config.insert("model".to_owned(), Value::Object(pick));
        None
    } else {
        model_name(near, live).await?
    };
    let empty = Config::new();
    let live_agent = part(live, "agent").unwrap_or(&empty);
    let agent = part_mut(config, "agent")?;
    if settings.follows() {
        for key in AGENT_KEYS.into_iter().filter(|key| !pinned.contains(key)) {
            follow(agent, live_agent, key);
        }
    }
    Ok(model)
}

/// The tools of the next turn.
pub(super) async fn current_tools(
    near: &Live<'_>,
    settings: &Settings,
    config: &Config,
) -> Step<Vec<String>> {
    if !settings.follows_servers() {
        return Ok(settings.toolsets.items.clone());
    }
    // A project file that the agent writes later must not change the tools of the chat.
    let chosen = choose(near, None, &mut config.clone(), settings.into()).await?;
    Ok(chosen.into_iter().collect())
}

/// The state that the gateway has for a chat, if it has one.
async fn chat_state<'a>(gateway: &Live<'a>, key: Option<String>) -> Step<Option<Live<'a>>> {
    let Some(key) = key.filter(|key| !key.is_empty()) else {
        return Ok(None);
    };
    if gateway.child("_peek_session_state").await?.is_none() {
        return Ok(None);
    }
    gateway.make("_peek_session_state", [key]).await
}

async fn reasoning(near: &Live<'_>, config: &Config, model: Option<String>) -> Step<Value> {
    let known = json!([Plain(json!(config)), model.unwrap_or_default()]);
    near.function("hermes_constants:resolve_reasoning_config", known)
        .await
}

/// A value of the `model:` part.
async fn in_model(near: &Live<'_>, policy: &Policy, name: &str) -> Step<Value> {
    let (config, _) = effective(near, policy, None, true).await?;
    Ok(part(&config, "model")
        .and_then(|model| model.get(name))
        .cloned()
        .unwrap_or_default())
}

pub(super) fn record(class: &str, fields: Settings) -> Policy {
    Record {
        class: class.to_owned(),
        fields,
    }
}
