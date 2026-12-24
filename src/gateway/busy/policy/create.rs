//! The settings of a new chat: what the client asked for, on top of the settings of the profile. Each wrong wish is
//! refused with the name of its field.

use std::path::Path as FilePath;

use serde_json::{Value, json};

use super::{
    Config, JsonText, NONE, POLICY, Policy, Settings,
    keys::take_secrets,
    own_terminal, part_mut, plain as plain_config, present,
    read::{pin_effort, record},
    refuse,
    route::{address, model_of, own_provider, resolved, target},
    said, surface,
    tools::{Kind, choose, is_coding},
};
use crate::gateway::{
    busy::{Step, fields, made},
    python::{equal, is_true, json_dumps, number, repr, sorted, str_of, strip},
    rules::{
        Answer, Rule,
        live::Live,
        macros::{answer, flow, for_python, plain},
        values::{HermesPath, Plain, Tuple},
    },
};

const FIELDS: [&str; 28] = [
    "request_id",
    "source",
    "cwd",
    "model",
    "toolsets",
    "provider",
    "base_url",
    "reasoning",
    "max_turns",
    "ignore_rules",
    "api_key",
    "editor",
    "yolo",
    "safe_mode",
    "ignore_user_config",
    "skills",
    "checkpoints",
    "accept_hooks",
    "pass_session_id",
    "follow_profile_config",
    "service_tier",
    "cwd_explicit",
    "run_budget",
    "verbose",
    "row_cwd",
    "project_id",
    "client_env",
    "client",
];
/// A chat with one of these does not read the settings of the profile.
const BYPASS: [&str; 2] = ["safe_mode", "ignore_user_config"];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_policy:build_policy",
        |call,
         params: Plain,
         profile_terminal: bool,
         workspace_posture: bool,
         client_local: bool,
         inferred_provider: Option<String>| async {
            let Value::Object(params) = params.0 else {
                return Err(for_python());
            };
            let near = Live::argument(call, "params");
            if params.get("source") == Some(&json!("a2a")) {
                let named = json!({"private_secrets": near.given_or_none("private_secrets")});
                let build = near.other("gateway.session_a2a:build_forward_policy");
                return build
                    .call_named::<Value>("", (&near, near.given("config")), named)
                    .await;
            }
            let Some(Plain(Value::Object(config))) = call.get("config") else {
                return Err(for_python());
            };
            let wish = Wish {
                params: &params,
                has_profile_terminal: profile_terminal,
                can_be_coding: workspace_posture,
                is_local: client_local,
                provider: inferred_provider.filter(|name| !name.is_empty()),
            };
            Ok(json!(wish.build(&near, config).await?))
        }
    ),
    plain!(
        "gateway.session_policy:terminal_uses_host_cwd",
        &[],
        |call, terminal: Plain| { works_here(terminal.0.as_object()?) }
    ),
    flow!(
        "gateway.session_policy:_profile_workspace_cwd",
        |call, home: Value| async { profile_folder(&Live::argument(call, "home"), &home).await }
    ),
    flow!(
        "gateway.session_policy:_without_auto_pick",
        |call, params: Plain| async {
            let given = Live::argument(call, "params");
            let Value::Object(params) = params.0 else {
                return Err(for_python());
            };
            Ok(if has_auto(&params) {
                json!(Plain(Value::Object(without_auto(&params))))
            } else {
                json!(given)
            })
        }
    ),
    flow!(
        "gateway.session_policy:_keeps_profile_route",
        |call, picked: Value, config: Plain| async {
            let Value::Object(config) = config.0 else {
                return Err(for_python());
            };
            keeps_route(&Live::argument(call, "config"), &picked, &config).await
        }
    ),
    flow!(
        "gateway.session_policy:_with_entry_pick",
        |call, params: Plain, config: Plain| async {
            let (Value::Object(params), Value::Object(config)) = (params.0, config.0) else {
                return Err(for_python());
            };
            let near = Live::argument(call, "params");
            Ok(match entry_pick(&near, &params, &config).await? {
                Some(name) => {
                    let mut params = params;
                    params.insert("provider".to_owned(), json!(name));
                    json!(Plain(Value::Object(params)))
                }
                None => json!(near),
            })
        }
    ),
    Rule::flow(
        "gateway.session_policy:_drop_replaced_route_pins",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(Value::Object(params)) = call.get("params")? else {
                    return None;
                };
                let Plain(Value::Object(mut config)) = call.get("config")? else {
                    return None;
                };
                let done =
                    drop_old_route(&Live::argument(&call, "params"), &params, &mut config).await;
                changed(done, config)
            })
        },
    ),
    Rule::flow(
        "gateway.session_policy:_apply_launch_overrides",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(Value::Object(params)) = call.get("params")? else {
                    return None;
                };
                let Plain(Value::Object(mut config)) = call.get("config")? else {
                    return None;
                };
                let done = apply(&Live::argument(&call, "params"), &params, &mut config).await;
                changed(done, config)
            })
        },
    ),
    Rule::plain("gateway.session_policy:launch_skills", &[], |call| {
        let Plain(Value::Object(params)) = call.get("params")? else {
            return None;
        };
        answer(skills(&params))
    }),
    flow!(
        "gateway.session_policy:render_launch_skills",
        |call, params: Plain, session_id: String| async {
            let Value::Object(params) = params.0 else {
                return Err(for_python());
            };
            let names = skills(&params)?;
            if names.is_empty() {
                return Ok(None);
            }
            let near = Live::argument(call, "params");
            let build = near.other("agent.skill_commands:build_preloaded_skills_prompt");
            let built = build
                .part_of_named("", [&names], json!({"task_id": session_id}))
                .await?;
            let Tuple {
                items: (text, loaded, missing),
            }: Tuple<(Option<String>, Vec<String>, Vec<Value>)> = built.field("").await?;
            if loaded.is_empty() {
                return Err(super::refusal("unknown_skill", None, None));
            }
            if !missing.is_empty() {
                let missing: String = near
                    .function("agent.skill_commands:format_missing_skills", [missing])
                    .await?;
                let loaded = loaded.join(", ");
                tracing::warn!(
                    "Skipping {missing} for session {session_id}; continuing with: {loaded}"
                );
            }
            Ok(text.filter(|text| !text.is_empty()))
        }
    ),
];

