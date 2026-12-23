//! `/reasoning` and `/fast`: how long the model thinks, whether the person sees that, and how fast the provider works.

use serde_json::{Map, Value, json};

use super::{
    agents::{change_setting, settings_file},
    command::{Place, text},
    loose::{Items, dict, text as text_of},
    model::{has_method, in_home, only_for_opener},
    step::{Step, except},
    switch::home_of,
};
use crate::gateway::{
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._save_gateway_config_key",
        |call| {
            let any = Live::argument(&call, "self");
            let path: String = call.get("key_path")?;
            save(&any, &path, call.get("value")?).await
        }
    ),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._reasoning_route",
        |call| {
            let gateway = Live::argument(&call, "self");
            let items = route(&gateway, &call.get("session_key")?).await;
            items.map(|route| json!({"$tuple": route}))
        }
    ),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._apply_reasoning_selection",
        |call| {
            let level: Option<String> = call.get("value")?;
            let chat = Chat {
                gateway: Live::argument(&call, "self"),
                key: call.get("session_key")?,
                is_global: is_true(&call.get("persist_global")?),
            };
            let known = call.get("resolved_route")?;
            let app: String = call.get("platform_key")?;
            chat.think(&app, &level.unwrap_or_default(), known).await
        }
    ),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._try_send_choice_picker",
        |call| {
            let place = Place::of_event(&call).await?;
            let named = json!({
                "title": call.get::<Value>("title")?, "choices": call.get::<Value>("choices")?,
                "session_key": call.get::<Value>("session_key")?,
            });
            show_buttons(&place, named).await
        }
    )
    .in_step(),
    command!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_reasoning_command",
        reasoning
    ),
    function!(ON_LEVEL, |call| {
        let gateway = Live::argument(&call, "self");
        let args: [Value; 3] = [
            call.get("session_key")?,
            call.get("platform_key")?,
            call.get("value")?,
        ];
        let named = json!({"persist_global": call.get::<Value>("persist_global")?});
        let home = Live::optional(&call, "profile_home");
        let apply = gateway.call_named::<Value>("_apply_reasoning_selection", args, named);
        in_home(&gateway, home.as_ref(), apply).await
    })
    .in_step(),
    command!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_fast_command",
        fast
    ),
    function!(ON_SPEED, |call| {
        let chat = Chat {
            gateway: Live::argument(&call, "self"),
            key: call.get("session_key")?,
            is_global: is_true(&call.get("persist_global")?),
        };
        chat.hurry(&call.get::<String>("value")?).await
    })
    .in_step(),
];

/// The functions that an app calls when the person taps on a choice.
const ON_LEVEL: &str = "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_reasoning_command.<locals>._on_reasoning_choice";
const ON_SPEED: &str = "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_fast_command.<locals>._on_fast_choice";

/// Saves one setting, such as `agent.reasoning_effort`. It is `false` when that did not work.
async fn save(any: &Live<'_>, path: &str, value: Value) -> Step<bool> {
    let names: Vec<_> = path.split('.').collect();
    let file = settings_file(any).await?;
    let saved = change_setting(any, &file, &names, value).await;
    if let Err(error) = except(saved)? {
        tracing::error!("Failed to save config key {path}: {}", error.text());
        return Ok(false);
    }
    Ok(true)
}

/// The model that the person chose for the chat, with its provider.
async fn choice(gateway: &Live<'_>, key: &Value) -> Step<Option<Value>> {
    match gateway.child("_session_model_overrides").await? {
        Some(all) if all.is_true().await? => all.call("get", [key]).await,
        _ => Ok(None),
    }
}

