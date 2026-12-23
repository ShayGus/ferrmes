//! The settings that a client reads, and the models that a person can choose.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    super::{
        picker::has,
        step::{Step, refusal},
    },
    Params, bound, check_names, file, home, in_profile, in_thread,
};
use crate::gateway::{
    python::{json_dumps, sorted},
    rules::{HermesError, Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_config:handlers", |call| {
        let client = Live::argument(&call, "connection");
        let all = [("config.get", GET), ("model.options", MODELS)];
        Ok(bound(&client, &all))
    }),
    function!(AUTHORIZE, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        let policy = check_reader(&client, &chat, &call.get("params")?).await;
        policy.map(|policy| json!(policy))
    }),
    function!("gateway.session_config:mcp_revision", |call| {
        let policy = Live::optional(&call, "policy");
        tools_mark(policy.as_ref(), call.get("cfg")?).await
    }),
    function!("gateway.session_config:_client_config", |call| {
        let any = Live::name(&call, "hermes_cli.config:redact_config_value");
        shown(&any, &call.get("cfg")?).await
    }),
    function!(GET, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        get(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(READ, |call| {
        let read = Read {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
            policy: Live::optional(&call, "policy"),
            agent: Live::optional(&call, "agent"),
        };
        let authority = Live::argument(&call, "authority");
        in_profile(&authority, read.value(&call.get::<String>("key")?)).await
    }),
    function!("gateway.session_config:session_voice_mode", |call| {
        let client = Live::argument(&call, "connection");
        voice(&client, &Live::argument(&call, "ref")).await
    }),
    function!("gateway.session_config:local_voice_enabled", |call| {
        let runner = Live::name(&call, RUNNER);
        is_voice_on(&runner, &call.get("session_id")?).await
    }),
    function!("gateway.session_config:set_local_voice_mode", |call| {
        let runner = Live::name(&call, RUNNER);
        let set = set_voice(&runner, &call.get("session_id")?, &call.get("mode")?).await;
        set.map(|is_set| is_set.then_some(true))
    }),
    function!(VOICE_CHANGED, |call| {
        let source = Live::optional(&call, "source");
        let any = Live::name(&call, "sys:modules");
        let stopped = async {
            if let Some(source) = source
                && call.get("mode") == Some(Value::from("off"))
            {
                stop_listening(&any, &source).await?;
            }
            Ok(Value::Null)
        };
        stopped.await
    }),
    function!("gateway.session_config:_voice", |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        voice_setting(&client, &chat).await
    }),
    function!("gateway.session_config:_fast", |call| {
        read_one(&call, "fast").await
    }),
    function!("gateway.session_config:_service_tier", |call| {
        read_one(&call, "service_tier").await
    }),
    function!("gateway.session_config:_reasoning", |call| {
        read_one(&call, "reasoning").await
    }),
    function!("gateway.session_config:_project", |call| {
        let policy = Live::optional(&call, "policy");
        let any = Live::name(&call, "tui_gateway.git_probe:branch");
        let (params, cfg): (Params, Value) = (call.get("params")?, call.get("cfg")?);
        project(&any, &params, policy.as_ref(), &cfg).await
    }),
    function!(MODELS, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        models(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(FIND_MODELS, |call| {
        let authority = Live::argument(&call, "authority");
        let policy = Live::optional(&call, "policy");
        let agent = Live::optional(&call, "agent");
        let find = async {
            let named =
                json!({"policy": policy, "session_requested": call.get::<bool>("has_chat")});
            let context = authority.other("hermes_cli.inventory:session_picker_context");
            let context = context.part_of_named("", [agent], named).await?;
            let build = authority.other("hermes_cli.inventory:build_model_options_payload");
            let flags = call.get("flags").unwrap_or_default();
            build.call_named::<Value>("", [context], flags).await
        };
        in_profile(&authority, find).await
    }),
];

const GET: &str = "gateway.session_config:config_get";
const READ: &str = "gateway.session_config:config_get.<locals>.read";
const MODELS: &str = "gateway.session_config:model_options";
const FIND_MODELS: &str = "gateway.session_config:model_options.<locals>.discover";
const AUTHORIZE: &str = "gateway.session_config:_authorize";
const VOICE_CHANGED: &str = "gateway.session_config:local_voice_transition";
/// The running gateway of this program, or none.
const RUNNER: &str = "gateway.run_api:_ACTIVE_RUNNER";
/// Another module of Hermes answers for these.
const OF_BUSY: [&str; 4] = ["busy", "verbose", "yolo", "show_reasoning"];

fn tiers<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_tui_config:{name}"))
}

/// The settings of the chat, or none for a request without a chat. A client of another profile is refused.
pub(super) async fn check_reader<'a>(
    client: &Live<'a>,
    chat: &Live<'a>,
    params: &Params,
) -> Step<Option<Live<'a>>> {
    let (authority, actor) = (client.part("authority").await?, client.part("actor").await?);
    let profile: Value = authority.field("profile_id").await?;
    if actor.field::<Value>("profile_id").await? != profile {
        return Err(refusal("profile_mismatch"));
    }
    if !has(&actor, "session:read").await? {
        return Err(refusal("permission_denied"));
    }
    let words = ["profile", "session_id"].map(|name| params.get(name));
    if words.into_iter().flatten().any(|word| !word.is_string()) {
        return Err(refusal("invalid_params"));
    }
    if let Some(name) = params.get("profile").filter(|name| is_true(name)) {
        let matches = "hermes_cli.profiles:profile_matches_home";
        let args = (name, home(&authority).await?);
        if !is_true(&client.function(matches, args).await?) {
            return Err(refusal("profile_mismatch"));
        }
    }
    let id: Value = chat.field("session_id").await?;
    if !is_true(&id) {
        return Ok(None);
    }
    let args = (&actor, chat, "session:read");
    authority.call::<Value>("authorize", args).await?;
    let live = authority.part_of("sessions.__getitem__", [id]).await?;
    let policy = client.other("gateway.session_policy:policy_for_source");
    let args = (
        authority.child("runner").await?,
        live.child("source").await?,
    );
    policy.make("", args).await
}

