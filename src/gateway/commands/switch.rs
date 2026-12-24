//! Changes the model of a chat: it finds the model, tells the agent, saves the choice and writes the answer.
//!
//! `ctx` is the object `_ModelSwitchContext` of Hermes. It has the model of the chat until now, and where the new one
//! is saved. `result` is the model that Hermes found.

use serde_json::{Value, json};

use super::{
    command::{apart, fields, text},
    loose::{clean, dict, grouped, text as text_of, whole},
    step::{Step, except},
};
use crate::gateway::rules::{
    Call, HermesError, Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.slash_commands_model:_ModelSwitchContext.read_config",
        |call| {
            let read = read_settings(&Live::argument(&call, "self")).await;
            except(read).map(|_| Value::Null)
        }
    ),
    function!(
        "gateway.slash_commands_model:_ModelSwitchContext.apply_override",
        |call| {
            let chosen: Value = call.get("override")?;
            let taken = take(&Live::argument(&call, "self"), &chosen).await;
            taken.map(|()| Value::Null)
        }
    ),
    function!(
        "gateway.slash_commands_model:_model_switch_skew_guard",
        |call| { old_code(&Live::name(&call, "agent.i18n:t")).await }
    ),
    function!(
        "gateway.slash_commands_model:_persist_model_switch_to_config",
        |call| {
            let any = Live::argument(&call, "result");
            let save = any.other("hermes_cli.model_switch:persist_model_selection");
            let args = (save, &any, any.given("config_path"));
            any.function::<Value>("asyncio:to_thread", args).await
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._perform_model_switch",
        |call| {
            let wanted = (call.get("raw_input")?, call.get("explicit_provider")?);
            let change = Change::of(&call);
            find(&change.gateway, &change.ctx, wanted).await
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._switch_cached_agent_model",
        |call| { Change::of(&call).tell_agent(call.get("picker")?).await }
    ),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._record_model_switch",
        |call| {
            let (is_once, is_picked) = (call.get("one_turn")?, call.get("picker")?);
            Change::of(&call).record(is_once, is_picked).await
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._model_switch_confirmation",
        |call| {
            let (is_once, is_picked) = (call.get("one_turn")?, call.get("picker")?);
            let problem = call.get("global_error")?;
            Change::of(&call).answer(is_once, is_picked, problem).await
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._commit_model_switch",
        |call| {
            let (change, is_picked) = (Change::of(&call), call.get("picker")?);
            let lock = lock(&change.gateway).await;
            async { lock?.hold("", change.commit(is_picked)).await }.await
        }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._commit_model_switch_locked",
        |call| { Change::of(&call).commit(call.get("picker")?).await }
    )
    .in_step(),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._channel_override_for",
        |call| {
            let gateway = Live::argument(&call, "self");
            let found = of_channel(&gateway, Live::optional(&call, "source")).await;
            found.map(|found| json!(found))
        }
    ),
    function!(
        "gateway.slash_commands_model:GatewayModelCommandsMixin._model_switch_lock",
        |call| {
            let lock = lock(&Live::argument(&call, "self")).await;
            lock.map(|lock| json!(lock))
        }
    ),
];

/// Takes the model of the settings as the model until now. What cannot be read keeps its default.
async fn read_settings(ctx: &Live<'_>) -> Step<()> {
    let named = fields(ctx, &[("config_path", "config_path")]).await?;
    let read = ctx.other("gateway.run:_load_gateway_config");
    let Some(settings) = read.make_named("", (), named).await? else {
        return Ok(());
    };
    if !settings.is_true().await? {
        return Ok(());
    }
    let model: Value = settings.call("get", ("model", json!({}))).await?;
    if let Some(model) = dict(&model) {
        let model = |name: &str| model.get(name).cloned();
        ctx.set("current_model", model("default").unwrap_or("".into()))
            .await?;
        if let Some(provider) = model("provider") {
            ctx.set("current_provider", &provider).await?;
        }
        ctx.set("route_provider", model("provider")).await?;
        ctx.set("current_base_url", model("base_url").unwrap_or("".into()))
            .await?;
    }
    let providers: Value = settings.call("get", ["providers"]).await?;
    ctx.set("user_provs", providers).await?;
    let own = "hermes_cli.config:get_compatible_custom_providers";
    let own = match except(ctx.function::<Value>(own, [&settings]).await)? {
        Ok(own) => own,
        Err(_) => settings.call("get", ["custom_providers"]).await?,
    };
    ctx.set("custom_provs", own).await?;
    let hidden: Value = settings.call("get", ["model_catalog"]).await?;
    if let Some(hidden @ Value::Array(_)) = hidden.get("excluded_providers") {
        ctx.set("excluded_provs", hidden).await?;
    }
    Ok(())
}

/// Takes the choice of this chat in place of the model of the settings.
async fn take(ctx: &Live<'_>, chosen: &Value) -> Step<()> {
    for (name, own) in [
        ("model", "current_model"),
        ("provider", "current_provider"),
        ("provider", "route_provider"),
        ("base_url", "current_base_url"),
        ("api_key", "current_api_key"),
    ] {
        if let Some(value) = dict(chosen).and_then(|chosen| chosen.get(name)) {
            ctx.set(own, value).await?;
        }
    }
    Ok(())
}

/// The refusal when an update changed the files of Hermes and this program still has the old code. A new part of the
/// code would then meet an old one.
async fn old_code(any: &Live<'_>) -> Step<Option<String>> {
    let find = "gateway.code_skew:detect_code_skew";
    let found: Option<Tuple<(Value, Value)>> = any.function(find, ()).await?;
    let Some(Tuple { items: (old, new) }) = found else {
        return Ok(None);
    };
    let values = json!({"boot_rev": old, "disk_rev": new});
    let error = text(any, "gateway.model.err_skew", values).await?;
    Ok(Some(problem(any, error).await?))
}

/// The answer for an error.
pub(super) async fn problem(any: &Live<'_>, error: impl Into<Value>) -> Step<String> {
    let values = json!({"error": error.into()});
    text(any, "gateway.model.error_prefix", values).await
}

/// Finds the model that the person means. Python gets the model, or the answer for the person.
async fn find(
    gateway: &Live<'_>,
    ctx: &Live<'_>,
    (wanted, provider): (Value, Value),
) -> Step<Value> {
    if let Some(error) = old_code(gateway).await? {
        return Ok(json!({"$tuple": [null, error]}));
    }
    let mut named = fields(
        ctx,
        &[
            ("current_provider", "current_provider"),
            ("current_model", "current_model"),
            ("current_base_url", "current_base_url"),
            ("current_api_key", "current_api_key"),
            ("is_global", "persist_global"),
            ("user_providers", "user_provs"),
            ("custom_providers", "custom_provs"),
        ],
    )
    .await?;
    named["raw_input"] = wanted;
    named["explicit_provider"] = provider;
    let found = apart(gateway, "hermes_cli.model_switch:switch_model", named).await?;
    let found = found.ok_or_else(|| no_model("switch_model gave nothing"))?;
    if !is_true(&found.field("success").await?) {
        let error: Value = found.field("error_message").await?;
        let error = problem(gateway, error).await?;
        return Ok(json!({"$tuple": [null, error]}));
    }
    let warn = "hermes_cli.context_switch_guard:enrich_model_switch_warnings_for_gateway";
    let named = json!({
        "session_key": ctx.field::<Value>("session_key").await?,
        // The chat itself, because a copy of it does not know the profile that its bot belongs to.
        "source": gateway.given("source"),
        "custom_providers": ctx.field::<Value>("custom_provs").await?,
        "load_gateway_config": gateway.other("gateway.run:_load_gateway_config"),
    });
    let to_thread = gateway.other("asyncio:to_thread");
    let warned = to_thread.call_named::<Value>("", (gateway.other(warn), &found, gateway), named);
    if let Err(error) = except(warned.await)? {
        let error = error.text();
        tracing::debug!("preflight-compression switch warning failed: {error}");
    }
    Ok(json!({"$tuple": [found, null]}))
}

fn no_model(text: &str) -> HermesError {
    HermesError::new("builtins:TypeError", text)
}

/// The same for Rust. It goes by way of Python, where a test of Hermes can replace it.
pub(super) async fn find_model<'a>(
    gateway: &Live<'a>,
    ctx: &Live<'a>,
    (wanted, provider): (Value, Value),
    source: Option<&Live<'a>>,
) -> Step<Result<Live<'a>, String>> {
    let args = (ctx, wanted, provider, source);
    let found = gateway.part_of("_perform_model_switch", args).await?;
    if let Some(error) = found.value(1).await? {
        return Ok(Err(error));
    }
    let found = found.item(0).await?;
    found.ok_or_else(|| no_model("there is no model")).map(Ok)
}