fn changed(done: Step<()>, config: Config) -> Option<Answer> {
    Some(answer(done)?.changes("config", json!(Plain(Value::Object(config)))))
}

fn text<'a>(params: &'a Config, name: &str) -> Option<&'a str> {
    params.get(name).and_then(Value::as_str)
}

/// Whether the client gave something that is no text with letters.
fn is_no_text(params: &Config, name: &str) -> bool {
    params.contains_key(name) && text(params, name).is_none_or(|text| strip(text).is_empty())
}

fn is_full(path: &str) -> bool {
    FilePath::new(path).is_absolute()
}

/// Whether the terminal works in the folder of the chat on this computer.
pub(super) fn works_here(terminal: &Config) -> bool {
    let of = |name: &str| said(terminal.get(name)).to_lowercase();
    match of("TERMINAL_ENV").as_str() {
        "" | "local" => true,
        "docker" => ["1", "true", "yes", "on"]
            .contains(&of("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE").as_str()),
        _ => false,
    }
}

/// The folder in the settings of a profile that is not the first one. It counts more than a folder that the desktop
/// app only took over.
async fn profile_folder(near: &Live<'_>, home: &Value) -> Step<Option<String>> {
    let name: Option<String> = near
        .function("hermes_constants:profile_name_for_home", [home])
        .await?;
    if name.is_none_or(|name| name == "default") {
        return Ok(None);
    }
    let file = json!([made(
        "operator:truediv",
        &json!([made("pathlib:Path", &[home]), "config.yaml"])
    )]);
    let config: Value = near
        .function("hermes_cli.config:read_user_config_raw", file)
        .await?;
    let folder = said(
        config
            .get("terminal")
            .and_then(|terminal| terminal.get("cwd")),
    );
    if ["", ".", "auto", "cwd"].contains(&folder.as_str()) {
        return Ok(None);
    }
    let folder = made("os.path:abspath", &[made("os.path:expanduser", &[folder])]);
    let folder: String = near.function("builtins:str", [folder]).await?;
    Ok(Some(folder).filter(|folder| FilePath::new(folder).is_dir()))
}

