//! Where a plugin and the owner can take part in the intake: a plugin sees each message first, it can answer a message
//! or a command, and the owner can add commands in the settings. It is `gateway/run_inbound_hooks.py` and
//! `gateway/run_inbound_consumer.py` of Hermes. `quick_programs.rs` runs the programs of the owner.
//!
//! An error of a plugin never stops a message.

use serde_json::{Value, json};

use super::{
    adapters::{Gateway, flag, text},
    ask::{Done, except},
    dictionary::{field, is_dictionary},
    steps::{pair, reply},
};
use crate::gateway::{
    python::{strip, words},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const DISPATCH: &str = "pre_gateway_dispatch";
const ADMISSION: &str = "post_gateway_admission";
/// What a person typed as an answer to a voice message, without the text of that voice message.
const TYPED: &str = "_telegram_replied_voice_typed_text";
const RUN_PLUGIN: &str = "_hm_dispatch_plugin_command";

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.run_inbound_hooks:_carry_replied_voice_answer",
        &[],
        |call| {
            let [event, new] = ["event", "rewritten"].map(|name| Live::argument(&call, name));
            carry_typed_words(&event, &new, &call.get::<String>("new_text")?).await
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_post_admission_consume",
        &[],
        |call| {
            let this = Live::argument(&call, "self");
            async {
                let turn = this.other("gateway.session_ingress:executing_admission");
                if turn.call::<Truth>("get", ()).await?.0 {
                    return Ok(pair(None));
                }
                let ask = this.other("gateway.run_inbound_consumer:run_post_admission_hook");
                let [event, source, key] = ["event", "source", "session_key"].map(Object::argument);
                reply(&ask, "", (&this, event, source, key)).await
            }
            .await
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_before_turn",
        &[],
        |call| {
            let Truth(is_internal) = call.get("is_internal")?;
            Gateway::of(&call).last_checks(is_internal).await.map(pair)
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_pre_gateway_dispatch_hook",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let event = Gateway::of(&call).show_to_plugins(event).await;
            event.map(|event| json!(event))
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_quick_commands",
        &[],
        |call| {
            let commands = Gateway::of(&call).own_commands().await;
            commands.map(|commands| commands.map_or_else(|| json!({}), |found| json!(found)))
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_quick_command",
        &[],
        |call| {
            let command: Value = call.get("command")?;
            Gateway::of(&call).own_command(command).await
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_expand_alias_quick_command",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            write_target(&event, &call.get("qcmd")?).await
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_command_hooks",
        &[],
        |call| {
            let [command, name]: [Value; 2] = [call.get("command")?, call.get("canonical")?];
            let done = Gateway::of(&call).ask_about_command(&command, &name).await;
            done.map(|(answer, command)| triple(answer, command.unwrap_or_default()))
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_quick_commands_home",
        &[],
        |call| {
            let gateway = Gateway::of(&call);
            async {
                if !gateway.has_profiles().await? {
                    return Ok(Value::Null);
                }
                let root = gateway.name("hermes_constants:get_default_hermes_root");
                let root = root.make("", ()).await?;
                gateway.name("builtins:str").call("", [root]).await
            }
            .await
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_dispatch_quick_and_plugin_commands",
        &[],
        |call| {
            let command: Value = call.get("command")?;
            Gateway::of(&call).run_own_or_plugin(command).await
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_busy_plugin_command",
        &[],
        |call| {
            let command: Value = call.get("command")?;
            Gateway::of(&call)
                .run_plugin_in_a_turn(&command)
                .await
                .map(pair)
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_dispatch_plugin_command",
        &[],
        |call| {
            let command: Value = call.get("command")?;
            let gateway = Gateway::of(&call);
            let answer = match except(gateway.run_plugin(&command).await) {
                Ok(Ok(answer)) => Ok(answer),
                Ok(Err(error)) => text(&gateway.this, &json!(error)).await.map(|error| {
                    tracing::warn!("Plugin command dispatch failed: {error}");
                    None
                }),
                Err(cancel) => Err(cancel),
            };
            answer.map(|answer| triple(answer, command))
        }
    ),
    function!(
        "gateway.run_inbound_hooks:GatewayInboundHooksMixin._hm_run_plugin_handler",
        &[],
        |call| Gateway::of(&call).ask_plugin().await
    ),
    function!("gateway.run_inbound_consumer:_routed_scope", &[], |call| {
        let runner = Live::argument(&call, "runner");
        async {
            if !flag(&runner, "config.multiplex_profiles").await? {
                let none = runner.other("contextlib:nullcontext");
                return reply(&none, "", ()).await;
            }
            let home = "_resolve_profile_home_for_source";
            let home = runner.make(home, [Object::argument("source")]).await?;
            let scope = runner.other("gateway.run:_async_profile_runtime_scope");
            reply(&scope, "", [home]).await
        }
        .await
    }),
    function!(
        "gateway.run_inbound_consumer:run_post_admission_hook",
        &[],
        |call| {
            let [runner, event] = ["runner", "event"].map(|name| Live::argument(&call, name));
            offer(&runner, &event, &call.get("session_key")?)
                .await
                .map(pair)
        }
    ),
];

/// The answer to a voice message belongs to the text that the person typed. A plugin can change that text.
async fn carry_typed_words(event: &Live<'_>, new: &Live<'_>, words: &str) -> Done<()> {
    let typed: Option<Value> = event.known_field(TYPED).await?;
    let Some(typed) = typed.filter(|typed| !typed.is_null()) else {
        return Ok(());
    };
    let is_same = event.field::<Value>("text").await? == words;
    new.set(TYPED, if is_same { typed } else { strip(words).into() })
        .await
}

/// Gives a message to the plugins one time. `None` means that no plugin took it.
async fn offer(runner: &Live<'_>, event: &Live<'_>, key: &Value) -> Done<Option<Value>> {
    let ask = async {
        let has = "hermes_cli.lifecycle:has_hook";
        if !is_true(&runner.function(has, [ADMISSION]).await?) {
            return Ok(Vec::new());
        }
        let source = event.given("source");
        let app: Option<Value> = source.known_field("platform.value").await?;
        let words: Value = event.field("text").await?;
        let named = json!({
            "session_key": key, "platform": app.unwrap_or_else(|| "".into()),
            "source": source.make("to_dict", ()).await?, "message_id": event.field::<Value>("message_id").await?,
            "text": if is_true(&words) { words } else { "".into() },
        });
        let ask = runner.other("hermes_cli.lifecycle:ainvoke_hook");
        ask.call_named::<Vec<Value>>("", [ADMISSION], named).await
    };
    let results = async {
        let scope = "gateway.run_inbound_consumer:_routed_scope";
        let args = (runner, Object::argument("source"));
        match runner.made_by(scope, args).await? {
            Some(scope) => scope.hold("", ask).await,
            None => ask.await,
        }
    };
    let Ok(results) = except(results.await)? else {
        tracing::warn!("{ADMISSION} failed; continuing with the agent turn");
        return Ok(None);
    };
    for result in results.iter().filter(|result| is_dictionary(result)) {
        if field(result, "action").is_some_and(|action| *action == "handled") {
            let key = text(runner, key).await?;
            tracing::info!("{ADMISSION}: a plugin handled the message for session {key}");
            let answer = field(result, "reply").filter(|answer| {
                let answer = answer.as_str();
                answer.is_some_and(|answer| !strip(answer).is_empty())
            });
            return Ok(Some(answer.cloned().unwrap_or_default()));
        }
    }
    Ok(None)
}

/// Writes the command that a name of the owner stands for into the message, and gives the name of that command.
async fn write_target(event: &Live<'_>, command: &Value) -> Done<Option<String>> {
    let target = field(command, "target")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let target = strip(target);
    if target.is_empty() {
        return Ok(None);
    }
    let target = if target.starts_with('/') {
        target.to_owned()
    } else {
        format!("/{target}")
    };
    let rest: String = event.call("get_command_args", ()).await?;
    let line = format!("{target} {}", strip(&rest));
    event.set("text", strip(&line)).await?;
    let name = target.trim_start_matches('/');
    Ok(Some(words(name).next().unwrap_or_default().to_owned()))
}

/// `(handled, result, command)`.
fn triple(answer: Option<Value>, command: Value) -> Value {
    let items = (answer.is_some(), answer, command);
    json!(Tuple { items })
}

impl<'a> Gateway<'a> {
    /// The plugins see the message, and Hermes waits while it makes the conversation shorter. `None` starts the turn.
    async fn last_checks(&self, is_internal: bool) -> Done<Option<Value>> {
        let [event, source, key] = ["event", "source", "session_key"].map(Object::argument);
        if !is_internal {
            let args = (event, source, &key);
            if let Some(answer) = self.step("_hm_post_admission_consume", args).await? {
                return Ok(Some(answer));
            }
        }
        let wait = self.name("gateway.run_inbound_hooks:hold_for_inflight_compression");
        let args = (&self.this, key, Object::argument("run_generation"));
        let Truth(can_start) = wait.call("", args).await?;
        Ok((!can_start).then_some(Value::Null))
    }

    /// The plugins see each message before the check of the sender. They can drop it or give it another text.
    async fn show_to_plugins(&self, event: Live<'a>) -> Done<Option<Live<'a>>> {
        let turn = self.name("gateway.session_ingress:executing_admission");
        if turn.call::<Truth>("get", ()).await?.0 {
            return Ok(Some(event));
        }
        let ask = self.name("hermes_cli.lifecycle:ainvoke_hook");
        let store = self.this.child("session_store").await?;
        let named = json!({"event": event, "gateway": self.this, "session_store": store});
        let results: Vec<Value> = match except(ask.call_named("", [DISPATCH], named).await)? {
            Ok(results) => results,
            Err(error) => {
                let error = text(&event, &json!(error)).await?;
                tracing::warn!("{DISPATCH} invocation failed: {error}");
                Vec::new()
            }
        };
        for result in results.iter().filter(|result| is_dictionary(result)) {
            match field(result, "action").and_then(Value::as_str) {
                Some("skip") => {
                    let why = field(result, "reason").unwrap_or(&Value::Null);
                    self.log_drop(text(&event, why).await?).await?;
                    return Ok(None);
                }
                Some("rewrite") => {
                    let Some(words) = field(result, "text").and_then(Value::as_str) else {
                        break;
                    };
                    return self.rewrite(event, words).await.map(Some);
                }
                Some("allow") => break,
                _ => (),
            }
        }
        Ok(Some(event))
    }

    async fn log_drop(&self, why: String) -> Done<()> {
        let source = Live::argument(self.call, "source");
        let mut names = Vec::new();
        for name in ["platform.value", "chat_id"] {
            let value: Option<Value> = source.known_field(name).await?;
            let value = value.filter(is_true).unwrap_or_else(|| "unknown".into());
            names.push(text(&source, &value).await?);
        }
        let [app, chat] = [&names[0], &names[1]];
        tracing::info!("{DISPATCH} skip: reason={why} platform={app} chat={chat}");
        Ok(())
    }

    async fn rewrite(&self, event: Live<'a>, words: &str) -> Done<Live<'a>> {
        if flag(&event, "_busy_observed").await? {
            // The one who watches this event needs the same object at the end.
            carry_typed_words(&event, &event, words).await?;
            event.set("text", words).await?;
            return Ok(event);
        }
        let named = json!({"text": words});
        let new = self
            .name("dataclasses:replace")
            .part_of_named("", [&event], named)
            .await?;
        let carry = self.name("gateway.session_ingress_context:carry_callback");
        carry.call::<Value>("", (&event, &new)).await?;
        new.set("_rewritten_from", &event).await?;
        carry_typed_words(&event, &new, words).await?;
        Ok(new)
    }

    /// The commands of the owner in the settings.
    async fn own_commands(&self) -> Done<Option<Live<'a>>> {
        let Some(config) = self.this.child("config").await? else {
            return Ok(None);
        };
        let commands = if config.is_one_of(&["builtins:dict"]).await? {
            config.make("get", ["quick_commands"]).await?
        } else {
            config.child("quick_commands").await?
        };
        let Some(commands) = commands else {
            return Ok(None);
        };
        let is_known = commands.is_one_of(&["builtins:dict"]).await?;
        Ok(is_known.then_some(commands))
    }

    /// The name and the entry of a command of the owner. Without an entry it is another command.
    async fn own_command(&self, command: Value) -> Done<Value> {
        let own = self.this.make("_hm_quick_commands", ()).await?;
        if let Some(own) = own
            && is_true(&command)
        {
            let find = self.name("hermes_cli.commands:registered_command_key");
            let name: Value = find.call("", (&own, &command)).await?;
            if !name.is_null() {
                let entry = own.make("__getitem__", [&name]).await?;
                return Ok(json!(Tuple {
                    items: (name, entry)
                }));
            }
        }
        Ok(json!(Tuple {
            items: (command, Value::Null)
        }))
    }

    /// The hooks see a command before it runs. They can stop it, answer it, or make it another command.
    async fn ask_about_command(
        &self,
        command: &Value,
        name: &Value,
    ) -> Done<(Option<Value>, Option<Value>)> {
        let [event, source] = ["event", "source"].map(|name| Live::argument(self.call, name));
        let rest: String = event.call("get_command_args", ()).await?;
        let rest = strip(&rest);
        let app: Option<Value> = source.known_field("platform.value").await?;
        let app = app.unwrap_or_else(|| "".into());
        let [typed, first] = [text(&event, command).await?, text(&event, name).await?];
        let named = json!({
            "surface": "gateway", "command": first, "alias_used": typed, "args_raw": rest,
            "session_key": Object::argument("_quick_key"), "platform": app,
        });
        let tell = self.name("hermes_cli.plugins:fire_pre_command_hook");
        if let Err(error) = except(tell.call_named::<Value>("", (), named).await)? {
            let error = text(&event, &json!(error)).await?;
            tracing::debug!("pre_command hook dispatch failed (non-fatal): {error}");
        }
        let about = json!({
            "platform": app, "user_id": source.field::<Value>("user_id").await?, "command": name,
            "raw_command": command, "args": rest, "raw_args": rest,
        });
        let hooks = self
            .this
            .call("hooks.emit_collect", (format!("command:{first}"), about));
        let results: Vec<Value> = match except(hooks.await)? {
            Ok(results) => results,
            Err(error) => {
                let error = text(&event, &json!(error)).await?;
                tracing::debug!("command:{first} hook dispatch failed (non-fatal): {error}");
                Vec::new()
            }
        };
        for result in results.iter().filter(|result| is_dictionary(result)) {
            let read = async |name: &str| match field(result, name) {
                Some(value) => text(&event, value)
                    .await
                    .map(|value| strip(&value).to_owned()),
                None => Ok(String::new()),
            };
            let message = field(result, "message").filter(|message| {
                let message = message.as_str();
                message.is_some_and(|message| !message.is_empty())
            });
            match read("decision").await?.to_lowercase().as_str() {
                "deny" => {
                    let Some(message) = message else {
                        let say = self.name("gateway.run_inbound_hooks:t");
                        let key = ["gateway.hooks.command_blocked"];
                        let message = say.call_named("", key, json!({"command": command}));
                        return Ok((Some(message.await?), None));
                    };
                    return Ok((Some(message.clone()), None));
                }
                "handled" => return Ok((Some(message.cloned().unwrap_or_default()), None)),
                "rewrite" => {
                    let new = read("command_name").await?;
                    let new = new.trim_start_matches('/');
                    if !new.is_empty() {
                        let line = format!("/{new} {}", read("raw_args").await?);
                        event.set("text", strip(&line)).await?;
                        return Ok((None, event.call("get_command", ()).await?));
                    }
                }
                _ => (),
            }
        }
        Ok((None, None))
    }

    /// Runs a command of the owner or of a plugin. The result is [`triple`].
    async fn run_own_or_plugin(&self, command: Value) -> Done<Value> {
        let (this, event) = (&self.this, Live::argument(self.call, "event"));
        let source = Object::argument("source");
        let say = self.name("gateway.run_inbound_hooks:t");
        if flag(this, "_draining").await? {
            let is_early: Option<Value> = event.known_field("_admitted_before_drain").await?;
            if is_early != Some(true.into()) {
                let named =
                    json!({"action": this.call::<Value>("_status_action_gerund", ()).await?});
                let key = ["gateway.busy.drain_rejected_new_work"];
                let notice = say.call_named("", key, named).await?;
                return Ok(triple(Some(notice), command));
            }
        }
        let found = this.part_of("_hm_quick_command", [command]).await?;
        let mut command: Value = found.value(0).await?;
        if let Some(entry) = found.item(1).await? {
            // The check of the rights before this one knows only the commands of Hermes.
            let name = text(&event, &command).await?.to_lowercase();
            let refusal = reply(this, "_check_slash_access", (&source, name)).await?;
            if !refusal.is_null() {
                return Ok(triple(Some(refusal), command));
            }
            let named = json!({"command": command});
            let refuse = async |key: &str| {
                let key = [format!("gateway.quick_command.{key}")];
                say.call_named::<Value>("", key, named.clone()).await
            };
            match entry.call::<Value>("get", ["type"]).await?.as_str() {
                Some("exec") => {
                    let line: Value = entry.call("get", ("command", "")).await?;
                    if !is_true(&line) {
                        return Ok(triple(Some(refuse("no_command").await?), command));
                    }
                    let home: Value = this.call("_hm_quick_commands_home", ()).await?;
                    let run = "_hm_run_exec_quick_command";
                    let answer = this.make_named(run, (&command, line), json!({"home": home}));
                    return Ok(triple(Some(json!(answer.await?)), command));
                }
                Some("alias") => (),
                _ => return Ok(triple(Some(refuse("unsupported_type").await?), command)),
            }
            let new: Value = this
                .call("_hm_expand_alias_quick_command", (&event, entry))
                .await?;
            if new.is_null() {
                return Ok(triple(Some(refuse("no_target").await?), command));
            }
            command = new;
        }
        if !is_true(&command) {
            return Ok(triple(None, command));
        }
        reply(this, RUN_PLUGIN, (&event, source, command)).await
    }

    /// Runs a command of a plugin while the agent works. The plugin must allow that. `None` is another command.
    async fn run_plugin_in_a_turn(&self, command: &Value) -> Done<Option<Value>> {
        if !is_true(command) {
            return Ok(None);
        }
        let own = self.this.part_of("_hm_quick_command", [command]).await?;
        if own.item(1).await?.is_some() {
            return Ok(None);
        }
        let find = self.name("hermes_cli.plugins:registered_plugin_command");
        let name: Value = find.call("", [command]).await?;
        let may_run = self.name("hermes_cli.plugins:plugin_command_runs_mid_turn");
        if !is_true(&may_run.call("", [&name]).await?) {
            return Ok(None);
        }
        let args = (Object::argument("event"), Object::argument("source"), name);
        self.step(RUN_PLUGIN, args).await
    }

    /// Runs a command of a plugin. `None` means that no plugin has it.
    async fn run_plugin(&self, command: &Value) -> Done<Option<Value>> {
        if !is_true(command) {
            return Ok(None);
        }
        let find = self.name("hermes_cli.plugins:registered_plugin_command");
        let name: Value = find.call("", [command]).await?;
        if !is_true(&name) {
            return Ok(None);
        }
        let find = self.name("hermes_cli.plugins:get_plugin_command_handler");
        let Some(handler) = find.make("", [&name]).await? else {
            return Ok(None);
        };
        // The rights belong to the first name of the command and not to the typed one.
        let source = Object::argument("source");
        let refusal = reply(&self.this, "_check_slash_access", (&source, name)).await?;
        if !refusal.is_null() {
            return Ok(Some(refusal));
        }
        let args = (handler, Object::argument("event"), source);
        reply(&self.this, "_hm_run_plugin_handler", args)
            .await
            .map(Some)
    }

    /// Calls the function of a plugin for a command. It knows the conversation, and it can ask the person something.
    async fn ask_plugin(&self) -> Done<Option<String>> {
        let (this, call) = (&self.this, self.call);
        let [handler, source] = ["plugin_handler", "source"].map(|name| Live::argument(call, name));
        let key_of = async || {
            this.call::<Value>("_session_key_for_source", [&source])
                .await
        };
        let mut entry = Live::optional(call, "session_entry");
        if entry.is_none() && this.child("session_store").await?.is_some() {
            // This only looks. A command does not start a conversation.
            let find = "async_session_store.lookup_by_session_key";
            entry = this.make(find, [key_of().await?]).await?;
        }
        let build = self.name("gateway.run_inbound_hooks:build_session_context");
        let config = this.child("config").await?;
        let context = build.part_of("", (&source, config, &entry)).await?;
        if entry.is_none() {
            context.set("session_key", key_of().await?).await?;
        }
        let mut words: Value = call.get("args").unwrap_or_default();
        if words.is_null() {
            let rest: String = Live::argument(call, "event")
                .call("get_command_args", ())
                .await?;
            words = strip(&rest).into();
        }
        let id: Value = context.field("session_id").await?;
        let key: Value = context.field("session_key").await?;
        let key = if is_true(&key) { key } else { "".into() };
        let mut agent = None;
        if is_true(&key) {
            let find = self.name("gateway.session_detached:running_key");
            let running = find.make("", (this, &key, &id)).await?;
            agent = this.make("_resident_agent_for", [running]).await?;
        }
        let named = json!({
            "source": source, "session_id": if is_true(&id) { id } else { "".into() }, "session_key": key,
            "platform": source.field::<Value>("platform.value").await?, "session_agent": agent,
        });
        let invoke = self.name("hermes_cli.plugin_command_dispatch:invoke_plugin_command");
        let partial = self.name("functools:partial");
        let work = partial
            .part_of_named("", (invoke, &handler, words), named)
            .await?;
        let choices = async {
            let ask = self.name("gateway.plugin_command_choice:chat_choices");
            let chat = key_of().await?;
            let run = self.run_handler(&handler, &work);
            ask.within("", (this, &source, chat), Box::pin(run)).await
        };
        let bind = self.name("gateway.plugin_messages:bind_live_source");
        let bound = bind.within("", [&source], Box::pin(choices));
        let scope = "_session_env_scope";
        this.within(scope, [&context], Box::pin(bound)).await
    }

    async fn run_handler(&self, handler: &Live<'_>, work: &Live<'_>) -> Done<Option<String>> {
        let is_async = self.name("inspect:iscoroutinefunction");
        let result = if is_async.call("", [handler]).await? {
            work.make("", ()).await?
        } else {
            // A thread runs it, so a slow plugin does not stop the gateway.
            let result = self
                .this
                .make("_run_in_executor_with_context", [work])
                .await?;
            match result {
                Some(result) if self.is_awaitable(&result).await? => {
                    // Python waits for the thing in this list.
                    self.name("operator:getitem")
                        .make("", ([result], 0))
                        .await?
                }
                result => result,
            }
        };
        match result {
            Some(result) if result.is_true().await? => {
                let words = self.name("builtins:str").call("", [result]).await?;
                Ok::<_, HermesError>(Some(words))
            }
            _ => Ok(None),
        }
    }

    async fn is_awaitable(&self, thing: &Live<'_>) -> Done<bool> {
        self.name("inspect:isawaitable").call("", [thing]).await
    }
}
