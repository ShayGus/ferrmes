//! `/model`: shows the models, and changes the model of the chat.

use serde_json::{Map, Value, json};

use super::{
    command::{Place, apart, fields, text},
    loose::{dict, text as text_of, whole},
    step::{Step, except},
    switch::{
        Change, find_model, forget_once, home_of, leave_note, live_of, lock, probe_key, shown_model,
    },
};
use crate::gateway::{
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_model_command",
        model
    ),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._model_listing_reply",
        |call| { Pick::of(&call).list().await }
    )
    .in_step(),
    function!(ON_PICK, |call| {
        let wanted = (call.get("model_id")?, call.get("provider_slug")?);
        let pick = Pick::of(&call);
        in_home(&pick.gateway, pick.home.as_ref(), pick.change(wanted)).await
    })
    .in_step(),
    function!(ON_CONFIRM, |call| {
        let choice: String = call.get("choice")?;
        let pick = Pick::of(&call);
        confirmed(&pick, Live::argument(&call, "result"), &choice).await
    })
    .in_step(),
    function!(CHANNEL_ROUTE, |call| {
        let source = Live::optional(&call, "source");
        channel_route(&Live::argument(&call, "self"), source).await
    }),
    function!(CURRENT_PROVIDER, |call| {
        let any = Live::argument(&call, "self");
        let home = Live::optional(&call, "profile_home");
        in_home(&any, home.as_ref(), current_provider(&any)).await
    }),
    function!(DEFAULT_ROUTE, |call| {
        let gateway = Live::argument(&call, "self");
        default_route(&gateway, &Live::argument(&call, "ctx")).await
    }),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_model_reset",
        |call| {
            let gateway = Live::argument(&call, "self");
            reset(&gateway, &Live::argument(&call, "ctx")).await
        }
    )
    .in_step(),
];

/// The function that an app calls when the person taps on a model.
const ON_PICK: &str = "gateway.slash_commands_model:GatewayModelCommandsMixin._model_listing_reply.<locals>._on_model_selected";
/// The function that gets the answer to a question such as whether an expensive model is meant.
const ON_CONFIRM: &str = "gateway.slash_commands_model:GatewayModelCommandsMixin._model_selection_guard_reply.<locals>._on_cost_confirm";
/// These three read files or ask the net, so they run in another thread.
const CHANNEL_ROUTE: &str = "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_model_command_locked.<locals>.route";
const CURRENT_PROVIDER: &str = "gateway.slash_commands_model:GatewayModelCommandsMixin._resolve_display_provider.<locals>._detect";
const DEFAULT_ROUTE: &str =
    "gateway.slash_commands_model:GatewayModelCommandsMixin._handle_model_reset.<locals>.route";

/// So many models the list in a text has for each provider.
const LISTED: usize = 5;

async fn model(place: &Place<'_>) -> Step<Value> {
    let (gateway, event) = (&place.gateway, place.event());
    let args: Value = event.call("get_command_args", ()).await?;
    let find = "hermes_cli.codex_runtime_switch:runtime_flag_args";
    let runtime: Value = place.function(find, [args]).await?;
    if !runtime.is_null() {
        // Who can choose a model cannot always choose the program that runs it.
        let refused = place.ask("_check_slash_access", (&place.source, "model-runtime"));
        let refused: Value = refused.await?;
        if is_true(&refused) {
            return Ok(refused);
        }
        return gateway
            .call_named(
                "_handle_codex_runtime_command",
                [event],
                json!({"args": runtime}),
            )
            .await;
    }
    let lock = lock(gateway).await?;
    lock.hold("", change(place)).await
}

