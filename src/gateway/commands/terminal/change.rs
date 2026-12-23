//! A client changes a setting: one of its chat, or one of the profile in `config.yaml`.

use serde_json::{Value, json};

use super::{
    super::{
        loose::{Items, text, to_text},
        picker::has,
        step::{Step, except, is_a, new, refusal, wrong},
    },
    Params, bound, home, in_profile, in_thread, settings,
};
use crate::gateway::rules::{
    HermesError, Rule,
    live::Live,
    values::{Set, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_tui_config:handlers", |call| {
        let client = Live::argument(&call, "connection");
        Ok(bound(&client, &[("config.set", CHANGE)]))
    }),
    function!(CHANGE, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        change(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(OF_COMMAND, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        of_command(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(FLIP, |call| {
        let client = Live::argument(&call, "connection");
        let made = flip(&client, call.get("wanted")?).await;
        made.map(|made| json!(made))
    }),
    function!(ROUTE, |call| {
        let client = Live::argument(&call, "connection");
        let live = Live::argument(&call, "live");
        let find = async {
            let authority = client.part("authority").await?;
            let route: Value = live.field("route").await?;
            let find = authority.call::<Value>("runner._reasoning_route", [route]);
            in_profile(&authority, find).await
        };
        find.await
    }),
    function!(APPLY, |call| {
        let client = Live::argument(&call, "connection");
        let live = Live::argument(&call, "live");
        let (word, for_all): (Value, bool) = (call.get("value")?, call.get("for_all")?);
        let apply = async {
            let authority = client.part("authority").await?;
            let args = (live.field::<Value>("route").await?, "cli", word);
            let named = json!({"persist_global": for_all});
            let apply = "runner._apply_reasoning_selection";
            in_profile(
                &authority,
                authority.call_named::<Value>(apply, args, named),
            )
            .await
        };
        apply.await
    }),
    function!(CHECK, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        let params: Params = call.get("params")?;
        let check = async {
            let policy = settings::check_reader(&client, &chat, &params).await?;
            if !has(&client.part("actor").await?, "session:control").await? {
                return Err(refusal("permission_denied"));
            }
            Ok(json!(policy))
        };
        check.await
    }),
    function!(WRITE, |call| {
        let client = Live::argument(&call, "connection");
        write(&client, &Live::argument(&call, "edit")).await
    }),
    function!(OF_SCREEN, |call| {
        let cfg = Live::argument(&call, "cfg");
        let made = of_screen(&cfg, &call.get::<String>("key")?, &call.get("value")?).await;
        made.map(|made| json!(made))
    }),
    function!(SWITCH, |call| {
        let cfg = Live::argument(&call, "cfg");
        let made = switch(&cfg, &call.get::<String>("key")?, &call.get("value")?).await;
        made.map(|made| json!(made))
    }),
    function!("gateway.session_tui_config:_managed_refusal", |call| {
        Ok(json!(managed(&call.get::<String>("key")?)))
    }),
    function!(SHOW_SKIN, |call| {
        show_skin(&Live::argument(&call, "connection")).await
    })
    .in_step(),
    function!(FIND_SKIN, |call| {
        let found = find_skin(&Live::argument(&call, "connection")).await;
        found.map(|found| json!(found))
    }),
    function!(TIER, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        tier(&client, &chat, Live::optional(&call, "policy").as_ref()).await
    }),
    function!(SPEEDS, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        let policy = Live::optional(&call, "policy");
        let with_ultra = call.get("include_ultrafast").unwrap_or(true);
        let find = async {
            let authority = client.part("authority").await?;
            let find = speeds(&authority, &chat, policy.as_ref(), with_ultra);
            in_profile(&authority, find).await
        };
        find.await
    }),
    function!(PERSONA, |call| {
        let client = Live::argument(&call, "connection");
        persona(&client, &call.get("value")?).await
    }),
    function!(APPROVAL, |call| {
        let client = Live::argument(&call, "connection");
        approval(&client, &call.get("value")?).await
    }),
    function!(
        "gateway.session_tui_config:_publish_approval_mode",
        |call| {
            let client = Live::argument(&call, "connection");
            let mode: Value = call.get("mode")?;
            tell_approval(&client, &mode).await
        }
    ),
];