/// A mark that changes with the settings of the tool servers. A chat with fixed settings gets the mark of those.
async fn tools_mark(policy: Option<&Live<'_>>, cfg: Value) -> Step<String> {
    let cfg = match policy {
        Some(policy) => policy.call("config", ()).await?,
        None => cfg,
    };
    let get = |name: &str| cfg.get(name).cloned().unwrap_or_default();
    let of_tools = json!({
        "mcp": get("mcp"), "mcp_servers": get("mcp_servers"), "tools": get("tools"),
    });
    let text = json_dumps(&sorted(of_tools))
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    Ok(base16ct::lower::encode_string(&Sha256::digest(text))[..12].to_owned())
}

/// The settings that say how a client looks. All others can have a password in them.
async fn shown(any: &Live<'_>, cfg: &Params) -> Step<Value> {
    let mut part = cfg.clone();
    let names = [
        "display",
        "approvals",
        "paste_collapse_threshold",
        "paste_collapse_char_threshold",
    ];
    part.retain(|name, _| names.contains(&name.as_str()));
    let redact = any.other("hermes_cli.config:redact_config_value");
    let mut part: Params = redact.call("", [part]).await?;
    if let Some(display) = part.get("display").cloned() {
        part.insert("display".to_owned(), of_this_computer(any, &display).await?);
    }
    // The name of a key of the keyboard is no password, but the filter takes it for one.
    let voice = cfg.get("voice").and_then(Value::as_object);
    let mut voice = voice.cloned().unwrap_or_default();
    voice.retain(|name, _| ["record_key", "submit_mode", "auto_tts"].contains(&name.as_str()));
    part.insert("voice".to_owned(), voice.into());
    Ok(part.into())
}

/// The settings of the screen, with what a person set only for the programs of this computer.
async fn of_this_computer(any: &Live<'_>, display: &Value) -> Step<Value> {
    let local = "gateway.display_config:local_display_config";
    any.function(local, [display]).await
}