/// `provider: auto` means that the client chose nothing.
fn has_auto(params: &Config) -> bool {
    text(params, "provider").is_some_and(|name| strip(name).to_lowercase() == "auto")
}

fn without_auto(params: &Config) -> Config {
    let mut params = params.clone();
    if has_auto(&params) {
        params.shift_remove("provider");
    }
    params
}

/// Whether the picked provider is only another name for the one of the profile. Then its address and its key stay.
async fn keeps_route(near: &Live<'_>, picked: &Value, config: &Config) -> Step<bool> {
    let held = own_provider(near, config).await?;
    let Some(name) = picked
        .as_str()
        .filter(|name| held != "auto" && !strip(name).is_empty())
    else {
        return Ok(false);
    };
    Ok(resolved(near, &json!({"provider": name}), &json!(config))
        .await?
        .0
        == held)
}

/// The full name of an entry of the settings, when the client gave its short name. Else a provider that Hermes knows
/// under the same name would get the message.
async fn entry_pick(near: &Live<'_>, params: &Config, config: &Config) -> Step<Option<String>> {
    let Some(picked) = text(params, "provider") else {
        return Ok(None);
    };
    let picked = strip(picked).to_lowercase();
    let own = own_provider(near, config).await?;
    if picked != "custom" {
        if own == "auto" {
            return Ok(None);
        }
        let key = "gateway.session_route_identity:configured_entry_key";
        let key: String = near
            .function(key, json!([own, Plain(json!(config))]))
            .await?;
        return Ok((!key.is_empty() && picked == key).then_some(own));
    }
    let key = async |url: Option<&Value>| {
        near.function::<Value>("hermes_cli.runtime_provider_custom:_route_key", [url])
            .await
    };
    let find = near.other("hermes_cli.runtime_provider_custom:routed_custom_identity");
    let url = params.get("base_url").filter(|url| !url.is_null());
    let model = params
        .get("model")
        .filter(|model| is_true(model))
        .map_or_default(str_of);
    let own_url = key(Some(&json!(
        address(near, model_of(config).get("base_url")).await?
    )))
    .await?;
    if own == "custom" && is_true(&own_url) {
        let is_own = if url.is_some() {
            equal(&key(url).await?, &own_url)
        } else {
            strip(&model).to_lowercase() == target(config).0.to_lowercase()
                || !is_true(
                    &find
                        .call("", json!([null, model, Plain(json!(config))]))
                        .await?,
                )
        };
        if is_own {
            return Ok(None);
        }
    }
    let held = own.starts_with("custom:").then_some(&own);
    let known = json!([url, model, Plain(json!(config))]);
    let healed: Option<String> = find.call_named("", known, json!({"held": held})).await?;
    let healed = healed
        .filter(|name| !name.is_empty())
        .or_else(|| held.filter(|_| url.is_none()).cloned());
    if let Some(name) = &healed
        && *name != own
        && url.is_none()
        && params.contains_key("api_key")
    {
        // Only the model chose this service. The key of the person must not go to a place that they did not name.
        let why = "was chosen by model; name it with --provider or --base-url to use a launch key";
        return refuse("api_key", format!("{name} {why}"));
    }
    Ok(healed)
}