const CHANGE: &str = "gateway.session_tui_config:config_set";
const OF_COMMAND: &str = "gateway.session_tui_config:_set_command_setting";
const FLIP: &str = "gateway.session_tui_config:_set_command_setting.<locals>.flip";
const ROUTE: &str = "gateway.session_tui_config:_set_command_setting.<locals>.route";
const APPLY: &str = "gateway.session_tui_config:_set_command_setting.<locals>.apply";
const CHECK: &str = "gateway.session_tui_config:_authorize_write";
const WRITE: &str = "gateway.session_tui_config:_write_profile_config";
const OF_SCREEN: &str = "gateway.session_tui_config:_set_display";
const SWITCH: &str = "gateway.session_tui_config:_set_profile_leaf";
const SHOW_SKIN: &str = "gateway.session_tui_config:_broadcast_skin";
const FIND_SKIN: &str = "gateway.session_tui_config:_broadcast_skin.<locals>.resolve";
const TIER: &str = "gateway.session_tui_config:current_tier";
const SPEEDS: &str = "gateway.session_tui_config:service_tier_options";
const PERSONA: &str = "gateway.session_tui_config:_set_personality";
const APPROVAL: &str = "gateway.session_tui_config:_set_approval_mode";
/// Only one thread at a time changes `config.yaml`.
const LOCK: &str = "gateway.session_tui_config:_WRITE_LOCK";
const IS_MANAGED: &str = "hermes_cli.managed_scope:is_key_managed";
const IGNORED: &str = "hermes_cli.config_backend:ConfigIgnoredError";

/// Another module of Hermes answers for these.
const OF_CHAT: [&str; 6] = [
    "busy",
    "verbose",
    "yolo",
    "show_reasoning",
    "service_tier",
    "model",
];
/// The parts of an answer that a client can hide.
const PARTS: [&str; 4] = ["thinking", "tools", "subagents", "activity"];

/// What the client gets, and the settings that the change writes, such as `display.skin`.
type Change = Tuple<(Value, Tuple<Vec<String>>)>;

#[expect(
    clippy::unnecessary_wraps,
    reason = "each change ends with it, and the others can refuse"
)]
fn changed(result: Value, written: Vec<String>) -> Step<Change> {
    let items = (result, Tuple { items: written });
    Ok(Tuple { items })
}

/// The administrator of the computer set this one, and no program may write it.
fn managed(key: &str) -> HermesError {
    refusal("permission_denied")
        .with("field", key)
        .with("detail", "managed by your administrator")
}

/// `str(value).strip().lower()`, and an empty text for `None`.
fn word(value: &Value) -> String {
    if value.is_null() {
        return String::new();
    }
    crate::gateway::python::strip(&to_text(value)).to_lowercase()
}