/// The provider, the model, the kind of its API and its address for the next message of the chat.
async fn route(gateway: &Live<'_>, key: &Value) -> Step<[Value; 4]> {
    let own = choice(gateway, key).await?;
    let own = own.as_ref().and_then(dict).filter(|own| !own.is_empty());
    let file: Option<Value> = gateway.known_field("config_path").await?;
    let settings = gateway
        .other("gateway.run:_load_gateway_config")
        .call_named::<Value>("", (), json!({"config_path": file}))
        .await;
    let settings = except(settings)?.unwrap_or_default();
    let empty = Map::new();
    let settings = settings.get("model").and_then(dict).unwrap_or(&empty);
    let find = |all: &Map<String, Value>, name: &str| all.get(name).cloned().filter(is_true);
    let own_part = |name: &str| own.and_then(|own| find(own, name));
    let setting = |name: &str| settings.get(name).cloned().unwrap_or_default();
    let mode = if let Some(mode) = own_part("api_mode") {
        mode
    } else {
        let find = "hermes_cli.codex_runtime_switch:get_current_runtime";
        gateway.function(find, [json!({"model": settings})]).await?
    };
    let default = || find(settings, "default").unwrap_or_else(|| setting("model"));
    Ok([
        own_part("provider").unwrap_or_else(|| setting("provider")),
        own_part("model").unwrap_or_else(default),
        mode,
        match own {
            Some(own) => own.get("base_url").cloned().unwrap_or_default(),
            None => setting("base_url"),
        },
    ])
}

/// The chat that a choice counts for.
struct Chat<'a> {
    gateway: Live<'a>,
    key: Value,
    /// Whether the choice also goes into the settings, for all new chats.
    is_global: bool,
}

impl<'a> Chat<'a> {
    async fn text(&self, key: &str, values: Value) -> Step<String> {
        text(&self.gateway, key, values).await
    }

    /// The chat of the terminal with this key. It keeps the settings of its start, so it must get the choice too.
    async fn live(&self) -> Step<Option<Live<'a>>> {
        let find = "gateway.session_setting_commands:local_live_for_route";
        self.gateway.made_by(find, (&self.gateway, &self.key)).await
    }

    async fn drop_agent(&self) -> Step<()> {
        let drop = "_evict_cached_agent";
        self.gateway.call::<Value>(drop, [&self.key]).await?;
        Ok(())
    }

    async fn save(&self, path: &str, value: Value) -> Step<bool> {
        let saved: Value = self
            .gateway
            .call("_save_gateway_config_key", (path, value))
            .await?;
        Ok(is_true(&saved))
    }

    /// Keeps the level for this chat. `None` drops it, so that the setting counts.
    async fn set_level(&self, level: Option<&Value>) -> Step<()> {
        let set = "_set_session_reasoning_override";
        self.gateway.call::<Value>(set, (&self.key, level)).await?;
        self.drop_agent().await
    }

    /// Does what stands after `/reasoning`: shows or hides the thoughts, or sets the level.
    async fn think(&self, app: &str, wanted: &str, known: Option<Value>) -> Step<String> {
        let gateway = &self.gateway;
        let wanted = strip(wanted).to_lowercase();
        let live = self.live().await?;
        let is_shown = match wanted.as_str() {
            "show" | "on" => Some(true),
            "hide" | "off" => Some(false),
            _ => None,
        };
        if let Some(is_shown) = is_shown {
            gateway.set("_show_reasoning", is_shown).await?;
            if let Some(live) = live {
                live.set("show_reasoning", is_shown).await?;
            }
            let path = format!("display.platforms.{app}.show_reasoning");
            self.save(&path, is_shown.into()).await?;
            let key = if is_shown {
                "gateway.reasoning.display_set_on"
            } else {
                "gateway.reasoning.display_set_off"
            };
            return self.text(key, json!({"platform": app})).await;
        }
        if wanted == "reset" {
            if self.is_global {
                let key = "gateway.reasoning.reset_global_unsupported";
                return self.text(key, json!({})).await;
            }
            let set = "_set_session_reasoning_override";
            gateway.call::<Value>(set, (&self.key, Value::Null)).await?;
            let level: Value = gateway.call("_load_reasoning_config", ()).await?;
            gateway.set("_reasoning_config", level).await?;
            self.drop_agent().await?;
            return self.text("gateway.reasoning.reset_done", json!({})).await;
        }
        let read = "hermes_constants:parse_reasoning_effort";
        let level: Value = gateway.function(read, [&wanted]).await?;
        if level.is_null() {
            let values = json!({"arg": wanted});
            return self.text("gateway.reasoning.unknown_arg", values).await;
        }
        if let Some(refusal) = self.refusal(&wanted, known).await? {
            return Ok(format!("⚠️ {refusal}"));
        }
        gateway.set("_reasoning_config", &level).await?;
        let mut key = "gateway.reasoning.set_session";
        let mut own = Some(&level);
        if self.is_global {
            if self
                .save("agent.reasoning_effort", wanted.as_str().into())
                .await?
            {
                own = own.filter(|_| live.is_some());
                key = "gateway.reasoning.set_global";
            } else {
                key = "gateway.reasoning.set_global_save_failed";
            }
        }
        self.set_level(own).await?;
        self.text(key, json!({"effort": wanted})).await
    }

    /// Why the model cannot have this level. Only one model can think on after its answer.
    async fn refusal(&self, level: &str, known: Option<Value>) -> Step<Option<String>> {
        let gateway = &self.gateway;
        let is_special = "hermes_cli.reasoning_persistent:is_persistent";
        if !gateway.function(is_special, [level]).await? {
            return Ok(None);
        }
        let (provider, model, address, mode) = if let Some(known) = known {
            let known: Tuple<(Value, Value, Value, Value)> = serde_json::from_value(known)
                .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
            known.items
        } else {
            let find = "_reasoning_route";
            let found: Tuple<(Value, Value, Value, Value)> =
                gateway.call(find, [&self.key]).await?;
            let (provider, model, mode, address) = found.items;
            (provider, model, address, mode)
        };
        let args = (level, provider, model, address, mode);
        let refuse = "hermes_cli.reasoning_persistent:persistent_rejection";
        gateway.function(refuse, args).await
    }

    /// Does what stands after `/fast`.
    async fn hurry(&self, wanted: &str) -> Step<String> {
        let (tier, saved, label) = match wanted {
            "fast" | "on" => (Some("priority"), "fast", Some("gateway.fast.label_fast")),
            "normal" | "off" => (None, "normal", Some("gateway.fast.label_normal")),
            "auto" | "cold" | "ultrafast" => (Some(wanted), wanted, None),
            _ => {
                let values = json!({"arg": wanted});
                return self.text("gateway.fast.unknown_arg", values).await;
            }
        };
        let label = match label {
            Some(label) => self.text(label, json!({})).await?,
            None => wanted.to_uppercase(),
        };
        self.gateway.set("_service_tier", tier).await?;
        let mut named = json!({});
        let mut own = tier;
        let mut key = "gateway.fast.session_only";
        if self.is_global && self.save("agent.service_tier", saved.into()).await? {
            key = "gateway.fast.saved";
            if self.live().await?.is_none() {
                own = None;
                named["clear"] = true.into();
            }
        }
        let set = "_set_session_service_tier_override";
        self.gateway
            .call_named::<Value>(set, (&self.key, own), named)
            .await?;
        self.drop_agent().await?;
        self.text(key, json!({"label": label})).await
    }
}