/// Another service gets nothing that belongs to the old one: not its address, not its key.
async fn drop_old_route(near: &Live<'_>, params: &Config, config: &mut Config) -> Step<()> {
    let gone: Vec<String> = if let Some(picked) = params.get("provider")
        && !keeps_route(near, picked, config).await?
    {
        let keys = near.other("gateway.session_route_identity:ROUTE_BOUND_KEYS");
        near.function("builtins:list", [keys]).await?
    } else if let Some(url) = params.get("base_url") {
        let key = "hermes_cli.runtime_provider_custom:_route_key";
        let own = model_of(config);
        let mut own_url = address(near, own.get("base_url")).await?;
        let new: Value = near.function(key, [Plain(url.clone())]).await?;
        if own_url.is_empty() {
            let model = config.get("model").cloned().unwrap_or_default();
            own_url = resolved(near, &model, &json!(config)).await?.1;
        }
        if new == near.function::<Value>(key, [own_url]).await? {
            return Ok(());
        }
        let bound = [
            "api_mode",
            "context_length",
            "api_key",
            "api",
            "api_key_from",
            "key_env",
            "api_key_env",
        ];
        bound.map(str::to_owned).to_vec()
    } else {
        return Ok(());
    };
    let model = part_mut(config, "model")?;
    for key in gone {
        model.shift_remove(&key);
    }
    Ok(())
}

/// Checks what the client asked for about the model and the agent, and puts it into the settings.
async fn apply(near: &Live<'_>, params: &Config, config: &mut Config) -> Step<()> {
    let mut params = without_auto(params);
    if let Some(name) = entry_pick(near, &params, config).await? {
        params.insert("provider".to_owned(), json!(name));
    }
    drop_old_route(near, &params, config).await?;
    for key in ["provider", "base_url"] {
        let Some(value) = params.get(key) else {
            continue;
        };
        if is_no_text(&params, key) {
            return refuse(key, "must be a non-empty string");
        }
        if key == "base_url" {
            check_address(near, value).await?;
        }
        part_mut(config, "model")?.insert(key.to_owned(), value.clone());
    }
    let flags = [
        "ignore_rules",
        "yolo",
        "checkpoints",
        "accept_hooks",
        "pass_session_id",
        "follow_profile_config",
        "cwd_explicit",
        "verbose",
    ];
    if let Some(flag) = flags
        .iter()
        .find(|flag| params.get(**flag).is_some_and(|value| !value.is_boolean()))
    {
        return refuse(flag, "must be a boolean");
    }
    limits(near, &params, config).await?;
    think(near, &params, config).await
}

async fn check_address(near: &Live<'_>, url: &Value) -> Step<()> {
    let url = near
        .other("urllib.parse:urlsplit")
        .part_of("", [url])
        .await?;
    let names = [
        "scheme", "hostname", "username", "password", "query", "fragment",
    ];
    let parts: Vec<Option<String>> = fields(&url, &names).await?;
    let has = |index: usize| parts[index].as_ref().is_some_and(|part| !part.is_empty());
    let is_web = matches!(parts[0].as_deref(), Some("http" | "https"));
    if !is_web || !has(1) || (2..6).any(has) {
        return refuse(
            "base_url",
            "must be an http(s) URL without credentials, query or fragment",
        );
    }
    Ok(())
}

/// The speed, the time, the saved copies and the number of steps.
async fn limits(near: &Live<'_>, params: &Config, config: &mut Config) -> Step<()> {
    if let Some(value) = params.get("service_tier") {
        // An unknown word is refused. To take it for the normal speed would hide the mistake.
        let mut tier = None;
        if value.is_string() {
            let find = near
                .function::<Option<String>>("agent.fast_mode:parse_exact_service_tier", [value])
                .await;
            tier = match find {
                Err(error) if error.is("builtins:ValueError") => None,
                found => found?,
            };
        }
        let Some(tier) = tier else {
            return refuse("service_tier", format!("not a known tier: {}", repr(value)));
        };
        let tier = if tier.is_empty() {
            "normal".to_owned()
        } else {
            tier
        };
        part_mut(config, "agent")?.insert("service_tier".to_owned(), json!(tier));
    }
    if let Some(value) = params.get("run_budget") {
        let Some(seconds) = value
            .as_number()
            .and_then(|_| number(value))
            .filter(|seconds| *seconds > 0.0)
        else {
            return refuse("run_budget", "must be a positive number of seconds");
        };
        part_mut(config, "agent")?.insert("run_budget_seconds".to_owned(), json!(seconds));
    }
    if params.get("checkpoints").is_some_and(is_true) {
        with_checkpoints(config);
    }
    if let Some(value) = params.get("max_turns") {
        let mut limit = Value::Null;
        if value.is_string() || value.is_i64() || value.is_u64() || value.is_boolean() {
            let find = near.other("hermes_cli.config:resolve_turn_limit");
            limit = find.call_named("", [value], json!({"default": 0})).await?;
        }
        if !is_true(&limit) {
            return refuse("max_turns", format!("unreadable cap: {}", repr(value)));
        }
        part_mut(config, "agent")?.insert("max_turns".to_owned(), limit);
    }
    Ok(())
}