/// Reads what the person wrote, and shows the models, takes back a choice or changes the model.
async fn change(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let home = home_of(gateway, Some(&place.source)).await?;
    let read = "hermes_cli.model_switch:parse_model_switch_args";
    let args = place.args().await?;
    let request = gateway.other(read).part_of("", [args]).await?;
    if is_true(&request.field("errors").await?) {
        let errors: Vec<String> = request.call("error_messages", ()).await?;
        return Ok(format!("❌ {}", errors.first().map_or("", String::as_str)).into());
    }
    if is_true(&request.field("force_refresh").await?) {
        // An old list is better than no list, so an error is no problem.
        except(
            apart(
                gateway,
                "hermes_cli.model_catalog:refresh_catalogs",
                json!({}),
            )
            .await,
        )?
        .ok();
    }
    // The next message reads the choice under the key of this form of the source.
    let source = place.clone().normal().await?.source;
    let ctx = context(place, &request, &source, home.as_ref()).await?;
    ctx.call::<Value>("read_config", ()).await?;
    if is_true(&request.field("is_reset").await?) {
        return reset(gateway, &ctx).await.map(Value::from);
    }
    // The choice of this chat is stronger than the setting for this channel, and that is stronger than the others.
    let known = json!({"self": gateway, "source": source});
    let route = gateway.callback(CHANNEL_ROUTE, known, &[]).await?;
    let route: Value = place.off_loop([route]).await?;
    if is_true(&route) {
        ctx.call::<Value>("apply_override", [route]).await?;
    }
    let key: Value = ctx.field("session_key").await?;
    let chosen: Value = gateway
        .call("_session_model_overrides.get", (key, json!({})))
        .await?;
    ctx.call::<Value>("apply_override", [chosen]).await?;
    let wanted: (Value, Value) = (
        request.field("target").await?,
        request.field("explicit_provider").await?,
    );
    let event = Some(place.event());
    let gateway = gateway.clone();
    let pick = Pick {
        gateway,
        event,
        ctx,
        home,
    };
    if !is_true(&wanted.0) && !is_true(&wanted.1) {
        return pick.list().await;
    }
    let result = match find_model(&pick.gateway, &pick.ctx, wanted, Some(&source)).await? {
        Ok(result) => result,
        Err(answer) => return Ok(answer.into()),
    };
    if let Some(answer) = ask_first(place, &pick, &result).await? {
        return Ok(answer);
    }
    let Pick { gateway, ctx, .. } = pick;
    let change = Change {
        gateway,
        result,
        ctx,
        source: Some(source),
    };
    change.commit(false).await.map(Value::from)
}

/// The object with all that a change needs beside the new model.
async fn context<'a>(
    place: &Place<'a>,
    request: &Live<'a>,
    source: &Live<'a>,
    home: Option<&Live<'a>>,
) -> Step<Live<'a>> {
    let gateway = &place.gateway;
    let key: Value = gateway.call("_session_key_for_source", [source]).await?;
    let list = [
        ("is_once", "is_once"),
        ("explicit_provider", "explicit_provider"),
    ];
    let named = fields(request, &list).await?;
    let is_once = named["is_once"].clone();
    let args: (Value, Value) = (
        request.field("is_global").await?,
        request.field("is_session").await?,
    );
    let is_global: Value = gateway
        .other("hermes_cli.model_switch:resolve_persist_behavior")
        .call_named("", args, named)
        .await?;
    let before: Value = if is_true(&is_once) {
        gateway
            .call("_snapshot_session_model_override", [&key])
            .await?
    } else {
        Value::Null
    };
    let named = json!({
        "session_key": key, "source": source, "config_path": settings_file(gateway, home).await?,
        "persist_global": is_global, "one_turn": is_once, "restore_snapshot": before,
        "reasoning_effort": request.field::<Value>("reasoning_effort").await?,
    });
    gateway
        .other("gateway.slash_commands_model:_ModelSwitchContext")
        .part_of_named("", (), named)
        .await
}

/// The file with the settings of the profile. Without a profile it is that of the gateway.
pub(super) async fn settings_file(gateway: &Live<'_>, home: Option<&Live<'_>>) -> Step<Value> {
    let own = gateway.other("gateway.run:_hermes_home");
    home.unwrap_or(&own).call("joinpath", ["config.yaml"]).await
}

/// Does the work with the settings and the keys of a profile. Without a profile it only does the work. A tap on a
/// button comes when the profile of the command is no longer set.
pub(super) async fn in_home<T>(
    any: &Live<'_>,
    home: Option<&Live<'_>>,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    match home {
        Some(home) => {
            let profile = any.other("gateway.run:_profile_runtime_scope");
            profile.within("", [home], work).await
        }
        None => work.await,
    }
}

