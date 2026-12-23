//! A command that a person typed while no agent works. Hermes finds its name, checks the rights, and runs it. Some
//! commands become a message for the agent, such as `/plan` or a skill. It is a part of `gateway/run_inbound.py` of
//! Hermes, with `gateway/run_inbound_moa.py`.

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    adapters::{Gateway, flag, text},
    ask::{Done, except},
    dictionary::field,
    steps::{pair, reply},
};
use crate::gateway::{
    python::{first_letters, strip, whole_number, words},
    rules::{
        Rule,
        live::Live,
        values::{Object, Set, Truth, Tuple, is_true, members},
    },
};

/// Letters of the task that the first answer to `/plan` repeats.
const LONGEST_TASK: usize = 80;
const OWN_COMMANDS: &str = "_HM_CANONICAL_COMMANDS";
const EXECUTE: &str =
    "gateway.run_inbound:GatewayInboundMixin._hm_confirm_destructive.<locals>._execute";
const KNOWN: &str = "hermes_cli.commands:GATEWAY_KNOWN_COMMANDS";

/// A step for one message: the event, its source and the key of the conversation.
macro_rules! typed {
    ($name:literal, |$typed:ident| $work:expr) => {
        function!($name, &[], |call| {
            let $typed = Typed {
                gateway: Gateway::of(&call),
                event: Live::argument(&call, "event"),
                source: Object::argument("source"),
                key: call.get("_quick_key")?,
            };
            $work
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_resolve_command",
        |typed| {
            let found = typed.resolve().await;
            found.map(|found| {
                let (taken, answer) = (found.answer.is_some(), found.answer);
                let items = (taken, answer, found.command, found.name);
                json!(Tuple { items })
            })
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_confirm_destructive",
        &[],
        |call| {
            let [command, detail]: [Value; 2] = [call.get("command")?, call.get("detail")?];
            Gateway::of(&call).confirm(&command, detail).await
        }
    ),
    function!(EXECUTE, &[], |call| {
        let this = Live::argument(&call, "self");
        let event = [Object::argument("event")];
        let command: Value = call.get("command")?;
        async {
            if command == "new" {
                this.call::<Value>("_hm_drop_held_input", &event).await?;
            }
            reply(&this.given("handler"), "", &event).await
        }
        .await
    }),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_new",
        |typed| typed.new_chat().await
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_start",
        |typed| {
            let name = text(&typed.event, &typed.key).await;
            name.map(|name| {
                tracing::info!("Ignoring /start platform ping for session {name}");
                pair(Some("".into()))
            })
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_rewrite_turn_to_prompt",
        &[],
        |call| {
            let [name, first]: [Value; 2] = [call.get("name")?, call.get("ack")?];
            let build = Live::argument(&call, "build");
            let event = Live::argument(&call, "event");
            let gateway = Gateway::of(&call);
            gateway
                .become_prompt(&event, [name, first], &build)
                .await
                .map(pair)
        }
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_learn",
        |typed| {
            let build = "agent.learn_prompt:build_learn_prompt";
            typed.for_the_agent("learn", build).await
        }
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_plan",
        |typed| {
            let build = "agent.plan_prompt:build_plan_prompt";
            typed.for_the_agent("plan", build).await
        }
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_init",
        |typed| typed.describe_folder().await.map(pair)
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_blueprint",
        |typed| typed.blueprint().await.map(pair)
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_undo",
        |typed| typed.undo().await
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_queue",
        |typed| typed.as_message("gateway.queue.usage").await
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_cmd_steer",
        |typed| typed.as_message("gateway.steer.usage_idle").await
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_send_payload_as_turn",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let usage: Value = call.get("usage")?;
            send_words(&event)
                .await
                .map(|sent| pair((!sent).then_some(usage)))
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_dispatch_canonical_command",
        &[OWN_COMMANDS],
        |call| {
            let own: Set<String> = call.need(OWN_COMMANDS)?;
            let name: Option<String> = call.get("canonical")?;
            let typed = Typed {
                gateway: Gateway::of(&call),
                event: Live::argument(&call, "event"),
                source: Object::argument("source"),
                key: call.get("_quick_key")?,
            };
            typed.run(name.as_deref(), &own.items).await
        }
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_bundle_slash_rewrite",
        |typed| {
            match except(typed.use_bundle().await) {
                Ok(Ok(is_bundle)) => Ok(is_bundle),
                Ok(Err(error)) => text(&typed.event, &json!(error)).await.map(|error| {
                    tracing::warn!("Bundle dispatch failed: {error}");
                    false
                }),
                Err(cancel) => Err(cancel),
            }
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_unknown_slash_reply",
        &[],
        |call| {
            let source = Live::argument(&call, "source");
            unknown(&source, &call.get::<String>("command")?).await
        }
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_skill_slash_rewrite",
        |typed| typed.skill().await
    ),
    typed!(
        "gateway.run_inbound:GatewayInboundMixin._hm_dispatch_idle_commands",
        |typed| typed.dispatch().await.map(pair)
    ),
    typed!(
        "gateway.run_inbound_moa:GatewayInboundMoaMixin._hm_cmd_moa",
        |typed| typed.ask_many_models().await.map(pair)
    ),
];

/// A command that Hermes found, and the answer when it is already done.
struct Found {
    answer: Option<Value>,
    command: Option<String>,
    /// The first name of the command. `/reset` is another name of `/new`.
    name: Option<String>,
}

/// The text behind the command goes to the agent as a message. `false` means that there is no text and no file.
async fn send_words(event: &Live<'_>) -> Done<bool> {
    let words = arguments(event).await?;
    if words.is_empty() && !flag(event, "media_urls").await? {
        return Ok(false);
    }
    except(event.set("text", words).await)?.ok();
    Ok(true)
}

/// The text behind the command.
async fn arguments(event: &Live<'_>) -> Done<String> {
    let words: String = event.call("get_command_args", ()).await?;
    Ok(strip(&words).to_owned())
}

/// The answer to a command that Hermes does not know. A model would invent something for it.
async fn unknown(source: &Live<'_>, command: &str) -> Done<Value> {
    let known = source.other(KNOWN);
    if known
        .call("__contains__", [command.replace('_', "-")])
        .await?
    {
        return Ok(Value::Null);
    }
    let find = "gateway.run:_check_unavailable_skill";
    let missing: Value = source.function(find, [command]).await?;
    if is_true(&missing) {
        return Ok(missing);
    }
    let app: Option<Value> = source.known_field("platform.value").await?;
    let app = text(source, &app.unwrap_or_else(|| "?".into())).await?;
    tracing::warn!(
        "Unrecognized slash command /{command} from {app} — replying with unknown-command notice"
    );
    let say = source.other("gateway.run_inbound:t");
    say.call_named("", ["gateway.unknown_command"], json!({"command": command}))
        .await
}

impl Gateway<'_> {
    /// Asks the person before a command that deletes something. The answer of Hermes is then the question.
    async fn confirm(&self, command: &Value, detail: Value) -> Done<Value> {
        let known = json!({
            "self": self.this, "command": command, "event": Object::argument("event"),
            "handler": Object::argument("handler"),
        });
        let work = self.this.callback(EXECUTE, known, &[]).await?;
        let named = json!({
            "event": Object::argument("event"), "command": command, "detail": detail, "execute": work,
            "title": format!("/{}", text(&self.this, command).await?),
        });
        let ask = "_maybe_confirm_destructive_slash";
        let answer = self.this.make_named(ask, (), named).await?;
        Ok(pair(Some(json!(answer))))
    }

    /// The person gets a first answer, and the message becomes a longer text for the agent.
    async fn become_prompt(
        &self,
        event: &Live<'_>,
        [name, first]: [Value; 2],
        build: &Live<'_>,
    ) -> Done<Option<Value>> {
        let args = (Object::argument("source"), first, &name);
        self.this.call::<Value>("_send_command_ack", args).await?;
        let write = async {
            let prompt: Value = self.name("asyncio:to_thread").call("", [build]).await?;
            event.set("text", prompt).await
        };
        if except(write.await)?.is_err() {
            let named = json!({"command": name});
            return self
                .say("gateway.prompt_command.start_failed", named)
                .await
                .map(Some);
        }
        Ok(None)
    }
}

/// A message without an agent at work.
struct Typed<'a> {
    gateway: Gateway<'a>,
    event: Live<'a>,
    source: Object,
    key: Value,
}

impl Typed<'_> {
    fn name(&self, name: &str) -> Live<'_> {
        self.gateway.name(name)
    }

    async fn call(&self, method: &str, args: impl Serialize) -> Done<Value> {
        self.gateway.this.call(method, args).await
    }

    async fn say(&self, key: &str) -> Done<Value> {
        self.gateway.say(key, json!({})).await
    }

    /// The first name of a command, or the command itself when Hermes does not know it.
    async fn first_name(&self, command: Option<&str>) -> Done<(bool, Option<String>)> {
        let Some(command) = command.filter(|command| !command.is_empty()) else {
            return Ok((false, command.map(str::to_owned)));
        };
        let find = self.name("hermes_cli.commands:resolve_command");
        Ok(match find.make("", [command]).await? {
            Some(known) => (true, known.field("name").await?),
            None => (false, Some(command.to_owned())),
        })
    }

    /// The answer for a command that Hermes does not have any more.
    async fn retired(&self, command: &str) -> Done<Option<Value>> {
        let find = self.name("hermes_cli.commands:retired_command_notice");
        let notice: Value = find.call("", [command]).await?;
        Ok(is_true(&notice).then_some(notice))
    }

    async fn resolve(&self) -> Done<Found> {
        let typed: Option<String> = self.event.call("get_command", ()).await?;
        let (mut is_known, name) = self.first_name(typed.as_deref()).await?;
        let mut found = Found {
            answer: None,
            command: typed,
            name,
        };
        let command = found.command.clone().unwrap_or_default();
        if !command.is_empty() && !is_known {
            found.answer = self.retired(&command).await?;
            // The owner can give a command another name in the settings.
            if found.answer.is_none()
                && let Some(target) = self.other_name(&command).await?
            {
                (is_known, found.name) = self.first_name(Some(&target)).await?;
                if !is_known {
                    found.answer = self.retired(&target).await?;
                }
                found.command = Some(target);
            }
        }
        if found.answer.is_some() {
            return Ok(found);
        }
        let command = found.command.clone().unwrap_or_default();
        let name = found.name.clone().unwrap_or_default();
        let is_ours = self.name("hermes_cli.commands:is_gateway_known_command");
        if command.is_empty() || name.is_empty() || !is_true(&is_ours.call("", [&name]).await?) {
            return Ok(found);
        }
        let words: Value = self.event.call("get_command_args", ()).await?;
        let words = if is_true(&words) { words } else { "".into() };
        let this = &self.gateway.this;
        let refusal = reply(this, "_slash_access_reply", (&self.source, &name, words)).await?;
        if !refusal.is_null() {
            found.answer = Some(refusal);
            return Ok(found);
        }
        let args = (&self.event, &self.source, &self.key, &command, &name);
        let hooks = this.part_of("_hm_command_hooks", args).await?;
        if hooks.value::<Truth>(0).await?.0 {
            found.answer = Some(json!(hooks.item(1).await?));
            return Ok(found);
        }
        if let Some(command) = hooks.value::<Option<String>>(2).await? {
            (_, found.name) = self.first_name(Some(&command)).await?;
            found.command = Some(command);
        }
        if let Some(name) = found.name.as_deref().filter(|name| *name != "new") {
            let stops = self.name("hermes_cli.commands:is_interrupt_then_dispatch");
            if is_true(&stops.call("", [name]).await?) {
                self.call("_hm_drop_held_input", [&self.event]).await?;
            }
        }
        Ok(found)
    }

    /// The command that a name of the owner stands for. The message gets it too.
    async fn other_name(&self, command: &str) -> Done<Option<String>> {
        let this = &self.gateway.this;
        let quick = this.part_of("_hm_quick_command", [command]).await?;
        let Some(quick) = quick.item(1).await? else {
            return Ok(None);
        };
        if quick.call::<Value>("get", ["type"]).await? != "alias" {
            return Ok(None);
        }
        this.call("_hm_expand_alias_quick_command", (&self.event, quick))
            .await
    }

    async fn new_chat(&self) -> Done<Value> {
        let (this, event) = (&self.gateway.this, &self.event);
        if let Some(adapter) = this.make("_intake_adapter_for", [&self.source]).await? {
            // A part of a message that arrives later belongs to the old chat.
            let chat = adapter.make("_event_session_key", [event]).await?;
            let epoch = self.call("_route_stop_epoch", [&self.key]).await?;
            let fence = self.name("gateway.session_ingress_burst:fence_held_burst");
            fence.call::<Value>("", (adapter, chat, epoch)).await?;
        }
        if self.is_lobby().await? {
            let message = self.call("_telegram_topic_root_new_message", ()).await?;
            return Ok(pair(Some(message)));
        }
        let end = self.name("gateway.run_plugin_injection:person_input_joined_turn");
        end.call::<Value>("", (this, &self.key)).await?;
        let detail = self.say("gateway.confirm.detail_new").await?;
        self.confirm("new", detail, "_handle_reset_command").await
    }

    /// The first page of a Telegram group with topics. A chat needs a topic there.
    async fn is_lobby(&self) -> Done<bool> {
        let check = self
            .gateway
            .this
            .part("_is_telegram_topic_root_lobby")
            .await?;
        let thread = self.name("asyncio:to_thread");
        let Truth(is_lobby) = thread.call("", (check, &self.source)).await?;
        Ok(is_lobby)
    }

    async fn confirm(&self, command: &str, detail: Value, handler: &str) -> Done<Value> {
        let this = &self.gateway.this;
        let handler = this.part(handler).await?;
        let args = (&self.event, command, detail, handler);
        reply(this, "_hm_confirm_destructive", args).await
    }

    /// `/learn` and `/plan`: the agent gets a longer text.
    async fn for_the_agent(&self, command: &str, build: &str) -> Done<Value> {
        let words = arguments(&self.event).await?;
        let first = match (command, words.as_str()) {
            ("learn", "") => self.say("gateway.learn.ack_conversation").await?,
            ("learn", _) => self.say("gateway.learn.ack_described").await?,
            (_, "") => self.say("gateway.plan.ack_conversation").await?,
            (_, task) => {
                let short = first_letters(task, LONGEST_TASK);
                let end = if short.len() < task.len() { "…" } else { "" };
                let named = json!({"task": format!("{short}{end}")});
                self.gateway.say("gateway.plan.ack_task", named).await?
            }
        };
        let build = self
            .name("functools:partial")
            .make("", (self.name(build), words))
            .await?;
        let args = (&self.event, &self.source, command, first, build);
        reply(&self.gateway.this, "_hm_rewrite_turn_to_prompt", args).await
    }

    /// `/init`: the agent writes `AGENTS.md` for the folder of the conversation.
    async fn describe_folder(&self) -> Done<Option<Value>> {
        let write = async {
            let build = self.name("hermes_cli.init_command:build_init_prompt_for_cwd");
            let words = arguments(&self.event).await?;
            let key = if is_true(&self.key) {
                self.key.clone()
            } else {
                self.call("_session_key_for_source", [&self.source]).await?
            };
            let named = json!({"extra": words, "session_key": key});
            build.call_named::<String>("", (), named).await
        };
        let Ok(prompt) = except(write.await)? else {
            return self.say("gateway.init.start_failed").await.map(Some);
        };
        let has_file = prompt.contains("UPDATE the existing AGENTS.md");
        let kind = if has_file { "update" } else { "generate" };
        let first = self.say(&format!("gateway.init.ack_{kind}")).await?;
        self.call("_send_command_ack", (&self.source, first, "init"))
            .await?;
        self.event.set("text", prompt).await?;
        Ok(None)
    }

    /// `/blueprint`: the agent asks for the missing parts of a planned task.
    async fn blueprint(&self) -> Done<Option<Value>> {
        let this = &self.gateway.this;
        let result = this
            .make("_handle_blueprint_command", [&self.event])
            .await?;
        let (mut words, mut seed) = (None, None);
        if let Some(result) = &result {
            words = result.known_field::<Value>("text").await?.filter(is_true);
            seed = result
                .known_field::<Value>("agent_seed")
                .await?
                .filter(is_true);
        }
        let words = words.unwrap_or_default();
        let Some(seed) = seed else {
            return Ok(Some(words));
        };
        if is_true(&words) {
            self.call("_send_command_ack", (&self.source, &words, "blueprint"))
                .await?;
        }
        let is_set = except(self.event.set("text", seed).await)?.is_ok();
        Ok((!is_set).then_some(words))
    }

    async fn undo(&self) -> Done<Value> {
        let typed = arguments(&self.event).await?;
        let count = words(&typed)
            .next()
            .and_then(|count| whole_number(&count.into()));
        let count = count.unwrap_or(1).max(1);
        let detail = if count == 1 {
            self.say("gateway.confirm.detail_undo_one").await?
        } else {
            let named = json!({"count": count});
            self.gateway
                .say("gateway.confirm.detail_undo_many", named)
                .await?
        };
        self.confirm("undo", detail, "_handle_undo_command").await
    }

    /// `/queue` and `/steer` without an agent at work: the text is an ordinary message.
    async fn as_message(&self, usage: &str) -> Done<Value> {
        let usage = self.say(usage).await?;
        reply(
            &self.gateway.this,
            "_hm_send_payload_as_turn",
            (&self.event, usage),
        )
        .await
    }

    /// Runs a command of Hermes. The result is a pair, as from [`pair`].
    async fn run(&self, name: Option<&str>, own: &[String]) -> Done<Value> {
        let this = &self.gateway.this;
        let lists = [
            "_gateway_plain_command_handlers",
            "_gateway_idle_command_handlers",
        ];
        for list in lists {
            let list = this.part_of(list, ()).await?;
            if let Some(handler) = list.make("get", [name]).await? {
                let work = handler.make("", [&self.event]);
                let scope = "_async_profile_scope_for_source";
                let answer = this.within(scope, [&self.source], work).await?;
                return Ok(pair(Some(json!(answer))));
            }
        }
        match name.filter(|name| own.iter().any(|own| own == name)) {
            Some(name) => {
                let args = (&self.event, &self.source, &self.key);
                reply(this, &format!("_hm_cmd_{name}"), args).await
            }
            None => Ok(pair(None)),
        }
    }

    /// `/name` of a group of skills. The message becomes the text of all of them.
    async fn use_bundle(&self) -> Done<bool> {
        let command: Value = self.gateway.call.get("command").unwrap_or_default();
        let find = self.name("agent.skill_bundles:resolve_bundle_command_key");
        let key: Value = find.call("", [command]).await?;
        if key.is_null() {
            return Ok(false);
        }
        let words = arguments(&self.event).await?;
        let named = json!({"task_id": self.key, "platform": self.app().await?});
        let build = self.name("agent.skill_bundles:build_bundle_invocation_message");
        let bundle = build.make_named("", (&key, words), named).await?;
        let Some(bundle) = bundle else {
            return Ok(false);
        };
        if !bundle.is_true().await? {
            return Ok(false);
        }
        self.event.set("text", bundle.item(0).await?).await?;
        let missing: Value = bundle.value(2).await?;
        if is_true(&missing) {
            let key = text(&bundle, &key).await?;
            let missing = joined(&missing);
            tracing::info!("Bundle {key} skipped missing skills: {missing}");
        }
        Ok(true)
    }

    async fn app(&self) -> Done<Option<Value>> {
        let source = self.event.given("source");
        source.known_field("platform.value").await
    }

    /// `/name` of a skill. The message becomes the text of the skill. The result is an answer for a wrong name.
    async fn skill(&self) -> Done<Value> {
        let command: Value = self.gateway.call.get("command").unwrap_or_default();
        if !is_true(&command) {
            return Ok(Value::Null);
        }
        let args = (&self.event, &self.source, &self.key, &command);
        if is_true(&self.call("_hm_bundle_slash_rewrite", args).await?) {
            return Ok(Value::Null);
        }
        match except(self.use_skill(&command).await)? {
            Ok(answer) => Ok(answer),
            Err(error) => {
                let error = text(&self.event, &json!(error)).await?;
                tracing::debug!("Skill command check failed (non-fatal): {error}");
                Ok(Value::Null)
            }
        }
    }

    async fn use_skill(&self, command: &Value) -> Done<Value> {
        let of_skills = |name: &str| self.name(&format!("agent.skill_commands:{name}"));
        let skills = of_skills("get_skill_commands").part_of("", ()).await?;
        let key: Value = of_skills("resolve_skill_command_key")
            .call("", [command])
            .await?;
        if key.is_null() {
            let answer = "_hm_unknown_slash_reply";
            return self.call(answer, (command, &self.source)).await;
        }
        let app = self.app().await?.filter(is_true);
        let words = arguments(&self.event).await?;
        // A person can name up to five skills one after the other.
        let split = of_skills("split_stacked_skill_commands");
        let split = split.call::<Tuple<(Vec<Value>, Value)>>("", [&words]).await;
        let (more, rest) = match except(split)? {
            Ok(split) => split.items,
            Err(_) => (Vec::new(), json!(words)),
        };
        let skill: Value = skills.call("__getitem__", [&key]).await?;
        let name = field(&skill, "name").cloned().unwrap_or_else(|| "".into());
        if let Some(app) = app
            && (is_true(&name) || !more.is_empty())
        {
            let named = json!({"platform": app});
            let off = self.name("agent.skill_utils:get_disabled_skill_names");
            let off: Value = off.call_named("", (), named).await?;
            let is_off = |name: &Value| members(&off).is_some_and(|off| off.contains(name));
            if is_true(&name) && is_off(&name) {
                let named = json!({"name": name, "platform": app});
                return self
                    .gateway
                    .say("gateway.skills.disabled_for_platform", named)
                    .await;
            }
            let mut missing = Vec::new();
            for key in &more {
                let skill: Value = skills.call("get", (key, json!({}))).await?;
                let name = field(&skill, "name").cloned().unwrap_or_else(|| "".into());
                if is_off(&name) {
                    missing.push(name);
                }
            }
            if !missing.is_empty() {
                let named = json!({"names": joined(&missing.into()), "platform": app});
                return self
                    .gateway
                    .say("gateway.skills.stacked_disabled", named)
                    .await;
            }
        }
        let named = json!({"task_id": self.key});
        if more.is_empty() {
            let build = of_skills("build_skill_invocation_message");
            let prompt: Value = build.call_named("", (key, words), named).await?;
            if is_true(&prompt) {
                self.event.set("text", prompt).await?;
            }
            return Ok(Value::Null);
        }
        let keys = [vec![key], more].concat();
        let build = of_skills("build_stacked_skill_invocation_message");
        let stack = build.make_named("", (keys, rest), named).await?;
        if let Some(stack) = stack
            && stack.is_true().await?
        {
            self.event.set("text", stack.item(0).await?).await?;
            return Ok(Value::Null);
        }
        let named = json!({"command": command});
        self.gateway
            .say("gateway.skills.stacked_load_failed", named)
            .await
    }

    /// Runs the command of the message. `None` means that the agent gets the message.
    async fn dispatch(&self) -> Done<Option<Value>> {
        let gateway = &self.gateway;
        let this = &gateway.this;
        // A `/new` during the slow work below drops the command.
        let epoch = self.call("_route_stop_epoch", [&self.key]).await?;
        let args = (&self.event, &self.source, &self.key);
        let found = this.part_of("_hm_resolve_command", args).await?;
        if found.value::<Truth>(0).await?.0 {
            return Ok(Some(json!(found.item(1).await?)));
        }
        let [command, name]: [Value; 2] = [found.value(2).await?, found.value(3).await?];
        let args = (&self.event, &self.source, &self.key, name);
        if let Some(answer) = gateway.step("_hm_dispatch_canonical_command", args).await? {
            return Ok(Some(answer));
        }
        let args = (&self.event, &self.source, command);
        let done = this
            .part_of("_hm_dispatch_quick_and_plugin_commands", args)
            .await?;
        if done.value::<Truth>(0).await?.0 {
            return Ok(Some(json!(done.item(1).await?)));
        }
        let command: Value = done.value(2).await?;
        // To find a skill can read many files, so a thread does it.
        let find = this.part("_hm_skill_slash_rewrite").await?;
        let args = (find, &self.event, &self.source, &self.key, &command);
        let answer = this.make("_run_in_executor_with_context", args).await?;
        if answer.is_some() {
            return Ok(Some(json!(answer)));
        }
        if !is_true(&command) {
            return Ok(None);
        }
        let args = (&self.event, &self.source, &self.key, epoch);
        gateway.step("_admit_command_turn", args).await
    }

    /// `/moa`: more than one model answers this one question.
    async fn ask_many_models(&self) -> Done<Option<Value>> {
        let this = &self.gateway.this;
        let question = arguments(&self.event).await?;
        if question.is_empty() {
            let usage = self.name("hermes_cli.moa_config:moa_usage");
            return usage.call("", ()).await.map(Some);
        }
        let say = self.name("gateway.run_inbound_moa:t");
        let failed = ["gateway.moa.prepare_failed"];
        let models = self.name("gateway.session_moa_turn:default_preset");
        let models: Value = models.call("", ()).await?;
        let policy = self.name("gateway.session_policy:policy_for_source");
        if let Some(policy) = policy.make("", (this, &self.source)).await? {
            // A conversation of this computer has a fixed model. So the models belong to the turn.
            let sink = self.name("gateway.session_command_sink:active_sink");
            if sink.make("", ()).await?.is_some() {
                let managed = self.name("gateway.session_managed_worker:policy_if_managed");
                if managed.make("", [policy]).await?.is_none() {
                    return Ok(None);
                }
                return say
                    .call("", ["gateway.moa.managed_session"])
                    .await
                    .map(Some);
            }
            let message: Value = self.event.field("message_id").await?;
            let model = json!({"model": models, "provider": "moa"});
            let bind = self.name("gateway.session_cli_turn:rebind_model_override");
            if !is_true(&bind.call("", (message, model)).await?) {
                return say.call("", failed).await.map(Some);
            }
            self.event.set("text", question).await?;
            return Ok(None);
        }
        let bind = async {
            self.event.set("text", question).await?;
            let admit = self.name("gateway.session_moa_turn:admit_moa_turn");
            let args = (this, &self.event, &self.source, &self.key, &models);
            if is_true(&admit.call("", args).await?) {
                return Ok(());
            }
            let state = this.part_of("_session_state", [&self.key]).await?;
            self.call("_claim_one_turn_restore", [&self.key]).await?;
            let model = self.name("gateway.session_moa_turn:moa_override");
            let model = model.make("", [&models]).await?;
            let conversation = state.part("conversation").await?;
            conversation.set("model_override", model).await?;
            self.call("_evict_cached_agent", [&self.key])
                .await
                .map(drop)
        };
        if except(bind.await)?.is_err() {
            tracing::warn!("/moa: could not bind the one-shot preset");
            return say.call("", failed).await.map(Some);
        }
        Ok(None)
    }
}

/// The names with a comma between them.
fn joined(names: &Value) -> String {
    let names = members(names)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    names.collect::<Vec<_>>().join(", ")
}