fn on_or_off(word: &str) -> Option<bool> {
    match word {
        "on" | "true" | "yes" => Some(true),
        "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// The same, and also `1` and `0`.
fn yes_or_no(word: &str) -> Option<bool> {
    match word {
        "1" => Some(true),
        "0" => Some(false),
        word => on_or_off(word),
    }
}

fn is_approval(word: &str) -> bool {
    ["manual", "smart", "off"].contains(&word)
}

// ---- What a client can change ----

async fn change(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    let key = params.get("key").and_then(Value::as_str);
    if key == Some("reasoning") || key == Some("yolo") && params.contains_key("scope") {
        return client.function(OF_COMMAND, (client, chat, params)).await;
    }
    let Some(key) = key.filter(|key| !OF_CHAT.contains(key)) else {
        let busy = client.other("gateway.session_busy_controls:busy_config");
        let named = json!({"write": true});
        return busy.call_named("", (client, chat, params), named).await;
    };
    super::check_names(params, &["session_id", "profile", "key", "value"])?;
    let policy = client.made_by(CHECK, (client, chat, params)).await?;
    let value = params.get("value").cloned().unwrap_or_default();
    // A thread does the work, because it reads and writes files.
    let by = |name: &str, args: Value| {
        let args = [&[json!(client.other(name)), json!(client)], &[args][..]].concat();
        in_thread::<Value>(client, args)
    };
    let edit = |name: &str, key: &str| {
        let named = json!({"key": key, "value": value});
        new("functools:partial", [client.other(name)], named)
    };
    let mut result: Value = match key {
        "fast" => return speed(client, chat, policy.as_ref(), &value).await,
        "personality" => return by(PERSONA, value).await,
        "approvals.mode" | "approval_mode" => {
            let result = by(APPROVAL, value.clone()).await?;
            // Without a word the client only reads the setting.
            if !word(&value).is_empty() {
                tell_approval(client, &result["value"]).await?;
            }
            return Ok(result);
        }
        "display.message_reactions"
        | "display.in_app_tips"
        | "display.in_app_tours"
        | "voice.voice_chat_mode" => by(WRITE, edit(SWITCH, key)).await?,
        "daybreak" => by(WRITE, edit(SWITCH, "agent.daybreak")).await?,
        _ => by(WRITE, edit(OF_SCREEN, key)).await?,
    };
    let id: Value = chat.field("session_id").await?;
    if key == "focus"
        && is_true(&id)
        && let Some(mode) = result.get("tool_progress")
    {
        let live = client.part_of("authority.sessions.__getitem__", [id]);
        live.await?.set("tool_progress_mode", mode).await?;
    }
    if key == "skin" {
        client.function::<Value>(SHOW_SKIN, [client]).await?;
    }
    result["key"] = key.into();
    Ok(result)
}

// ---- The file of the profile ----

/// Changes `config.yaml` as a person wrote it, without the defaults. A change that writes one of the settings of the
/// administrator is refused, also when the file has the same value already.
async fn write(client: &Live<'_>, edit: &Live<'_>) -> Step<Value> {
    let work = async {
        let path = client
            .made_by("hermes_cli.config:get_config_path", ())
            .await?;
        let read = client.other("hermes_cli.config:read_user_config_raw");
        let cfg = match except(read.part_of("", [&path]).await)? {
            Ok(cfg) => cfg,
            // Hermes cannot read the file, so it does not write over it.
            Err(error) => return Err(refusal("storage_unavailable").because(&error)),
        };
        let before = client.made_by("copy:deepcopy", [&cfg]).await?;
        let made: Tuple<(Value, Items<String>)> = edit.call("", [&cfg]).await?;
        let (result, written) = made.items;
        let keys = client.other("hermes_cli.managed_scope:managed_config_keys");
        let keys = keys.part_of("", ()).await?;
        let own: Set<String> = keys.call("intersection", [written.into_vec()]).await?;
        if let Some(key) = own.items.iter().min() {
            return Err(managed(key));
        }
        if client.function("operator:ne", (&cfg, before)).await? {
            let replace = "hermes_cli.config:atomic_config_replace";
            let replaced = client.function::<Value>(replace, (path, &cfg)).await;
            if let Err(error) = except(replaced)? {
                let refused = if is_a(client, &error, &[IGNORED]).await? {
                    let refused = refusal("permission_denied").with("field", "config");
                    refused.with("detail", error.text())
                } else {
                    refusal("storage_unavailable")
                };
                return Err(refused.because(&error));
            }
        }
        Ok(result)
    };
    alone(client, work).await
}

/// Does the work for the profile, while no other thread changes its file.
async fn alone<T>(client: &Live<'_>, work: impl Future<Output = Step<T>>) -> Step<T> {
    let lock = client.other(LOCK);
    in_profile(&client.part("authority").await?, lock.hold("", work)).await
}

/// The dictionary with this name in another one. A new one takes the place of another kind of value.
async fn section<'a>(cfg: &Live<'a>, name: &str) -> Step<(Live<'a>, Value)> {
    let known: Value = cfg.call("get", [name]).await?;
    let is_dict = match cfg.make("get", [name]).await? {
        Some(known) => known.is_one_of(&["builtins:dict"]).await?,
        None => false,
    };
    if !is_dict {
        let empty = new("builtins:dict", (), json!({}));
        cfg.call::<Value>("__setitem__", (name, empty)).await?;
    }
    let known = if is_dict { known } else { Value::Null };
    Ok((cfg.part_of("__getitem__", [name]).await?, known))
}

/// One setting that is on or off, in any part of the file.
async fn switch(cfg: &Live<'_>, key: &str, value: &Value) -> Step<Change> {
    let new = if key == "voice.voice_chat_mode" {
        let clean = "speech.voice.live_engines:normalize_voice_chat_mode";
        cfg.function(clean, [value]).await?
    } else {
        json!(yes_or_no(&word(value)))
    };
    if new.is_null() {
        return Err(refusal("invalid_params"));
    }
    let (part, name) = key.split_once('.').unwrap_or_default();
    let (part, _) = section(cfg, part).await?;
    part.call::<Value>("__setitem__", (name, &new)).await?;
    changed(json!({"value": new}), vec![key.to_owned()])
}

/// One setting of the screen, in the part `display` of the file.
async fn of_screen(cfg: &Live<'_>, key: &str, value: &Value) -> Step<Change> {
    let (display, known) = section(cfg, "display").await?;
    let word = word(value);
    let refused = || refusal("invalid_params");
    let set = |name: &'static str, value: Value| {
        let display = &display;
        async move { display.call::<Value>("__setitem__", (name, value)).await }
    };
    if let Some((name, new)) = toggled(cfg, &known, key, &word).await? {
        let new = new.ok_or_else(refused)?;
        let shown = match &new {
            Value::Bool(true) => "on".into(),
            Value::Bool(false) => "off".into(),
            new => new.clone(),
        };
        set(name, new).await?;
        return changed(json!({"value": shown}), vec![format!("display.{name}")]);
    }
    let is_shown = |word: &str| ["hidden", "collapsed", "expanded"].contains(&word);
    let (name, new, is_good) = match key {
        "theme" => (
            "tui_theme",
            word.clone(),
            ["auto", "light", "dark"].contains(&word.as_str()),
        ),
        "indicator" => {
            let known = cfg.other("hermes_constants:INDICATOR_STYLES");
            let is_known = known.call("__contains__", [&word]).await?;
            ("tui_status_indicator", word.clone(), is_known)
        }
        "details_mode" => ("details_mode", word.clone(), is_shown(&word)),
        "skin" => {
            let name = super::super::loose::clean(value);
            let is_name = !name.is_empty();
            ("skin", name, is_name)
        }
        "focus" => return focus(&display, &known, &word).await,
        _ => {
            let Some(part) = key.strip_prefix("details_mode.") else {
                return Err(refused());
            };
            if !PARTS.contains(&part) || !word.is_empty() && !is_shown(&word) {
                return Err(refused());
            }
            let (parts, _) = section(&display, "sections").await?;
            // An empty word takes it away, and the client has its own default.
            if word.is_empty() {
                parts.call::<Value>("pop", (part, Value::Null)).await?;
            } else {
                parts.call::<Value>("__setitem__", (part, &word)).await?;
            }
            let written = vec![format!("display.sections.{part}")];
            return changed(json!({"value": word}), written);
        }
    };
    if !is_good {
        return Err(refused());
    }
    set(name, new.clone().into()).await?;
    let mut written = vec![format!("display.{name}")];
    if name == "details_mode" {
        let (parts, _) = section(&display, "sections").await?;
        let all: Params = PARTS
            .map(|part| (part.to_owned(), json!(new)))
            .into_iter()
            .collect();
        parts.call::<Value>("update", [all]).await?;
        written.extend(PARTS.map(|part| format!("display.sections.{part}")));
    }
    changed(json!({"value": new}), written)
}