/// The model and the provider that the owner set for this channel, as a choice.
async fn channel_route(gateway: &Live<'_>, source: Option<Live<'_>>) -> Step<Value> {
    let settings = match &source {
        Some(source) => gateway.make("_serving_channel_config", [source]).await?,
        None => None,
    };
    let find = "gateway.session_info_route:channel_override_route";
    let found: Tuple<(Value, Value, Value)> = gateway.function(find, (settings, source)).await?;
    let (model, route, provider) = found.items;
    if !is_true(&model) {
        return Ok(Value::Null);
    }
    let mut choice = json!({"model": model});
    match dict(&route).filter(|route| !route.is_empty()) {
        Some(route) => {
            for (name, value) in route {
                choice[name] = value.clone();
            }
        }
        None if is_true(&provider) => choice["provider"] = provider,
        None => {}
    }
    Ok(choice)
}

/// What a person can choose from: the event with the command, and `_ModelSwitchContext` of Hermes.
struct Pick<'a> {
    gateway: Live<'a>,
    event: Option<Live<'a>>,
    ctx: Live<'a>,
    /// The folder of the profile, when one gateway serves more than one.
    home: Option<Live<'a>>,
}

impl<'a> Pick<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            gateway: Live::argument(call, "self"),
            event: Live::optional(call, "event"),
            ctx: Live::argument(call, "ctx"),
            home: Live::optional(call, "profile_home"),
        }
    }

    async fn text(&self, key: &str, values: Value) -> Step<String> {
        text(&self.gateway, key, values).await
    }

    /// Shows the models: with buttons where the app has them, else as a text.
    async fn list(&self) -> Step<Value> {
        let (gateway, ctx) = (&self.gateway, &self.ctx);
        let mut now = fields(
            ctx,
            &[
                ("current_provider", "current_provider"),
                ("current_base_url", "current_base_url"),
                ("current_model", "current_model"),
                ("user_providers", "user_provs"),
                ("custom_providers", "custom_provs"),
                ("excluded_providers", "excluded_provs"),
            ],
        )
        .await?;
        // Without a provider in the settings, the context has only the name of a default one. The person must see the
        // one that gets the next message.
        let provider = text_of(&ctx.field("route_provider").await?).to_lowercase();
        if ["", "auto"].contains(&strip(&provider)) {
            let known = json!({"self": gateway, "profile_home": self.home});
            let find = gateway.callback(CURRENT_PROVIDER, known, &[]).await?;
            let found = gateway.function::<Value>("asyncio:to_thread", [find]).await;
            if let Some(found) = except(found)?.ok().filter(is_true) {
                now["current_provider"] = found;
            }
        }
        // The lists come from the disk, and only the chosen own server gets a question. So one slow provider does not
        // hold the answer.
        now["non_blocking_catalogs"] = true.into();
        now["probe_custom_providers"] = false.into();
        now["probe_current_custom_provider"] = true.into();
        let source: Option<Live<'_>> = ctx.child("source").await?;
        let app = gateway.make("_delivery_adapter_for", [&source]).await?;
        if let (Some(app), Some(source)) = (app, source)
            && has_method(&app, "send_model_picker").await?
            && self.show_buttons(&app, &source, now.clone()).await?
        {
            return Ok(Value::Null);
        }
        let mut model: Value = ctx.field("current_model").await?;
        if !is_true(&model) {
            let none = self.text("gateway.shared.unknown_value", json!({}));
            model = none.await?.into();
        }
        let label = "hermes_cli.providers:get_label";
        let label: Value = gateway.function(label, [&now["current_provider"]]).await?;
        let values = json!({"model": model, "provider": label});
        let mut lines = vec![
            self.text("gateway.model.current_label", values).await?,
            String::new(),
        ];
        lines.extend(except(self.provider_lines(now).await)?.unwrap_or_default());
        for key in ["switch_model", "switch_provider", "persist", "reset"] {
            let key = format!("gateway.model.usage_{key}");
            lines.push(self.text(&key, json!({})).await?);
        }
        Ok(lines.join("\n").into())
    }

    /// The providers with their first models.
    async fn provider_lines(&self, mut now: Value) -> Step<Vec<String>> {
        now["max_models"] = LISTED.into();
        let find = "hermes_cli.model_switch:list_authenticated_providers";
        let Some(providers) = apart(&self.gateway, find, now).await? else {
            return Ok(Vec::new());
        };
        let providers: Vec<Map<String, Value>> = providers.field("").await?;
        let mut lines = Vec::new();
        for provider in providers {
            let field = |name: &str| provider.get(name).cloned().unwrap_or_default();
            let tag = if is_true(&field("is_current")) {
                self.text("gateway.model.current_tag", json!({})).await?
            } else {
                String::new()
            };
            let (name, slug) = (text_of(&field("name")), text_of(&field("slug")));
            lines.push(format!("**{name}** `--provider {slug}`{tag}:"));
            let models = field("models");
            let models = models.as_array().map_or_default(Vec::as_slice);
            let address = field("api_url");
            if !models.is_empty() {
                let shown = &models[..models.len().min(LISTED)];
                let names: Vec<_> = shown
                    .iter()
                    .map(|model| format!("`{}`", text_of(model)))
                    .collect();
                let mut line = format!("  {}", names.join(", "));
                let hidden =
                    whole(&field("total_models")) - i64::try_from(shown.len()).unwrap_or_default();
                if hidden > 0 {
                    let values = json!({"count": hidden});
                    line += &self
                        .text("gateway.model.more_models_suffix", values)
                        .await?;
                }
                lines.push(line);
            } else if is_true(&address) {
                lines.push(format!("  `{}`", text_of(&address)));
            }
            lines.push(String::new());
        }
        Ok(lines)
    }

    /// Shows the models as buttons. It is `false` when the app did not show them.
    async fn show_buttons(&self, app: &Live<'a>, source: &Live<'a>, now: Value) -> Step<bool> {
        let (gateway, event) = (&self.gateway, &self.event);
        let mut named = json!({
            "current_model": now["current_model"], "current_provider": now["current_provider"],
        });
        let mut all = now;
        all["include_moa"] = true.into();
        let find = "hermes_cli.model_switch_providers:list_picker_providers";
        let Some(providers) = except(apart(gateway, find, all).await)?.unwrap_or_default() else {
            return Ok(false);
        };
        if !providers.is_true().await? {
            return Ok(false);
        }
        let known = json!({
            "self": gateway, "event": event, "ctx": self.ctx, "profile_home": self.home,
        });
        let list = ["_chat_id", "model_id", "provider_slug"];
        let on_pick = gateway.callback(ON_PICK, known, &list).await?;
        only_for_opener(event.as_ref(), on_pick.as_ref()).await?;
        let anchor: Value = gateway.call("_reply_anchor_for_event", [event]).await?;
        named["chat_id"] = source.field("chat_id").await?;
        named["providers"] = json!(providers);
        named["session_key"] = self.ctx.field("session_key").await?;
        named["on_model_selected"] = json!(on_pick);
        named["metadata"] = gateway
            .call("_thread_metadata_for_source", (source, anchor))
            .await?;
        let shown = app.part_of_named("send_model_picker", (), named).await?;
        Ok(is_true(&shown.field("success").await?))
    }

    /// The change after a tap on a model.
    async fn change(&self, wanted: (Value, Value)) -> Step<String> {
        let (gateway, ctx) = (&self.gateway, &self.ctx);
        let source = match &self.event {
            Some(event) => event.child("source").await?,
            None => None,
        };
        let result = match find_model(gateway, ctx, wanted, source.as_ref()).await? {
            Ok(result) => result,
            Err(answer) => return Ok(answer),
        };
        let named = json!({"source": source, "picker": true});
        gateway
            .call_named("_commit_model_switch", (result, ctx), named)
            .await
    }
}