/// The setting of the owner for the model of this channel.
async fn of_channel<'a>(gateway: &Live<'a>, source: Option<Live<'a>>) -> Step<Option<Live<'a>>> {
    let Some(source) = source else {
        return Ok(None);
    };
    let settings = gateway.make("_serving_channel_config", [&source]).await?;
    let Some(settings) = settings else {
        return Ok(None);
    };
    if !settings.is_true().await? {
        return Ok(None);
    }
    let id = async |name| {
        let id: Option<Value> = source.known_field(name).await?;
        let id = id.filter(is_true).map(|id| text_of(&id));
        Step::Ok(id)
    };
    let app: Value = source.field("platform").await?;
    let chat = id("chat_id").await?.unwrap_or_default();
    let named = json!({
        "thread_id": id("thread_id").await?, "parent_id": id("parent_chat_id").await?,
    });
    gateway
        .other("gateway.run:_get_channel_override")
        .make_named("", (settings, app, chat), named)
        .await
}

/// The lock for a change of the model. Two changes at the same time would mix: the settings would have the model of
/// the one and the chat that of the other.
pub(super) async fn lock<'a>(gateway: &Live<'a>) -> Step<Live<'a>> {
    const FIELD: &str = "_model_switch_lock_obj";
    let own = gateway.part("__dict__").await?;
    if let Some(lock) = own.make("get", [FIELD]).await? {
        return Ok(lock);
    }
    let lock = gateway.other("asyncio:Lock").part_of("", ()).await?;
    own.call::<Value>("__setitem__", (FIELD, &lock)).await?;
    Ok(lock)
}