/// The name of the setting and its new value, for the settings that go to the next value without a word. The value is
/// `None` for a word that nobody knows. All other settings give `None`.
async fn toggled(
    any: &Live<'_>,
    known: &Value,
    key: &str,
    word: &str,
) -> Step<Option<(&'static str, Option<Value>)>> {
    let is_next = matches!(word, "" | "toggle");
    let other = |name: &str| !known.get(name).is_some_and(is_true);
    let flag = |name: &'static str, word: Option<bool>| {
        let new = if is_next { Some(other(name)) } else { word };
        (name, new.map(Value::from))
    };
    Ok(Some(match key {
        "density" => {
            let word = on_or_off(word).filter(|_| matches!(word, "on" | "off"));
            flag("tui_compact", word)
        }
        "battery" => flag("battery", on_or_off(word)),
        "timestamps" => flag("timestamps", on_or_off(word)),
        "statusbar" => {
            let now = known.get("tui_statusbar");
            let is_off = now.is_some_and(|now| {
                *now == false || super::super::loose::clean(now).to_lowercase() == "off"
            });
            let new = match word {
                "" | "toggle" if is_off => Some("top"),
                "" | "toggle" => Some("off"),
                "on" => Some("top"),
                "off" | "top" | "bottom" => Some(word),
                _ => None,
            };
            ("tui_statusbar", new.map(Value::from))
        }
        "mouse" => {
            let new = if is_next {
                let now = "tui_gateway.agent_factory:_display_mouse_tracking";
                let known = if known.is_null() {
                    json!({})
                } else {
                    known.clone()
                };
                let now: Value = any.function(now, [known]).await?;
                Some(if now == "off" { "all" } else { "off" }.into())
            } else {
                let names = "tui_gateway.agent_factory:_MOUSE_TRACKING_ALIASES";
                let names: Params = any.other(names).field("").await?;
                names.get(word).cloned()
            };
            ("mouse_tracking", new)
        }
        _ => return Ok(None),
    }))
}