/// Whether the class of the app has this method.
pub(super) async fn has_method(app: &Live<'_>, method: &str) -> Step<bool> {
    let class = app.other("builtins:type").part_of("", [app]).await?;
    Ok(class.child(method).await?.is_some())
}

/// Only the person who wrote the command, or an admin, can tap on the buttons.
pub(super) async fn only_for_opener(
    event: Option<&Live<'_>>,
    on_choice: Option<&Live<'_>>,
) -> Step<()> {
    if let (Some(event), Some(on_choice)) = (event, on_choice) {
        let who = "gateway.approval_actor:opener_authority";
        let who: Value = event.function(who, [event]).await?;
        on_choice.set("prompt_authority", who).await?;
    }
    Ok(())
}

/// The provider that gets the next message, when the settings have none.
async fn current_provider(any: &Live<'_>) -> Step<Value> {
    let wanted = "hermes_cli.runtime_provider:resolve_requested_provider";
    let wanted: Value = any.function(wanted, ()).await?;
    any.function("hermes_cli.auth:resolve_provider", [wanted])
        .await
}

/// Asks the person before the change when the model is expensive, or when its provider keeps what it reads. It is
/// `None` when there is nothing to ask. The answer is `null` when the app shows buttons.
async fn ask_first(place: &Place<'_>, pick: &Pick<'_>, result: &Live<'_>) -> Step<Option<Value>> {
    let (gateway, ctx) = (&place.gateway, &pick.ctx);
    let find = async {
        let key: Value = ctx.field("session_key").await?;
        let agent = gateway.make("_cached_agent_for", [key]).await?;
        let about = "hermes_cli.model_selection_guards:selection_context_for_agent";
        let about = gateway.made_by(about, [agent]).await?;
        let mut address: Value = result.field("base_url").await?;
        if !is_true(&address) {
            address = ctx.field("current_base_url").await?;
        }
        let list = [("provider", "target_provider")];
        let mut named = fields(result, &list).await?;
        named["base_url"] = text_of(&address).into();
        named["api_key"] = probe_key(ctx, result).await?;
        named["model_info"] = json!(result.child("model_info").await?);
        named["selection_context"] = json!(about);
        let warn = "hermes_cli.model_selection_guards:combined_selection_warning";
        let name: Value = result.field("new_model").await?;
        gateway
            .other("asyncio:to_thread")
            .make_named("", (gateway.other(warn), name), named)
            .await
    };
    let Some(warning) = except(find.await)?.unwrap_or_default() else {
        return Ok(None);
    };
    let app: Value = place.source.field("platform").await?;
    let mut values = fields(&warning, &[("title", "title"), ("message", "message")]).await?;
    let title = values["title"].clone();
    values["prefix"] = gateway.call("_typed_command_prefix_for", [app]).await?;
    let known = json!({
        "self": gateway, "event": place.event(), "ctx": ctx, "result": result, "profile_home": null,
    });
    let named = json!({
        "event": place.event(), "command": "model", "title": title,
        "message": place.text("gateway.model.guard_confirm", values).await?,
        "handler": gateway.callback(ON_CONFIRM, known, &["choice"]).await?,
    });
    let answer = gateway.call_named("_request_slash_confirm", (), named);
    answer.await.map(Some)
}