/// A change that is found and that must be done now.
pub(super) struct Change<'a> {
    pub(super) gateway: Live<'a>,
    pub(super) result: Live<'a>,
    pub(super) ctx: Live<'a>,
    /// Where the person wrote. It can be another form of the source in `ctx`, and a test can have none.
    pub(super) source: Option<Live<'a>>,
}

impl<'a> Change<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            gateway: Live::argument(call, "self"),
            result: Live::argument(call, "result"),
            ctx: Live::argument(call, "ctx"),
            source: call
                .get::<Value>("source")
                .filter(|source| !source.is_null())
                .map(|_| Live::argument(call, "source")),
        }
    }

    async fn text(&self, key: &str, values: Value) -> Step<String> {
        text(&self.gateway, key, values).await
    }

    async fn key(&self) -> Step<Value> {
        self.ctx.field("session_key").await
    }

    async fn is_global(&self) -> Step<bool> {
        Ok(is_true(&self.ctx.field("persist_global").await?))
    }

    /// The name of a model for the person. A few providers have long names with numbers in them.
    async fn shown(&self, model: Value) -> Step<String> {
        shown_model(&self.gateway, model).await
    }

    /// The name of the provider for the person.
    async fn provider(&self) -> Step<Value> {
        let label: Value = self.result.field("provider_label").await?;
        if is_true(&label) {
            Ok(label)
        } else {
            self.result.field("target_provider").await
        }
    }

    /// Gives the model to the agent of the chat that is in memory. When it cannot take it, it keeps the old one, and
    /// then nothing else may change. That gives the answer.
    async fn tell_agent(&self, is_picked: bool) -> Step<Option<String>> {
        let agent = self.gateway.make("_cached_agent_for", [self.key().await?]);
        let Some(agent) = agent.await? else {
            return Ok(None);
        };
        let tell = async {
            let list = [
                ("new_model", "new_model"),
                ("new_provider", "target_provider"),
                ("api_key", "api_key"),
                ("base_url", "base_url"),
                ("api_mode", "api_mode"),
            ];
            let mut named = fields(&self.result, &list).await?;
            let can: Option<Value> = self.result.known_field("runtime_capabilities").await?;
            named["capabilities"] = json!(can);
            agent.call_named::<Value>("switch_model", (), named).await
        };
        let Err(error) = except(tell.await)? else {
            return Ok(None);
        };
        let how = if is_picked { "Picker" } else { "In-place" };
        tracing::warn!(
            "{how} model switch failed for cached agent: {}",
            error.text()
        );
        let mut values = fields(&self.ctx, &[("current", "current_model")]).await?;
        values["model"] = self.result.field("new_model").await?;
        values["error"] = json!(error);
        let error = self.text("gateway.model.err_switch_failed", values).await?;
        Ok(Some(problem(&self.gateway, error).await?))
    }

    /// Saves the choice: in the database, for the next message, and with `--global` in the settings. It gives the
    /// warning when the settings did not take it. Then the choice counts for this chat only.
    async fn record(&self, is_once: bool, is_picked: bool) -> Step<Option<String>> {
        let (gateway, key) = (&self.gateway, self.key().await?);
        if let Some(store) = gateway.child("persistence").await?
            && let Err(error) = except(self.record_in(&store, is_picked).await)?
        {
            let error = error.text();
            tracing::debug!("Failed to persist model switch to DB: {error}");
        }
        let old = self.shown(self.ctx.field("current_model").await?).await?;
        let new = self.shown(self.result.field("new_model").await?).await?;
        let provider = text_of(&self.provider().await?);
        let once = if is_once {
            "This override applies to the next turn only. "
        } else {
            ""
        };
        let note = format!(
            "[Note: model was just switched from {old} to {new} via {provider}. {once}Adjust your self-identification \
             accordingly.]"
        );
        leave_note(gateway, &key, note).await?;
        let choice = self.choice().await?;
        gateway
            .call::<Value>("_session_model_overrides.__setitem__", (&key, &choice))
            .await?;
        if is_once {
            // The first of two `--once` keeps what comes back later. The second one saw only the first.
            let before: Value = self.ctx.field("restore_snapshot").await?;
            gateway
                .call::<Value>("_claim_one_turn_restore", (&key, before))
                .await?;
        } else if !is_picked {
            forget_once(gateway, &key).await?;
        }
        let is_global = self.is_global().await?;
        let mut warning = None;
        if is_global {
            warning = self.save_setting().await?;
        }
        // The choice of the chat stays when the settings did not take it, or when this channel has its own model.
        // Else it would hide each later change of the settings.
        if is_global
            && warning.is_none()
            && gateway
                .make("_channel_override_for", [&self.source])
                .await?
                .is_none()
        {
            let drop = "async_session_store.set_model_override";
            let dropped = gateway.call::<Value>(drop, (&key, Value::Null)).await;
            if let Err(error) = except(dropped)? {
                let problem = error.text();
                tracing::warn!("Failed to clear persisted session model override: {problem}");
                let key = "gateway.model.err_stale_override";
                warning = Some(self.text(key, json!({"error": error})).await?);
            } else {
                gateway
                    .call::<Value>("_session_model_overrides.pop", (&key, Value::Null))
                    .await?;
            }
        } else if !is_once {
            // A choice for one message must not be there after a restart, so it is not saved.
            let save = "async_session_store.set_model_override";
            let saved = gateway.call::<Value>(save, (&key, &choice)).await;
            if except(saved)?.is_err() {
                tracing::debug!("Failed to persist session model override");
            }
        }
        gateway.call::<Value>("_evict_cached_agent", [&key]).await?;
        Ok(warning)
    }

    /// Saves the model in the row of the chat, which the dashboard shows.
    async fn record_in(&self, store: &Live<'a>, is_picked: bool) -> Step<()> {
        let chat = "async_session_store.get_or_create_session";
        let chat = self.gateway.part_of(chat, [&self.source]).await?;
        // The next message of a chat that began again would drop the choice.
        if !is_picked && is_true(&json!(chat.known_field::<Value>("was_auto_reset").await?)) {
            chat.set("was_auto_reset", false).await?;
        }
        let id: Value = chat.field("session_id").await?;
        let model: Value = self.result.field("new_model").await?;
        let list = [
            ("provider", "target_provider"),
            ("base_url", "base_url"),
            ("api_mode", "api_mode"),
        ];
        let named = fields(&self.result, &list).await?;
        store
            .call_named::<Value>("aio.sessions.update_model", (id, model), named)
            .await?;
        Ok(())
    }

    /// The choice as the next message reads it.
    async fn choice(&self) -> Step<Value> {
        let list = [
            ("model", "new_model"),
            ("provider", "target_provider"),
            ("api_key", "api_key"),
            ("base_url", "base_url"),
            ("api_mode", "api_mode"),
            // Only an own address has its own key. A short name for a model has none.
            ("owns_credentials", "alias_endpoint_applied"),
            ("request_overrides", "request_overrides"),
            ("capabilities", "runtime_capabilities"),
        ];
        let mut choice = fields(&self.result, &list).await?;
        for name in ["request_overrides", "capabilities"] {
            if !is_true(&choice[name]) {
                choice[name] = json!({});
            }
        }
        Ok(choice)
    }

    /// Saves the model in the settings. It gives the warning when that did not work.
    async fn save_setting(&self) -> Step<Option<String>> {
        let save = "gateway.slash_commands_model:_persist_model_switch_to_config";
        let file: Value = self.ctx.field("config_path").await?;
        let saved = self.gateway.function::<Value>(save, (&self.result, file));
        let Err(error) = except(saved.await)? else {
            return Ok(None);
        };
        let reason = match error.text() {
            reason if reason.is_empty() => error.class_name().to_owned(),
            reason => reason,
        };
        tracing::warn!("Failed to persist model switch: {reason}");
        let key = "gateway.model.err_config_not_updated";
        Ok(Some(self.text(key, json!({"error": reason})).await?))
    }

    /// The answer: the model, its provider and size, and for how long it counts.
    async fn answer(&self, is_once: bool, is_picked: bool, problem: Option<Value>) -> Step<String> {
        let result = &self.result;
        let name: Value = result.field("new_model").await?;
        let model = self.shown(name.clone()).await?;
        let provider = self.provider().await?;
        let mut lines = vec![
            self.text("gateway.model.switched", json!({"model": model}))
                .await?,
            self.text(
                "gateway.model.provider_label",
                json!({"provider": provider}),
            )
            .await?,
        ];
        let info = result.child("model_info").await?;
        lines.extend(self.size_line(info.as_ref()).await?);
        if let Some(info) = info {
            let most: Value = info.field("max_output").await?;
            if is_true(&most) {
                let values = json!({"tokens": grouped(whole(&most))});
                let line = self.text("gateway.model.max_output_label", values);
                lines.push(line.await?);
            }
            let can: Value = info.call("format_capabilities", ()).await?;
            let values = json!({"capabilities": can});
            let line = self.text("gateway.model.capabilities_label", values);
            lines.push(line.await?);
        }
        if !is_picked && self.keeps_prompt(&name).await? {
            let line = self.text("gateway.model.prompt_caching_enabled", json!({}));
            lines.push(line.await?);
        }
        let is_global = self.is_global().await?;
        let warning: Value = result.field("warning_message").await?;
        let problem = problem.filter(|_| is_global);
        let did_fail = problem.is_some();
        for warning in Some(warning).filter(is_true).into_iter().chain(problem) {
            let values = json!({"warning": warning});
            lines.push(self.text("gateway.model.warning_prefix", values).await?);
        }
        let how_long = match (is_global, is_once) {
            (true, _) if !did_fail => "gateway.model.saved_global",
            (false, true) => "gateway.model.next_turn_only",
            _ => "gateway.model.session_only_hint",
        };
        lines.push(self.text(how_long, json!({})).await?);
        Ok(lines.join("\n"))
    }

    /// How many tokens the model can read, from the source that knows it best.
    async fn size_line(&self, info: Option<&Live<'a>>) -> Step<Option<String>> {
        let (gateway, ctx, result) = (&self.gateway, &self.ctx, &self.result);
        let read = gateway.other("gateway.run:_load_gateway_config");
        let settings = except(read.call::<Value>("", ()).await)?.unwrap_or_default();
        let settings = settings.get("model").and_then(dict);
        let setting = |name: &str| settings.and_then(|all| all.get(name)).cloned();
        let own = match setting("context_length") {
            Some(own) if !own.is_null() => {
                let own = gateway.function::<Value>("builtins:int", [own]).await;
                except(own)?.unwrap_or_default()
            }
            _ => Value::Null,
        };
        let mut address: Value = result.field("base_url").await?;
        if !is_true(&address) {
            address = ctx.field("current_base_url").await?;
        }
        if !is_true(&address) {
            address = "".into();
        }
        let model: Value = result.field("new_model").await?;
        let provider: Value = result.field("target_provider").await?;
        // The size in the settings belongs to the model in the settings, not to another one.
        let default = setting("default").filter(is_true);
        let args = (
            &own,
            &model,
            &provider,
            &address,
            default.or_else(|| setting("model")),
            setting("provider"),
            setting("base_url"),
        );
        let pin = "hermes_cli.model_switch:effective_context_pin";
        let own: Value = gateway.function(pin, args).await?;
        let named = json!({
            "base_url": address, "api_key": probe_key(ctx, result).await?, "model_info": info,
            "custom_providers": ctx.field::<Value>("custom_provs").await?, "config_context_length": own,
        });
        let size: Value = gateway
            .other("hermes_cli.model_switch:resolve_display_context_length_async")
            .call_named("", (&model, &provider), named)
            .await?;
        if !is_true(&size) {
            return Ok(None);
        }
        let values = json!({"tokens": grouped(whole(&size))});
        let line = self.text("gateway.model.context_label", values).await?;
        let named = json!({"model": model, "provider": provider, "base_url": address});
        let note: String = gateway
            .other("agent.context_pin:context_window_suffix")
            .call_named("", (size, own), named)
            .await?;
        Ok(Some(line + &note))
    }

    /// Whether the provider keeps the start of the chat, which makes the next messages cheaper.
    async fn keeps_prompt(&self, model: &Value) -> Step<bool> {
        let address = text_of(&self.result.field("base_url").await?);
        let args = (address, "openrouter.ai");
        let is_there = "gateway.slash_commands_model:base_url_host_matches";
        let is_there: Value = self.gateway.function(is_there, args).await?;
        if is_true(&is_there) && text_of(model).to_lowercase().contains("claude") {
            return Ok(true);
        }
        let mode: Value = self.result.field("api_mode").await?;
        Ok(mode == "anthropic_messages")
    }

    /// Does the whole change and gives the answer.
    pub(super) async fn commit(&self, is_picked: bool) -> Step<String> {
        let (gateway, ctx) = (&self.gateway, &self.ctx);
        let is_once = !is_picked && is_true(&ctx.field("one_turn").await?);
        let live = live_of(gateway, self.source.as_ref()).await?;
        let mut level = String::new();
        let mut warning = None;
        if let Some((authority, live)) = &live {
            // A chat of the terminal keeps the settings of its start. Its owner takes the change before the next
            // message.
            if is_once {
                let error = self.text("gateway.model.err_once_local", json!({}));
                return problem(gateway, error.await?).await;
            }
            level = self.allowed_level().await?;
            let save = gateway.other("gateway.session_setting_commands:defer_local_model_pick");
            let args = (save, authority, live, &self.result, &level);
            gateway.function::<Value>("asyncio:to_thread", args).await?;
            self.count().await?;
            if self.is_global().await? {
                warning = self.save_setting().await?;
            }
        } else {
            let args = (&self.result, ctx, is_picked);
            let error: Option<String> = gateway.call("_switch_cached_agent_model", args).await?;
            if let Some(error) = error {
                return Ok(error);
            }
            self.count().await?;
            let named = json!({"source": self.source, "one_turn": is_once, "picker": is_picked});
            warning = gateway
                .call_named("_record_model_switch", (&self.result, ctx), named)
                .await?;
        }
        let named = json!({"one_turn": is_once, "picker": is_picked, "global_error": warning});
        let mut answer: String = gateway
            .call_named("_model_switch_confirmation", (&self.result, ctx), named)
            .await?;
        let effort: Value = ctx.field("reasoning_effort").await?;
        let is_saved = self.is_global().await? && warning.is_none();
        if !level.is_empty() {
            let args = ("agent.reasoning_effort", &level);
            let is_saved: Value = if is_saved {
                gateway.call("_save_gateway_config_key", args).await?
            } else {
                false.into()
            };
            let key = if is_true(&is_saved) {
                "gateway.reasoning.set_global"
            } else {
                "gateway.reasoning.set_session"
            };
            answer.push('\n');
            answer += &self.text(key, json!({"effort": level})).await?;
        } else if is_true(&effort) && !is_once {
            let app = match &self.source {
                Some(source) => source.field("platform").await?,
                None => Value::Null,
            };
            let app: Value = gateway
                .function("gateway.run:_platform_config_key", [app])
                .await?;
            let args = (self.key().await?, app, effort);
            let named = json!({"persist_global": is_saved});
            let more: String = gateway
                .call_named("_apply_reasoning_selection", args, named)
                .await?;
            answer.push('\n');
            answer += &more;
        }
        if live.is_some() {
            answer.push('\n');
            answer += &self
                .text("gateway.model.local_next_turn", json!({}))
                .await?;
        }
        Ok(answer)
    }

    /// The level of thinking that came with the model, if the model can have it.
    async fn allowed_level(&self) -> Step<String> {
        let level = clean(&self.ctx.field("reasoning_effort").await?).to_lowercase();
        let read = "hermes_constants:parse_reasoning_effort";
        let read: Value = self.gateway.function(read, [&level]).await?;
        if read.is_null() || level.is_empty() {
            return Ok(String::new());
        }
        let route = fields(
            &self.result,
            &[
                ("provider", "target_provider"),
                ("model", "new_model"),
                ("base_url", "base_url"),
                ("api_mode", "api_mode"),
            ],
        )
        .await?;
        let args = (
            &level,
            &route["provider"],
            &route["model"],
            &route["base_url"],
            &route["api_mode"],
        );
        let refuse = "hermes_cli.reasoning_persistent:persistent_rejection";
        let refusal: Value = self.gateway.function(refuse, args).await?;
        Ok(if refusal.is_null() {
            level
        } else {
            String::new()
        })
    }

    /// Counts the change for the statistics, in the profile that this chat belongs to.
    async fn count(&self) -> Step<()> {
        let gateway = &self.gateway;
        let home = home_of(gateway, self.source.as_ref()).await;
        let home = except(home)?.unwrap_or_default();
        let id = async {
            let agent = gateway.make("_cached_agent_for", [self.key().await?]);
            match agent.await? {
                Some(agent) => agent.known_field::<Value>("session_id").await,
                None => Ok(None),
            }
        };
        let id = except(id.await)?.unwrap_or_default();
        let args = [
            ("from_provider", "route_provider"),
            ("from_model", "current_model"),
        ];
        let mut named = fields(&self.ctx, &args).await?;
        named["to_provider"] = self.result.field("target_provider").await?;
        named["surface"] = "gateway".into();
        named["session_id"] = json!(id);
        let count = "hermes_cli.observability.shared_metrics_events:record_model_switch";
        let count = gateway.other(count);
        let Some(home) = home else {
            return count.call_named::<Value>("", (), named).await.map(|_| ());
        };
        let home: String = gateway.function("builtins:str", [home]).await?;
        let enter = gateway.other("hermes_constants:set_hermes_home_override");
        let entered = enter.make("", [home]).await?;
        let counted = count.call_named::<Value>("", (), named).await;
        let leave = "hermes_constants:reset_hermes_home_override";
        gateway.function::<Value>(leave, [entered]).await?;
        counted.map(|_| ())
    }
}