async fn get(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    check_names(params, &["session_id", "profile", "key", "cwd"])?;
    let Some(key) = params.get("key").and_then(Value::as_str) else {
        return Err(refusal("invalid_params"));
    };
    if OF_BUSY.contains(&key) {
        let busy = "gateway.session_busy_controls:busy_config";
        return client.function(busy, (client, chat, params)).await;
    }
    let check = client.other(AUTHORIZE);
    let policy = check.make("", (client, chat, params)).await?;
    let folder = params.get("cwd");
    if folder.is_some_and(|folder| key != "project" || !folder.is_string()) {
        return Err(refusal("invalid_params"));
    }
    if key == "voice" {
        return voice_setting(client, chat).await;
    }
    let authority = client.part("authority").await?;
    let known = json!({
        "authority": authority, "connection": client, "ref": chat, "params": params, "key": key, "policy": policy,
        "agent": agent(&authority, chat).await?,
    });
    let read = client.callback(READ, known, &[]).await?;
    in_thread(client, [read]).await
}

/// The agent of the chat, if it has one already.
async fn agent<'a>(authority: &Live<'a>, chat: &Live<'a>) -> Step<Option<Live<'a>>> {
    if !is_true(&chat.field("session_id").await?) {
        return Ok(None);
    }
    authority.make("agent", [chat]).await
}

/// One of the settings, for a test that asks for it alone.
async fn read_one(call: &crate::gateway::rules::Call, key: &str) -> Step<Value> {
    let read = Read {
        client: Live::argument(call, "connection"),
        chat: Live::argument(call, "ref"),
        params: Params::new(),
        policy: Live::optional(call, "policy"),
        agent: Live::optional(call, "agent"),
    };
    let cfg = call.get("cfg").unwrap_or_default();
    read.of(key, &cfg).await.map(Option::unwrap_or_default)
}

struct Read<'a> {
    client: Live<'a>,
    chat: Live<'a>,
    params: Params,
    /// The settings of the chat, if the request names one.
    policy: Option<Live<'a>>,
    agent: Option<Live<'a>>,
}