/// Does what the person answered. "Once" and "always" are the same here.
async fn confirmed(pick: &Pick<'_>, result: Live<'_>, choice: &str) -> Step<String> {
    let ctx = &pick.ctx;
    if choice == "cancel" {
        let mut model: Value = ctx.field("current_model").await?;
        if !is_true(&model) {
            let none = pick.text("gateway.shared.unknown_value", json!({}));
            model = none.await?.into();
        }
        let values = json!({"model": model});
        return pick.text("gateway.model.switch_cancelled", values).await;
    }
    let named = json!({"source": ctx.child("source").await?});
    pick.gateway
        .call_named("_commit_model_switch", (result, ctx), named)
        .await
}

/// The model and the provider of this chat when the person chose none.
async fn default_route(gateway: &Live<'_>, ctx: &Live<'_>) -> Step<Value> {
    let named = fields(ctx, &[("config_path", "config_path")]).await?;
    let read = gateway.other("gateway.run:_load_gateway_config");
    let settings = match read.make_named("", (), named).await? {
        Some(settings) if settings.is_true().await? => settings,
        _ => gateway.other("builtins:dict").part_of("", ()).await?,
    };
    let source = ctx.child("source").await?;
    let channel = gateway.make("_channel_override_for", [source]).await?;
    if let Some(channel) = channel {
        let model: Value = channel.field("model").await?;
        if is_true(&model) {
            let provider = text_of(&channel.field("provider").await?);
            return Ok(json!({"$tuple": [model, provider]}));
        }
    }
    let provider: Value = settings.call("get", ["model"]).await?;
    let provider = provider.get("provider").map_or_default(text_of);
    let provider = match provider.to_lowercase().as_str() {
        "auto" => String::new(),
        _ => provider,
    };
    let find = "gateway.run:_resolve_gateway_model";
    let model: Value = gateway.function(find, [settings]).await?;
    Ok(json!({"$tuple": [model, provider]}))
}