/// The client shows only the question and the answer. The mode from before comes back at the end.
async fn focus(display: &Live<'_>, known: &Value, word: &str) -> Step<Change> {
    let clean = async |mode: Value| -> Step<Value> {
        let clean = "hermes_cli.focus_view:normalize_tool_progress_mode";
        display.function(clean, [mode]).await
    };
    let get = |name: &str| known.get(name).filter(|value| is_true(value)).cloned();
    let is_on = get("focus_view").is_some();
    let now = known.get("tool_progress").cloned();
    let now = clean(now.unwrap_or_else(|| "all".into())).await?;
    let read = "hermes_cli.focus_view:resolve_focus_arg";
    let wanted: Tuple<(String, Option<bool>)> = display.function(read, (word, is_on)).await?;
    let (action, wanted) = wanted.items;
    let text = |is_on| if is_on { "on" } else { "off" };
    if action == "usage" {
        return Err(refusal("invalid_params"));
    }
    let Some(wanted) = wanted.filter(|_| action != "status") else {
        let result = json!({"value": text(is_on), "tool_progress": now});
        return changed(result, Vec::new());
    };
    let mut written = vec![
        "display.tool_progress".to_owned(),
        "display.focus_view".to_owned(),
    ];
    let saved = get("focus_saved_tool_progress");
    let mut new = Params::new();
    let mode = if wanted {
        written.push("display.focus_saved_tool_progress".to_owned());
        let saved = clean(saved.filter(|_| is_on).unwrap_or(now)).await?;
        new.insert("focus_saved_tool_progress".to_owned(), saved);
        let off = "hermes_cli.focus_view:FOCUS_TOOL_PROGRESS_MODE";
        display.other(off).field("").await?
    } else {
        clean(saved.unwrap_or_else(|| "all".into())).await?
    };
    new.insert("tool_progress".to_owned(), mode.clone());
    new.insert("focus_view".to_owned(), wanted.into());
    display.call::<Value>("update", [new]).await?;
    changed(
        json!({"value": text(wanted), "tool_progress": mode}),
        written,
    )
}

// ---- The colours ----

/// Each client of the profile gets its new colours.
async fn show_skin(client: &Live<'_>) -> Step<Value> {
    let authority = client.part("authority").await?;
    let find = client.callback(FIND_SKIN, json!({"connection": client}), &[]);
    let found: Tuple<(Value, Value)> = in_thread(client, [find.await?]).await?;
    let (skin, name) = found.items;
    let mut tagged = skin.clone();
    if is_true(&tagged)
        && let Some(tagged) = tagged.as_object_mut()
    {
        tagged.insert("profile".to_owned(), name);
    }
    let sessions = authority.part("sessions").await?;
    let ids: Vec<Value> = sessions.function("builtins:list", [&sessions]).await?;
    for id in ids {
        let Some(live) = sessions.make("get", [&id]).await? else {
            continue;
        };
        if live.part("subscribers").await?.is_true().await? {
            let named = json!({"event_type": "skin.changed"});
            let publish = "event_stream.publish";
            live.call_named::<Value>(publish, (id, &tagged), named)
                .await?;
        }
    }
    if let Some(program) = terminal_program(client).await? {
        let args = (home(&authority).await?, skin);
        program
            .call::<Value>("_broadcast_profile_skin", args)
            .await?;
    }
    Ok(Value::Null)
}

/// The module that serves a terminal without a chat, when this program has it.
async fn terminal_program<'a>(any: &Live<'a>) -> Step<Option<Live<'a>>> {
    let modules = any.other("sys:modules");
    modules.make("get", ["tui_gateway.server"]).await
}