impl Read<'_> {
    async fn value(&self, key: &str) -> Step<Value> {
        let load = self.client.other("hermes_cli.config:load_config");
        let cfg: Value = load.call("", ()).await?;
        let found = self.of(key, &cfg).await?;
        found.ok_or_else(|| refusal("invalid_params"))
    }

    /// The setting with this name, or none when there is no such setting.
    async fn of(&self, key: &str, cfg: &Value) -> Step<Option<Value>> {
        let client = &self.client;
        let get = |name: &str, default: &str| {
            let value = cfg["display"].get(name).cloned();
            json!({"value": value.unwrap_or_else(|| default.into())})
        };
        let found = match key {
            "full" => {
                let authority = client.part("authority").await?;
                let path = file(&authority, "config.yaml").await?;
                // Without the defaults of the program, because a client has its own ones.
                let own = "hermes_cli.config_effective:load_user_config_effective";
                let own: Params = client.function(own, [path]).await?;
                json!({"config": shown(client, &own).await?})
            }
            "mtime" => {
                let authority = client.part("authority").await?;
                let path = file(&authority, "config.yaml").await?;
                let version = "hermes_cli.config_backend:config_version_or_none";
                let version = client.made_by(version, [path]).await?;
                let mark = "hermes_cli.config_backend:version_token";
                let mark: Value = client.function(mark, [version]).await?;
                let tools = tools_mark(self.policy.as_ref(), cfg.clone()).await?;
                json!({"mtime": mark, "mcp_rev": tools})
            }
            "reasoning" => self.effort(cfg).await?,
            "fast" => self.speed(cfg).await?,
            "service_tier" => self.tier().await?,
            "daybreak" => json!({"value": cfg["agent"]["daybreak"] == true}),
            "skin" => get("skin", "default"),
            "theme" => get("tui_theme", "auto"),
            "indicator" => {
                let default = client.other("hermes_constants:DEFAULT_INDICATOR_STYLE");
                get("tui_status_indicator", &default.field::<String>("").await?)
            }
            "details_mode" => get("details_mode", "collapsed"),
            "approvals.mode" | "approval_mode" => {
                let mode = "approval.context:_get_approval_mode";
                json!({"value": client.function::<Value>(mode, ()).await?})
            }
            "project" => project(client, &self.params, self.policy.as_ref(), cfg).await?,
            "profile" => {
                let home = home(&client.part("authority").await?).await?;
                let home: Value = client.function("builtins:str", [home]).await?;
                json!({"home": home, "display": home})
            }
            _ => return Ok(None),
        };
        Ok(Some(found))
    }

    async fn has_chat(&self) -> Step<bool> {
        Ok(is_true(&self.chat.field("session_id").await?))
    }

    /// How fast the next turn is.
    async fn speed(&self, cfg: &Value) -> Step<Value> {
        let client = &self.client;
        let tier: Value = if self.has_chat().await? {
            let tier = tiers(client, "current_tier");
            tier.call("", (client, &self.chat, &self.policy)).await?
        } else {
            let own = match &self.agent {
                Some(agent) => agent.known_field("service_tier").await?,
                None => None,
            };
            if let Some(own) = own.filter(is_true) {
                own
            } else {
                let parse = "agent.fast_mode:parse_service_tier";
                let tier = [&cfg["agent"]["service_tier"]];
                client.function(parse, tier).await?
            }
        };
        let speed = match tier.as_str() {
            Some("priority") => "fast",
            Some("ultrafast") => "ultrafast",
            _ => "normal",
        };
        Ok(json!({"value": speed}))
    }

    async fn tier(&self) -> Step<Value> {
        let client = &self.client;
        if !self.has_chat().await? {
            return Err(refusal("invalid_params"));
        }
        let args = (client, &self.chat, &self.policy);
        let tier: Value = tiers(client, "current_tier").call("", &args).await?;
        let word = "agent.fast_mode:service_tier_word";
        let word: Value = client.function(word, [tier]).await?;
        let options: Value = tiers(client, "service_tier_options")
            .call("", &args)
            .await?;
        Ok(json!({"value": word, "options": options}))
    }

    /// How much the next turn thinks, and whether the client shows it.
    async fn effort(&self, cfg: &Value) -> Step<Value> {
        let client = &self.client;
        let own = match &self.agent {
            Some(agent) => agent.known_field::<Value>("reasoning_config").await?,
            None => None,
        };
        let effort = match (own, &self.policy) {
            (Some(own), _) if own.is_object() => own,
            (_, Some(policy)) => {
                let authority = client.part("authority").await?;
                let id: Value = self.chat.field("session_id").await?;
                let live = authority.part_of("sessions.__getitem__", [id]).await?;
                let args = (
                    authority.child("runner").await?,
                    live.field::<Value>("route").await?,
                );
                policy.call("current_reasoning_config", args).await?
            }
            _ => {
                let resolve = "hermes_constants:resolve_reasoning_config";
                client.function(resolve, (cfg, "")).await?
            }
        };
        let value = if effort["enabled"] == false {
            "none".into()
        } else {
            effort
                .get("effort")
                .cloned()
                .unwrap_or_else(|| "medium".into())
        };
        let display = cfg.get("display").cloned().unwrap_or_default();
        let display = of_this_computer(client, &display).await?;
        let is_shown = display.get("show_reasoning").is_none_or(is_true);
        Ok(json!({"value": value, "display": if is_shown { "show" } else { "hide" }}))
    }
}

/// The folder of the chat and its branch.
async fn project(
    any: &Live<'_>,
    params: &Params,
    policy: Option<&Live<'_>>,
    cfg: &Value,
) -> Step<Value> {
    let wanted = params.get("cwd").filter(|folder| is_true(folder));
    let folder = match (wanted, policy) {
        (Some(wanted), _) => wanted.clone(),
        (None, Some(policy)) => policy.field("cwd").await?,
        (None, None) => cfg["terminal"]["cwd"].clone(),
    };
    let folder = if is_true(&folder) {
        folder
    } else {
        let own = any.other("agent.runtime_cwd:resolve_agent_cwd");
        let own = own.part_of("", ()).await?;
        any.function("builtins:str", [own]).await?
    };
    let branch: Value = any
        .function("tui_gateway.git_probe:branch", [&folder])
        .await?;
    Ok(json!({"cwd": folder, "branch": branch}))
}

// ---- Speaking and listening ----

/// What the runner has for the place of a chat: `off`, `voice_only` or `all`.
async fn mode_of(runner: &Live<'_>, source: &Live<'_>) -> Step<Value> {
    let key: Value = runner.call("_voice_key_for_source", [source]).await?;
    let mode: Value = match runner.child("_voice_mode").await? {
        Some(modes) => modes.call("get", (key, "off")).await?,
        None => "off".into(),
    };
    Ok(mode)
}