/// `/model reset`: the chat takes the model of the settings again.
async fn reset(gateway: &Live<'_>, ctx: &Live<'_>) -> Step<String> {
    let source = ctx.child("source").await?;
    let key: Value = ctx.field("session_key").await?;
    let known = json!({"self": gateway, "ctx": ctx});
    let find = gateway.callback(DEFAULT_ROUTE, known, &[]).await?;
    let to_thread = "asyncio:to_thread";
    let found: Tuple<(Value, Value)> = gateway.function(to_thread, [find]).await?;
    let (model, provider) = found.items;
    if live_of(gateway, source.as_ref()).await?.is_some() {
        // A chat of the terminal has no choice that can go away. It chooses the model of the settings.
        ctx.set("persist_global", false).await?;
        let result = match find_model(gateway, ctx, (model, provider), source.as_ref()).await? {
            Ok(result) => result,
            Err(answer) => return Ok(answer),
        };
        let (gateway, ctx) = (gateway.clone(), ctx.clone());
        let change = Change {
            gateway,
            result,
            ctx,
            source,
        };
        return change.commit(false).await;
    }
    // After a restart the choice is only in the file. Without this step, it would come back with the next message.
    let read = gateway.child("_rehydrate_session_model_override").await?;
    gateway.function::<Value>(to_thread, (read, &key)).await?;
    let old: Value = gateway
        .call("_session_model_overrides.pop", (&key, Value::Null))
        .await?;
    forget_once(gateway, &key).await?;
    let save = "async_session_store.set_model_override";
    let saved = gateway.call::<Value>(save, (&key, Value::Null)).await;
    if except(saved)?.is_err() {
        tracing::warn!("Failed to clear persisted session model override");
    }
    let shown = if is_true(&model) {
        model.clone()
    } else {
        let none = text(gateway, "gateway.shared.unknown_value", json!({}));
        none.await?.into()
    };
    if old.is_null() {
        let values = json!({"model": shown});
        return text(gateway, "gateway.model.reset_none", values).await;
    }
    if let Some(store) = gateway.child("persistence").await? {
        let save = async {
            let chat = "async_session_store.get_or_create_session";
            let chat = gateway.part_of(chat, [&source]).await?;
            let id: Value = chat.field("session_id").await?;
            let named = json!({"provider": Some(&provider).filter(|provider| is_true(provider))});
            store
                .call_named::<Value>("aio.sessions.update_model", (id, &model), named)
                .await
        };
        if except(save.await)?.is_err() {
            tracing::debug!("Failed to persist model reset to DB");
        }
    }
    let old = old.get("model").map_or_default(text_of);
    let old = shown_model(gateway, old.into()).await?;
    let new = shown_model(gateway, model).await?;
    let note = format!(
        "[Note: the session model override was cleared; model changed from {old} back to the default {new}. Adjust \
         your self-identification accordingly.]"
    );
    leave_note(gateway, &key, note).await?;
    gateway.call::<Value>("_evict_cached_agent", [&key]).await?;
    let values = json!({"model": shown_model(gateway, shown).await?});
    text(gateway, "gateway.model.reset_done", values).await
}