/// The colours of the profile, and its name.
async fn find_skin(client: &Live<'_>) -> Step<Tuple<(Value, Value)>> {
    let authority = client.part("authority").await?;
    let find = async {
        let home = home(&authority).await?;
        let cfg = client.made_by("hermes_cli.config:load_config", ()).await?;
        let skin = "tui_gateway.change_watcher:skin_payload";
        let skin: Value = client.function(skin, [cfg]).await?;
        let name: Value = if let Some(program) = terminal_program(client).await? {
            // The program must not tell its own terminals about this change again.
            program.call::<Value>("_note_skin_broadcast", ()).await?;
            let start = program.make("_launch_home", ()).await?;
            let name = "_profile_name_for_watched_home";
            program.call(name, (home, start)).await?
        } else {
            let name = "hermes_constants:profile_name_for_home";
            let name: Value = client.function(name, [home]).await?;
            Some(name)
                .filter(is_true)
                .unwrap_or_else(|| "default".into())
        };
        Ok(Tuple {
            items: (skin, name),
        })
    };
    in_profile(&authority, find).await
}

// ---- The speed ----

/// The speed of the next turn: that of the chat, or else that of the profile.
async fn tier(client: &Live<'_>, chat: &Live<'_>, policy: Option<&Live<'_>>) -> Step<Value> {
    let authority = client.part("authority").await?;
    let runner = authority.part("runner").await?;
    let id: Value = chat.field("session_id").await?;
    let live = authority.part_of("sessions.__getitem__", [id]).await?;
    let route: Value = live.field("route").await?;
    if let Some(policy) = policy {
        let args = (runner, route);
        return policy.call("current_service_tier", args).await;
    }
    let named = json!({"source": live.child("source").await?, "session_key": route});
    let tier = "_resolve_session_service_tier";
    runner.call_named(tier, (), named).await
}

fn is_static(tier: &Value) -> bool {
    matches!(tier.as_str(), Some("priority" | "ultrafast"))
}

/// The speeds that the model of the chat has.
async fn speeds(
    authority: &Live<'_>,
    chat: &Live<'_>,
    policy: Option<&Live<'_>>,
    with_ultra: bool,
) -> Step<Vec<&'static str>> {
    let agent = authority.make("agent", [chat]).await?;
    let of_agent = async |name: &str| -> Step<Option<Value>> {
        let value = match &agent {
            Some(agent) => agent.known_field(name).await?,
            None => None,
        };
        Ok(value.filter(is_true))
    };
    let mut route = Value::Null;
    let mut model = Value::Null;
    let mut key = Value::Null;
    let mut follows = false;
    if let Some(policy) = policy {
        let named = json!({"secrets": false});
        let found = policy
            .part_of_named("effective", [authority], named)
            .await?;
        let config = found.part_of("__getitem__", [0]).await?;
        model = found.value(1).await?;
        route = config.call("get", ["model"]).await?;
        follows = is_true(&policy.field("follows_profile").await?);
        if follows {
            let find = "gateway.session_policy:route_launch_key";
            key = authority
                .function(find, (authority, policy, config))
                .await?;
            if !is_true(&key) {
                key = route["api_key"].clone();
            }
        }
    }
    let (mut provider, mut url) = (route["provider"].clone(), route["base_url"].clone());
    if !follows {
        model = of_agent("model").await?.unwrap_or(model);
        provider = of_agent("provider").await?.unwrap_or(provider);
        url = of_agent("base_url").await?.unwrap_or(url);
        key = of_agent("api_key").await?.unwrap_or_default();
    }
    let mut named = json!({"provider": provider, "base_url": url});
    if !is_true(&model) {
        return Ok(Vec::new());
    }
    let fast = authority.other("hermes_cli.models:resolve_fast_mode_overrides");
    let fast: Value = fast.call_named("", [&model], named.clone()).await?;
    if fast.is_null() {
        return Ok(Vec::new());
    }
    let mut speeds = vec!["normal", "fast", "auto", "cold"];
    if with_ultra {
        named["access_token"] = key;
        let is_offered = authority.other("agent.codex_service_tiers:ultrafast_offered");
        if is_true(&is_offered.call_named("", [model], named).await?) {
            speeds.push("ultrafast");
        }
    }
    Ok(speeds)
}