/// Shows choices as buttons. It is `false` when the app has none or could not show them. Then the person gets a text.
async fn show_buttons(place: &Place<'_>, mut named: Value) -> Step<bool> {
    let Some(app) = place.app().await? else {
        return Ok(false);
    };
    if !has_method(&app, "send_choice_picker").await? {
        return Ok(false);
    }
    let on_choice = place.gateway.given("on_choice_selected");
    only_for_opener(Some(&place.event()), Some(&on_choice)).await?;
    let show = async {
        named["chat_id"] = place.source.field("chat_id").await?;
        named["on_choice_selected"] = json!(on_choice);
        named["metadata"] = place.ask("_reply_metadata", [place.event()]).await?;
        let shown = app.make_named("send_choice_picker", (), named).await?;
        match shown {
            Some(shown) => shown.known_field::<Value>("success").await,
            None => Ok(None),
        }
    };
    match except(show.await)? {
        Ok(shown) => Ok(shown.as_ref().is_some_and(is_true)),
        Err(error) => {
            let error = error.text();
            tracing::warn!("send_choice_picker failed, falling back to text: {error}");
            Ok(false)
        }
    }
}

/// The words after the command, and whether `--global` was there.
async fn words_and_scope(place: &Place<'_>, args: String) -> Step<(String, bool)> {
    let found: Tuple<(String, Value)> = place.ask("_parse_reasoning_command_args", [args]).await?;
    let (args, is_global) = found.items;
    Ok((args, is_true(&is_global)))
}