async fn voice(client: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    let authority = client.part("authority").await?;
    let id: Value = chat.field("session_id").await?;
    let live = authority.part_of("sessions.__getitem__", [id]).await?;
    match live.child("source").await? {
        Some(source) => mode_of(&authority.part("runner").await?, &source).await,
        // Nobody speaks in a chat that is only open for reading.
        None => Ok("off".into()),
    }
}

async fn voice_setting(client: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    if !is_true(&chat.field("session_id").await?) {
        return Err(refusal("invalid_params"));
    }
    Ok(json!({"value": voice(client, chat).await?}))
}

/// The running gateway and the open chat with this id, when this program has both.
async fn open_chat<'a>(runner: &Live<'a>, id: &Value) -> Step<Option<(Live<'a>, Live<'a>)>> {
    let Some(runner) = runner.child("").await? else {
        return Ok(None);
    };
    if id.as_str().is_none_or(str::is_empty) {
        return Ok(None);
    }
    let all = runner.other("gateway.session_authorities:all_authorities");
    let all = all.part_of("", [&runner]).await?;
    let all = runner.other("builtins:list").part_of("", [all]).await?;
    for index in 0..all.length().await? {
        let authority = all.part_of("__getitem__", [index]).await?;
        if let Some(sessions) = authority.child("sessions").await?
            && let Some(live) = sessions.make("get", [id]).await?
        {
            return Ok(Some((runner, live)));
        }
    }
    Ok(None)
}

/// Whether the gateway speaks in the chat. `null` means that this program does not have the chat.
async fn is_voice_on(runner: &Live<'_>, id: &Value) -> Step<Option<bool>> {
    let Some((runner, live)) = open_chat(runner, id).await? else {
        return Ok(None);
    };
    match live.child("source").await? {
        Some(source) => Ok(Some(mode_of(&runner, &source).await? != "off")),
        None => Ok(Some(false)),
    }
}

/// Whether this program has the chat, and so set the mode.
async fn set_voice(runner: &Live<'_>, id: &Value, mode: &Value) -> Step<bool> {
    let Some((runner, live)) = open_chat(runner, id).await? else {
        return Ok(false);
    };
    let source = live.child("source").await?;
    let key: Value = runner.call("_voice_key_for_source", [&source]).await?;
    let modes = runner.part("_voice_mode").await?;
    modes.call::<Value>("__setitem__", (key, mode)).await?;
    runner.call::<Value>("_save_voice_modes", ()).await?;
    let changed = runner.function::<Value>(VOICE_CHANGED, (source, mode));
    changed.await.map(|_| true)
}

/// The microphone of this chat stops. That of another chat goes on.
async fn stop_listening(modules: &Live<'_>, source: &Live<'_>) -> Step<()> {
    let Some(program) = modules.make("get", ["tui_gateway.server"]).await? else {
        return Ok(());
    };
    let app: Option<Value> = source.known_field("platform").await?;
    if app.as_ref().is_some_and(super::super::loose::is_local) {
        let id: Value = source.field("chat_id").await?;
        program
            .call::<Value>("_stop_session_voice_capture", [id])
            .await?;
    }
    Ok(())
}

// ---- The models ----

async fn models(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    let flags = [
        "explicit_only",
        "include_unconfigured",
        "refresh",
        "picker_usage",
    ];
    let is_flag = |name: &String| flags.contains(&name.as_str());
    let is_good = |(name, value): (&String, &Value)| {
        if is_flag(name) {
            value.is_boolean()
        } else {
            name == "profile" || name == "session_id"
        }
    };
    if !params.iter().all(is_good) {
        return Err(refusal("invalid_params"));
    }
    let check = client.other(AUTHORIZE);
    let policy = check.make("", (client, chat, params)).await?;
    let authority = client.part("authority").await?;
    let mut wanted = params.clone();
    wanted.retain(|name, _| is_flag(name));
    let known = json!({
        "authority": authority, "policy": policy, "agent": agent(&authority, chat).await?, "flags": wanted,
        "has_chat": is_true(&chat.field("session_id").await?),
    });
    let find = client.callback(FIND_MODELS, known, &[]).await?;
    in_thread(client, [find]).await
}