/// Turns the saved copies of files on. The old form of this setting is only a yes or a no.
pub(super) fn with_checkpoints(config: &mut Config) {
    let mut section = super::part(config, "checkpoints")
        .cloned()
        .unwrap_or_default();
    section.insert("enabled".to_owned(), json!(true));
    config.insert("checkpoints".to_owned(), Value::Object(section));
}

/// How long the model thinks. Not each model has each level.
async fn think(near: &Live<'_>, params: &Config, config: &mut Config) -> Step<()> {
    let Some(effort) = params.get("reasoning") else {
        return Ok(());
    };
    let mut known = Value::Null;
    if effort.is_string() {
        known = near
            .function("hermes_constants:parse_reasoning_effort", [effort])
            .await?;
    }
    if known.is_null() {
        return refuse(
            "reasoning",
            format!("not a known effort level: {}", repr(effort)),
        );
    }
    let model = model_of(config);
    let or = |name: &str| model.get(name).filter(|value| is_true(value));
    let name = params
        .get("model")
        .filter(|value| is_true(value))
        .or_else(|| or("default"));
    let name = name.or_else(|| model.get("model"));
    let route = (
        effort,
        model.get("provider"),
        name,
        model.get("base_url"),
        model.get("api_mode"),
    );
    let check = "hermes_cli.reasoning_persistent:persistent_rejection";
    if let Some(why) = near.function::<Option<String>>(check, route).await? {
        return refuse("reasoning", why);
    }
    pin_effort(config, effort.clone(), false)
}

/// The skills that the client wants from the start. They are in the profile, and a chat without its settings must not
/// read them.
pub(super) fn skills(params: &Config) -> Step<Vec<String>> {
    let Some(wish) = params.get("skills") else {
        return Ok(Vec::new());
    };
    let name = |name: &Value| {
        name.as_str()
            .map(|name| strip(name).to_owned())
            .filter(|name| !name.is_empty())
    };
    let names: Option<Vec<_>> = wish
        .as_array()
        .and_then(|names| names.iter().map(name).collect());
    let Some(names) = names.filter(|names| !names.is_empty()) else {
        return refuse("skills", "must be a non-empty list of skill names");
    };
    if BYPASS
        .iter()
        .any(|name| params.get(*name) == Some(&json!(true)))
    {
        return refuse(
            "skills",
            "a bypass launch never reads the profile, so skills cannot be preloaded",
        );
    }
    Ok(names)
}

/// What a client asks for when it starts a chat.
struct Wish<'a> {
    params: &'a Config,
    has_profile_terminal: bool,
    can_be_coding: bool,
    /// The client is on this computer.
    is_local: bool,
    /// The gateway found the provider with the name of the model.
    provider: Option<String>,
}