/// `/fast` of a chat. The settings of the profile stay as they are.
async fn speed(
    client: &Live<'_>,
    chat: &Live<'_>,
    policy: Option<&Live<'_>>,
    value: &Value,
) -> Step<Value> {
    let id: Value = chat.field("session_id").await?;
    if !is_true(&id) {
        return Err(refusal("invalid_params"));
    }
    let name_of = async |tier: &Value| -> Step<Value> {
        let name = "agent.fast_mode:service_tier_word";
        client.function(name, [tier]).await
    };
    let now: Value = client.function(TIER, (client, chat, policy)).await?;
    let mut wanted = word(value);
    if wanted == "status" {
        return Ok(json!({"key": "fast", "value": name_of(&now).await?}));
    }
    if matches!(wanted.as_str(), "" | "toggle") {
        wanted = String::from(if is_static(&now) { "normal" } else { "fast" });
    }
    let read = "agent.fast_mode:parse_exact_service_tier";
    let tier: Value = match client.function(read, [&wanted]).await {
        Err(error) if is_a(client, &error, &["builtins:ValueError"]).await? => {
            return Err(refusal("invalid_params"));
        }
        tier => tier?,
    };
    let tier = if is_true(&tier) { tier } else { Value::Null };
    let name = name_of(&tier).await?;
    if is_static(&tier) {
        let named = json!({"include_ultrafast": tier == "ultrafast"});
        let args = (client.other(SPEEDS), client, chat, policy);
        let thread = client.other("asyncio:to_thread");
        let known: Vec<Value> = thread.call_named("", args, named).await?;
        if !known.contains(&name) {
            return Err(refusal("fast_unavailable"));
        }
    }
    let set = "gateway.session_busy_controls:service_tier_config";
    let params = json!({"session_id": id, "value": wanted});
    client
        .function::<Value>(set, (client, chat, params))
        .await?;
    Ok(json!({"key": "fast", "value": name}))
}

// ---- The personality, and how often the agent asks ----

/// `/personality`. All chats of the profile have it from their next turn on.
async fn persona(client: &Live<'_>, value: &Value) -> Step<Value> {
    let name = text(value);
    let work = async {
        let key = "display.personality";
        if is_true(&client.function(IS_MANAGED, [key]).await?) {
            return Err(managed(key));
        }
        let find = client.other("hermes_cli.personality:resolve_personality");
        let cfg = client.made_by("hermes_cli.config:load_config", ()).await?;
        let found: Tuple<(Value, Value)> = match find.call("", (&name, cfg)).await {
            Err(error) if is_a(client, &error, &["builtins:ValueError"]).await? => {
                return Err(refusal("unknown_personality").because(&error));
            }
            found => found?,
        };
        let save = "hermes_cli.personality:persist_personality";
        if !is_true(&client.function(save, [found.items.0]).await?) {
            return Err(refusal("storage_unavailable"));
        }
        Ok(())
    };
    alone(client, work).await?;
    let name = if name.is_empty() { "none" } else { &name };
    Ok(json!({"key": "personality", "value": name, "history_reset": false}))
}

/// `/approvals`. Without a word it only reads the mode.
async fn approval(client: &Live<'_>, value: &Value) -> Step<Value> {
    let word = word(value);
    let run = async {
        let run = client.other("hermes_cli.approval_mode:run_approval_mode_command");
        let word = Some(&word).filter(|word| !word.is_empty());
        run.part_of("", [word]).await
    };
    let result = alone(client, run).await?;
    if is_true(&result.field("ok").await?) {
        let mode: Value = result.field("mode").await?;
        return Ok(json!({"key": "approvals.mode", "value": mode}));
    }
    if !is_approval(&word) {
        return Err(refusal("invalid_params"));
    }
    if is_true(&client.function(IS_MANAGED, ["approvals.mode"]).await?) {
        return Err(managed("approvals.mode"));
    }
    Err(refusal("storage_unavailable"))
}

/// The gateway changed the mode itself, so it tells the clients now.
async fn tell_approval(client: &Live<'_>, mode: &Value) -> Step<Value> {
    let authority = client.part("authority").await?;
    let note = "gateway.session_approval_mode:note_approval_mode";
    client.function::<Value>(note, (&authority, mode)).await?;
    let publish = "gateway.session_approval_mode:publish_approval_mode";
    client.function(publish, [&authority]).await
}

// ---- The settings that a command has ----