async fn reasoning(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let (wanted, is_global) = words_and_scope(place, place.args().await?).await?;
    let home = home_of(gateway, Some(&place.source)).await?;
    // The next message reads the choice under the key of this form of the source.
    let key = place.clone().normal().await?.chat_key().await?;
    let mut is_shown: Value = place.ask("_load_show_reasoning", ()).await?;
    let live = "gateway.session_setting_commands:local_live";
    if let Some(live) = gateway.made_by(live, (gateway, &place.source)).await? {
        let own: Option<Value> = live.known_field("show_reasoning").await?;
        is_shown = (own == Some(true.into())).into();
    }
    gateway.set("_show_reasoning", &is_shown).await?;
    let own = choice(gateway, &key).await?;
    let own = own.as_ref().and_then(|own| own.get("model"));
    let named = json!({
        "source": place.source, "session_key": key, "model": own.map_or_default(text_of),
    });
    let level: Value = gateway
        .call_named("_resolve_session_reasoning_config", (), named)
        .await?;
    gateway.set("_reasoning_config", &level).await?;
    let app = [&place.from.platform];
    let app: Value = place
        .function("gateway.run:_platform_config_key", app)
        .await?;
    if !wanted.is_empty() {
        let named = json!({"persist_global": is_global});
        return gateway
            .call_named("_apply_reasoning_selection", (key, app, wanted), named)
            .await;
    }
    let route: Tuple<[Value; 4]> = place.ask("_reasoning_route", [&key]).await?;
    let [provider, model, mode, address] = &route.items;
    let label = async |level: &Value| {
        let label = "agent.reasoning_effort:effort_display_label";
        let args = (level, provider, model, mode, address);
        place.function::<Value>(label, args).await
    };
    let effort = level.get("effort").cloned().unwrap_or("medium".into());
    let (level, effort) = if level.is_null() {
        let level = place.text("gateway.reasoning.level_default", json!({}));
        (level.await?.into(), "medium".into())
    } else if level.get("enabled") == Some(&false.into()) {
        let level = place.text("gateway.reasoning.level_disabled", json!({}));
        (level.await?.into(), "none".into())
    } else {
        (label(&effort).await?, effort)
    };
    let find = "agent.reasoning_effort:offered_effort_levels";
    let levels: Items<Value> = place
        .function(find, (provider, model, address, mode))
        .await?;
    let levels = levels.into_vec();
    let display = if is_true(&is_shown) { "on" } else { "off" };
    let display = format!("gateway.reasoning.display_{display}");
    let own = match gateway.make("_peek_session_state", [&key]).await? {
        Some(state) => state.child("conversation.reasoning_override").await?,
        None => None,
    };
    let scope = if own.is_some() { "session" } else { "global" };
    let scope = format!("gateway.reasoning.scope_{scope}");
    let mut values = json!({
        "level": level, "scope": place.text(&scope, json!({})).await?,
        "display": place.text(&display, json!({})).await?,
    });
    // The first level switches the thinking off.
    let none = place.text("gateway.reasoning.choice_none", json!({}));
    let mut choices = vec![json!({
        "value": "none", "label": none.await?, "is_current": effort == "none",
    })];
    for level in levels.iter().skip(1) {
        let is_now = *level == effort;
        choices.push(json!({"value": level, "label": label(level).await?, "is_current": is_now}));
    }
    for name in ["reset", "show", "hide"] {
        // There is no "back to the settings" for the settings.
        if name != "reset" || !is_global {
            let key = format!("gateway.reasoning.choice_{name}");
            let label = place.text(&key, json!({})).await?;
            choices.push(json!({"value": name, "label": label, "is_current": false}));
        }
    }
    let title = place.text("gateway.reasoning.picker_title", values.clone());
    let known = json!({
        "self": gateway, "session_key": key, "platform_key": app, "persist_global": is_global,
        "profile_home": home,
    });
    let on_choice = gateway.callback(ON_LEVEL, known, &["_chat_id", "value"]);
    let named = json!({
        "title": title.await?, "choices": choices, "on_choice_selected": on_choice.await?,
    });
    if ask(place, &key, named).await? {
        return Ok(Value::Null);
    }
    let levels: Vec<_> = levels.iter().map(text_of).collect();
    values["levels"] = levels.join("|").into();
    let status = place.text("gateway.reasoning.status", values);
    Ok(status.await?.into())
}