/// The folder of the profile that this chat belongs to. It is `None` when the gateway serves only one profile.
pub(super) async fn home_of<'a>(
    gateway: &Live<'a>,
    source: Option<&Live<'a>>,
) -> Step<Option<Live<'a>>> {
    let many: Option<Value> = gateway.known_field("config.multiplex_profiles").await?;
    if !many.as_ref().is_some_and(is_true) {
        return Ok(None);
    }
    gateway
        .make("_resolve_profile_home_for_source", [source])
        .await
}

/// The chat in the terminal or in the desktop app that this message belongs to, with its owner.
pub(super) async fn live_of<'a>(
    gateway: &Live<'a>,
    source: Option<&Live<'a>>,
) -> Step<Option<(Live<'a>, Live<'a>)>> {
    let find = gateway.other("gateway.session_setting_commands:local_authority_live");
    let found = find.part_of("", (gateway, source)).await?;
    let (authority, live) = (found.item(0).await?, found.item(1).await?);
    Ok(authority.zip(live))
}

/// The name of a model for the person.
pub(super) async fn shown_model(any: &Live<'_>, model: Value) -> Step<String> {
    any.function("hermes_cli.model_switch:format_model_for_display", [model])
        .await
}

/// The key for a question to the new provider.
pub(super) async fn probe_key(ctx: &Live<'_>, result: &Live<'_>) -> Step<Value> {
    let key: Value = ctx.field("current_api_key").await?;
    let address: Value = ctx.field("current_base_url").await?;
    let find = "gateway.slash_commands_model:switch_probe_key";
    ctx.function(find, (result, key, address)).await
}

/// Leaves a note for the agent. It reads the note with the next message of the person.
pub(super) async fn leave_note(gateway: &Live<'_>, key: &Value, note: String) -> Step<()> {
    if gateway.child("_pending_model_notes").await?.is_none() {
        gateway.set("_pending_model_notes", json!({})).await?;
    }
    gateway
        .call::<Value>("_pending_model_notes.__setitem__", (key, note))
        .await?;
    Ok(())
}

/// Nothing comes back after the next message any more.
pub(super) async fn forget_once(gateway: &Live<'_>, key: &Value) -> Step<()> {
    if let Some(state) = gateway.make("_peek_session_state", [key]).await? {
        let chat = state.part("conversation").await?;
        chat.set("one_turn_restore", Value::Null).await?;
    }
    Ok(())
}