/// A setting that a command has too, such as `/reasoning`. Both use the same code.
async fn of_command(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    let known = ["session_id", "profile", "key", "value", "scope"];
    super::check_names(params, &known)?;
    let id: Value = chat.field("session_id").await?;
    let scope = params.get("scope").cloned();
    let scope = scope.unwrap_or_else(|| "session".into());
    if !is_true(&id) || scope != "session" && scope != "global" {
        return Err(refusal("invalid_params"));
    }
    client
        .function::<Value>(CHECK, (client, chat, params))
        .await?;
    let authority = client.part("authority").await?;
    let args = (client.part("actor").await?, chat, "session:control");
    authority.call::<Value>("authorize", args).await?;
    let wanted = word(params.get("value").unwrap_or(&Value::Null));
    let for_all = scope == "global";
    let is_ignored = "hermes_cli.config_backend:user_config_ignored";
    if for_all && is_true(&client.function(is_ignored, ()).await?) {
        let why = new(IGNORED, (), json!({}));
        let why: Value = client.function("builtins:str", [why]).await?;
        let refused = refusal("permission_denied").with("field", "config");
        return Err(refused.with("detail", why));
    }
    if params["key"] == "yolo" {
        let new = yes_or_no(&wanted);
        if !for_all || new.is_none() && !matches!(wanted.as_str(), "" | "toggle") {
            return Err(refusal("invalid_params"));
        }
        let known = json!({"connection": client, "wanted": new});
        let flip = client.callback(FLIP, known, &[]).await?;
        let made: Tuple<(bool, Value)> = in_thread(client, [flip]).await?;
        let (is_on, written) = made.items;
        tell_approval(client, &written["value"]).await?;
        let value = if is_on { "1" } else { "0" };
        return Ok(json!({"key": "yolo", "value": value, "scope": "global"}));
    }
    think(client, chat, &id, &wanted, for_all).await
}

/// The agent asks for nothing more, or it asks each time. Without a wanted state it goes to the other one.
async fn flip(client: &Live<'_>, wanted: Option<bool>) -> Step<Tuple<(bool, Value)>> {
    let is_on = if let Some(wanted) = wanted {
        wanted
    } else {
        let mode = client.other("approval.context:_get_approval_mode");
        let authority = client.part("authority").await?;
        in_profile(&authority, mode.call::<Value>("", ())).await? != "off"
    };
    let mode = if is_on { "off" } else { "manual" };
    let written = client.function::<Value>(APPROVAL, (client, mode)).await?;
    Ok(Tuple {
        items: (is_on, written),
    })
}

/// `/reasoning`: how much the agent thinks, or whether the client shows it.
async fn think(
    client: &Live<'_>,
    chat: &Live<'_>,
    id: &Value,
    wanted: &str,
    for_all: bool,
) -> Step<Value> {
    let shown = match wanted {
        "show" | "on" => Some("show"),
        "hide" | "off" => Some("hide"),
        _ => None,
    };
    let level = "hermes_constants:parse_reasoning_effort";
    let level: Value = client.function(level, [wanted]).await?;
    if wanted.is_empty() || shown.is_none() && wanted != "reset" && level.is_null() {
        return Err(refusal("invalid_params"));
    }
    let key = "agent.reasoning_effort";
    if for_all && !level.is_null() {
        // Before the chat has the new level: a level for all chats can still be refused here.
        let args = (client.other(IS_MANAGED), key);
        if is_true(&in_thread(client, args).await?) {
            return Err(managed(key));
        }
    }
    let live = client
        .part_of("authority.sessions.__getitem__", [id])
        .await?;
    let mut known = json!({"connection": client, "live": live});
    let lasts = "hermes_cli.reasoning_persistent:is_persistent";
    if is_true(&client.function(lasts, [wanted]).await?) {
        let route = client.callback(ROUTE, known.clone(), &[]).await?;
        let route: Tuple<(Value, Value, Value, Value)> = in_thread(client, [route]).await?;
        let (provider, model, mode, url) = route.items;
        let refused = "hermes_cli.reasoning_persistent:persistent_rejection";
        let args = (wanted, provider, model, url, mode);
        let refused: Value = client.function(refused, args).await?;
        if !refused.is_null() {
            return Err(wrong("value").with("detail", refused));
        }
    }
    let commit = "gateway.session_setting_commands:commit_reasoning_command";
    let args = (
        client.part("authority").await?,
        client.part("actor").await?,
        chat,
        wanted,
        for_all,
    );
    client.function::<Value>(commit, args).await?;
    known["value"] = wanted.into();
    known["for_all"] = for_all.into();
    let apply = client.callback(APPLY, known, &[]).await?;
    in_thread::<Value>(client, [apply]).await?;
    let scope = if for_all { "global" } else { "session" };
    Ok(json!({"key": "reasoning", "value": shown.unwrap_or(wanted), "scope": scope}))
}