impl Wish<'_> {
    fn is(&self, name: &str) -> bool {
        self.params.get(name) == Some(&json!(true))
    }

    /// The name of the client, when all fields are known and their form is good.
    fn check(&self) -> Step<&str> {
        let params = self.params;
        let source = params.get("source").map_or(Some("cli"), Value::as_str);
        let mut unknown: Vec<_> = params
            .keys()
            .filter(|name| !FIELDS.contains(&name.as_str()))
            .collect();
        unknown.sort();
        if let Some(name) = unknown.first() {
            return refuse(&format!("params.{name}"), "unknown create field");
        }
        let Some(source) = source.filter(|source| surface(source).is_some()) else {
            return refuse(
                "source",
                format!("not a surface: {}", repr(&params["source"])),
            );
        };
        if let Some(name) = BYPASS
            .iter()
            .find(|name| params.get(**name).is_some_and(|value| !value.is_boolean()))
        {
            return refuse(name, "must be a boolean");
        }
        for name in ["api_key", "model"] {
            if is_no_text(params, name) {
                return refuse(name, "must be a non-empty string");
            }
        }
        Ok(source)
    }

    /// The folder of the chat, and whether the client named it.
    async fn folder(&self, near: &Live<'_>) -> Step<(String, bool)> {
        const WRONG: &str = "must be an absolute path to an existing directory";
        let own = async || {
            let folder = made("agent.runtime_cwd:resolve_agent_cwd", &NONE);
            near.function::<String>("builtins:str", [folder]).await
        };
        let is_there = |path: &str| is_full(path) && FilePath::new(path).is_dir();
        let Some(wish) = self.params.get("cwd") else {
            let own = own().await?;
            return if is_there(&own) {
                Ok((own, false))
            } else {
                refuse("cwd", WRONG)
            };
        };
        let mut folder = (wish.as_str().map(str::to_owned), true);
        if self.params.get("cwd_explicit") == Some(&json!(false)) {
            let Some(path) = folder
                .0
                .as_deref()
                .filter(|path| super::restore::is_full_anywhere(path))
            else {
                return refuse("cwd", WRONG);
            };
            let home: HermesPath = near
                .function("hermes_constants:get_hermes_home", NONE)
                .await?;
            if let Some(profile) = profile_folder(near, &json!(home)).await? {
                folder.0 = Some(profile);
            } else if !is_there(path) {
                folder = (Some(own().await?), false);
            }
        }
        match folder.0.filter(|path| is_there(path)) {
            Some(path) => Ok((path, folder.1)),
            None => refuse("cwd", WRONG),
        }
    }

    async fn check_rest(&self, near: &Live<'_>, source: &str) -> Step<()> {
        let params = self.params;
        if let Some(row) = params.get("row_cwd")
            && !row
                .as_str()
                .is_some_and(|path| path.is_empty() || is_full(path))
        {
            return refuse("row_cwd", "must be an absolute path when set");
        }
        if let Some(project) = params
            .get("project_id")
            .filter(|project| !project.is_null())
            && !project
                .as_str()
                .is_some_and(|id| !strip(id).is_empty() && id.chars().count() <= 256)
        {
            return refuse("project_id", "must be a non-empty string");
        }
        let editor = json!([source, params.get("editor").cloned().map(Plain)]);
        near.function::<Value>("gateway.session_local_editor:validate_editor", editor)
            .await?;
        if let Some(client) = params.get("client") {
            let check = "gateway.session_client:client_problem";
            let problem: Option<String> = near.function(check, [Plain(client.clone())]).await?;
            if let Some(problem) = problem.filter(|problem| !problem.is_empty()) {
                return refuse("client", problem);
            }
        }
        skills(params).map(drop)
    }

    async fn build(&self, near: &Live<'_>, config: Config) -> Step<Policy> {
        let params = self.params;
        let source = self.check()?;
        let (folder, is_named) = self.folder(near).await?;
        self.check_rest(near, source).await?;
        let mut config = present(config);
        let picked = without_auto(params);
        if self.is("follow_profile_config")
            && ["model", "provider", "base_url"]
                .iter()
                .any(|key| picked.contains_key(*key))
        {
            // The pick counts until the profile chooses another model.
            let (name, provider) = target(&config);
            part_mut(&mut config, "model")?
                .insert("selection_profile".to_owned(), json!([name, provider]));
        }
        // The request stays as the client sent it, also when the gateway found the provider.
        let mut wish = params.clone();
        if let Some(provider) = &self.provider {
            wish.insert("provider".to_owned(), json!(provider));
        }
        apply(near, &wish, &mut config).await?;
        let is_safe = self.is("safe_mode");
        let is_bare = is_safe || self.is("ignore_user_config");
        let can_be_coding =
            self.can_be_coding && source != "tool" && is_named && !params.contains_key("toolsets");
        let is_coding = can_be_coding && is_coding(near, &json!(config), source, &folder).await?;
        let tools = choose(
            near,
            params.get("toolsets"),
            &mut config,
            Kind {
                source,
                is_safe,
                is_coding,
                is_bare,
            },
        )
        .await?;
        let terminal = if self.has_profile_terminal {
            own_terminal()
        } else {
            made(
                "terminal_backends.terminal_scope:default_terminal_scope",
                &NONE,
            )
        };
        let mut terminal = plain_config(near.function("builtins:dict", [terminal]).await?)?;
        if self.is("cwd_explicit") || works_here(&terminal) {
            terminal.insert("TERMINAL_CWD".to_owned(), json!(folder));
        }
        let (client_env, rules) = self.environment(near, &config).await?;
        let private = near.given_or_none("private_secrets");
        let request = self.request(near, private.as_ref()).await?;
        take_secrets(near, private.as_ref(), &mut config, &[]).await?;
        take_secrets(near, private.as_ref(), &mut terminal, &[Value::Null]).await?;
        let settings = Settings {
            source: source.to_owned(),
            platform: surface(source).unwrap_or_default().to_owned(),
            cwd: folder,
            model: text(params, "model").map(str::to_owned),
            toolsets: Tuple {
                items: tools.into_iter().collect(),
            },
            config_json: JsonText::new(config)?,
            request_json: JsonText::sorted(request)?,
            terminal_json: JsonText::new(terminal)?,
            credential_ref: None,
            config_secret_ref: None,
            editor_mcp_json: None,
            kanban_json: None,
            safe_mode: is_safe,
            ignore_user_config: is_bare,
            skills_prompt: None,
            coding_posture: is_coding,
            client_env_remote: client_env.is_some() && !self.is_local,
            client_env_json: client_env,
            client_env_rules_json: rules,
            edit_approval_policy: "ask".to_owned(),
        };
        Ok(record(POLICY, settings))
    }

    /// The environment of the shell of the client, and the rules that say which names may be there.
    async fn environment(
        &self,
        near: &Live<'_>,
        config: &Config,
    ) -> Step<(Option<String>, Option<String>)> {
        let Some(sent) = self.params.get("client_env") else {
            return Ok((None, None));
        };
        let text = |value: Value| json_dumps(&sorted(value)).map_err(|_| for_python());
        let rules = near.other("agent.session_client_env:client_env_rules");
        let named = json!({"local": self.is_local});
        let rules = rules
            .part_of_named("", [Plain(json!(config))], named)
            .await?;
        let clean = near.other("agent.session_client_env:normalise_client_env");
        let sent = match clean.call("", (Plain(sent.clone()), &rules)).await {
            Ok(Plain(sent)) => sent,
            Err(error) if error.is("builtins:ValueError") => {
                return refuse("client_env", error.text());
            }
            Err(error) => return Err(error),
        };
        let Plain(rules) = rules.field("").await?;
        Ok((Some(text(sent)?), Some(text(rules)?)))
    }

    /// What the client asked for, without its secrets. Each client of the chat can read it.
    async fn request(&self, near: &Live<'_>, private: Option<&Live<'_>>) -> Step<Config> {
        let mut request = self.params.clone();
        request.retain(|name, _| !["request_id", "api_key", "client_env"].contains(&name.as_str()));
        request.entry("source").or_insert_with(|| json!("cli"));
        if !request.contains_key("editor") {
            return Ok(request);
        }
        let request = near
            .other("builtins:dict")
            .part_of("", [Plain(json!(request))])
            .await?;
        let hide = "gateway.session_local_mcp:private_editor_request";
        near.function::<Value>(hide, (&request, private)).await?;
        plain_config(request.field("").await?)
    }
}