/// Shows choices by way of Python, where a test of Hermes can replace it.
async fn ask(place: &Place<'_>, key: &Value, named: Value) -> Step<bool> {
    let args = (place.event(), key);
    let shown: Value = place
        .gateway
        .call_named("_try_send_choice_picker", args, named)
        .await?;
    Ok(is_true(&shown))
}

async fn fast(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let args = place.args().await?.to_lowercase();
    let (wanted, is_global) = words_and_scope(place, args).await?;
    // The next message reads the choice under the key of this form of the source.
    let source = place.clone().normal().await?.source;
    let key: Value = place.ask("_session_key_for_source", [&source]).await?;
    let named = json!({"session_key": key});
    let tier: Value = gateway
        .call_named("_resolve_session_service_tier", (), named)
        .await?;
    gateway.set("_service_tier", &tier).await?;
    let settings = gateway
        .made_by("gateway.run:_load_gateway_config", ())
        .await?;
    let named = json!({"source": source, "session_key": key, "user_config": settings});
    let find = async {
        let find = gateway.part("_resolve_session_agent_runtime").await?;
        gateway
            .other("asyncio:to_thread")
            .call_named::<Tuple<(Value, Value)>>("", [find], named)
            .await
    };
    let model = "gateway.run:_resolve_gateway_model";
    let (model, runtime) = match except(find.await)? {
        Ok(found) => found.items,
        // The next message fails too, so only the name of the model counts.
        Err(_) => (place.function(model, [settings]).await?, json!({})),
    };
    let part = |name: &str| runtime.get(name).cloned().unwrap_or_default();
    let named = json!({"provider": part("provider"), "base_url": part("base_url"), "tier": null});
    let can: Value = gateway
        .other("hermes_cli.models:resolve_fast_mode_overrides")
        .call_named("", [&model], named)
        .await?;
    if can.is_null() {
        let no = place.text("gateway.fast.not_supported", json!({}));
        return Ok(no.await?.into());
    }
    let same: Map<String, Value> = gateway
        .other("agent.fast_mode:FAST_ARG_ALIASES")
        .field("")
        .await?;
    let wanted = match same.get(&wanted) {
        Some(Value::String(name)) => name.clone(),
        _ => wanted,
    };
    let named = json!({
        "provider": part("provider"), "base_url": part("base_url"), "access_token": part("api_key"),
    });
    let has_ultrafast: Value = gateway
        .other("agent.codex_service_tiers:ultrafast_offered")
        .call_named("", [&model], named)
        .await?;
    let has_ultrafast = is_true(&has_ultrafast);
    if wanted == "ultrafast" && !has_ultrafast {
        let key = "gateway.fast.ultrafast_not_supported";
        return Ok(place.text(key, json!({"model": model})).await?.into());
    }
    if !wanted.is_empty() && wanted != "status" {
        let chat = Chat {
            gateway: gateway.clone(),
            key,
            is_global,
        };
        return chat.hurry(&wanted).await.map(Value::from);
    }
    let mode = gateway.field::<Value>("_service_tier").await?;
    let mode: String = place
        .function("agent.fast_mode:service_tier_word", [mode])
        .await?;
    let status = match mode.as_str() {
        "fast" | "normal" => {
            let key = format!("gateway.fast.status_{mode}");
            place.text(&key, json!({})).await?
        }
        _ => mode.clone(),
    };
    let mut choices = Vec::new();
    for name in ["fast", "normal", "auto", "cold", "ultrafast"] {
        if name != "ultrafast" || has_ultrafast {
            let key = format!("gateway.fast.choice_{name}");
            let label = place.text(&key, json!({})).await?;
            choices.push(json!({"value": name, "label": label, "is_current": mode == name}));
        }
    }
    let known = json!({"self": gateway, "session_key": key, "persist_global": is_global});
    let on_choice = gateway.callback(ON_SPEED, known, &["_chat_id", "value"]);
    let title = place.text("gateway.fast.picker_title", json!({"mode": status}));
    let named = json!({
        "title": title.await?, "choices": choices, "on_choice_selected": on_choice.await?,
    });
    if ask(place, &key, named).await? {
        return Ok(Value::Null);
    }
    let status = place.text("gateway.fast.status", json!({"mode": status}));
    Ok(status.await?.into())
}
