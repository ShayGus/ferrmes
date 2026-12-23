//! A message that answers something Hermes waits for: a question of the update program, a question of the agent, or the
//! check before a command that deletes something. It is a part of `gateway/run_inbound.py` of Hermes.
//!
//! In a chat with many people, only the person who got the question can answer it. A message of another person is an
//! ordinary message.

use std::{fs, path::Path};

use serde_json::{Value, json};

use super::{
    adapters::{Gateway, method, text},
    ask::{Done, except, make},
    dictionary::field,
};
use crate::gateway::{
    python::{first_letters, number, quoted, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Truth, is_true},
    },
};

const HOME: &str = "gateway.run:_hermes_home";
const LONGEST_LABEL: usize = 20;
/// The words of `approval.clarify_gateway` for what happened to a text.
const OUTCOMES: &[&str] = &[
    "approval.clarify_gateway:TEXT_RESOLVED",
    "approval.clarify_gateway:TEXT_REJECTED_SELECTION",
    "approval.clarify_gateway:TEXT_REJECTED_PROSE",
    "approval.clarify_gateway:SKIPPED",
];
/// The method of a bot that takes the buttons away from a question.
const RETIRE: &str = "retire_clarify_card";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.run_inbound:GatewayInboundMixin._hm_write_update_response",
        &[HOME],
        |call| {
            let home: HermesPath = call.need(HOME)?;
            let answer: String = call.get("response_text")?;
            Some(write_answer(&home.path, &answer).err().into())
        },
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_update_reply_refused",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            Gateway::of(&call).is_not_of_the_update(&event).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_update_prompt_reply",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let key: Value = call.get("_quick_key")?;
            Gateway::of(&call).answer_update(&event, &key).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_clarify_reply",
        OUTCOMES,
        |call| {
            let outcomes: Vec<Value> = OUTCOMES.iter().filter_map(|name| call.need(name)).collect();
            let question = Question {
                gateway: Gateway::of(&call),
                event: Live::argument(&call, "event"),
                source: Live::argument(&call, "source"),
                key: call.get("_quick_key")?,
                outcomes: outcomes.try_into().ok()?,
            };
            question.answer().await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._refused_clarify",
        &[],
        |call| {
            let check = "gateway.approval_actor:clarify_refusal";
            let args = vec![call.get("clarify_id")?];
            Gateway::of(&call).refusal(check, args).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._refused_slash_confirm",
        &[],
        |call| {
            let check = "gateway.approval_actor:slash_confirm_refusal";
            let args = vec![call.get("session_key")?, call.get("confirm_id")?];
            Gateway::of(&call).refusal(check, args).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._prompt_admin_ids",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let policy = Gateway::of(&call).command_policy(&event).await;
            policy.map(|policy| json!(policy))
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._release_pending_clarify",
        &["approval.clarify_gateway:CANCELLED"],
        |call| {
            let [question, source] = ["pending", "source"].map(|name| Live::argument(&call, name));
            let cancelled: Value = call.need("approval.clarify_gateway:CANCELLED")?;
            let gateway = Gateway::of(&call);
            gateway.withdraw(&question, &source, &cancelled).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._release_clarify_owning_turn",
        &[],
        |call| {
            let source = Live::argument(&call, "source");
            let key: Value = call.get("session_key")?;
            Gateway::of(&call).free_turn(&key, &source).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._hm_slash_confirm_reply",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let key: Value = call.get("_quick_key")?;
            Gateway::of(&call).confirm_command(&event, &key).await
        }
    ),
];

/// Gives the answer to the update program. The error is the text for the person.
fn write_answer(home: &Path, answer: &str) -> Result<(), String> {
    let path = home.join(".update_response");
    let part = home.join(".update_response.tmp");
    let quoted = |path: &Path| quoted(&path.to_string_lossy());
    let words = |error: &std::io::Error, paths: String| {
        let number = error.raw_os_error().unwrap_or_default();
        let text = error.to_string();
        let text = text.split(" (os error").next().unwrap_or_default();
        format!("[Errno {number}] {text}: {paths}")
    };
    fs::write(&part, answer).map_err(|error| words(&error, quoted(&part)))?;
    let paths = || format!("{} -> {}", quoted(&part), quoted(&path));
    fs::rename(&part, &path).map_err(|error| words(&error, paths()))?;
    let question = home.join(".update_prompt.json");
    match fs::remove_file(&question) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(words(&error, quoted(&question)))
        }
        _ => Ok(()),
    }
}

impl<'a> Gateway<'a> {
    /// The rules of the chat about commands, with the people who may do all.
    async fn command_policy(&self, event: &Live<'_>) -> Done<Option<Live<'a>>> {
        let find = self.name("gateway.slash_access:policy_for_runner_source");
        find.make("", (&self.this, event.part("source").await?))
            .await
    }

    /// Whether the sender did not start the update and is no admin of the chat.
    async fn is_not_of_the_update(&self, event: &Live<'_>) -> Done<bool> {
        let mut person: Value = event.field("user_id").await?;
        if !is_true(&person) {
            person = event.field("source.user_id").await?;
        }
        let Some(policy) = self.command_policy(event).await? else {
            return Err(HermesError::new(
                "builtins:AttributeError",
                "admin_user_ids",
            ));
        };
        let named = json!({"admin_ids": policy.part("admin_user_ids").await?});
        let check = self.name("gateway.approval_actor:update_prompt_refusal");
        let refusal: Value = check.call_named("", [person], named).await?;
        Ok(!refusal.is_null())
    }

    /// Takes the answer for the update program. A command of Hermes is no answer. Then the program goes on with the
    /// answer that it takes when nobody answers.
    async fn answer_update(&self, event: &Live<'_>, key: &Value) -> Done<Value> {
        let Some(state) = self.this.make("_peek_session_state", [key]).await? else {
            return Ok(Value::Null);
        };
        let waits = "persistent.update_prompt_pending";
        if !is_true(&state.field(waits).await?)
            || is_true(&self.this.call("_hm_update_reply_refused", [event]).await?)
        {
            return Ok(Value::Null);
        }
        let command: Option<String> = event.call("get_command", ()).await?;
        let mut known = Value::Null;
        let answer = match command.as_deref() {
            Some("approve" | "yes") => "y".to_owned(),
            Some("deny" | "no") => "n".to_owned(),
            command => {
                if let Some(command) = command.filter(|command| !command.is_empty()) {
                    known = except(self.command_name(command).await)?.unwrap_or_default();
                }
                let written: Option<String> = event.field("text").await?;
                let written = written.filter(|_| !is_true(&known)).unwrap_or_default();
                strip(&written).to_owned()
            }
        };
        let write = "_hm_write_update_response";
        let done = json!([waits.rsplit('.').next(), false]);
        if !answer.is_empty() {
            let error: Value = self.this.call(write, [&answer]).await?;
            if !error.is_null() {
                let line = text(event, &error).await?;
                tracing::warn!("Failed to write update response: {line}");
                return self
                    .say("gateway.update.reply_failed", json!({"error": error}))
                    .await;
            }
            state.call::<Value>("persistent.__setattr__", done).await?;
            let short = first_letters(&answer, LONGEST_LABEL);
            let end = if short.len() < answer.len() {
                "…"
            } else {
                ""
            };
            let label = json!({"label": format!("{short}{end}")});
            return self.say("gateway.update.reply_sent", label).await;
        }
        if is_true(&known) {
            let error: Value = self.this.call(write, [""]).await?;
            let [known, key] = [text(event, &known).await?, text(event, key).await?];
            if error.is_null() {
                tracing::info!(
                    "Recognized /{known} during pending update prompt for {key}; cancelled prompt with default and \
                     dispatching command"
                );
            } else {
                let error = text(event, &error).await?;
                tracing::warn!(
                    "Failed to write cancel response for pending update prompt: {error}"
                );
            }
            state.call::<Value>("persistent.__setattr__", done).await?;
        }
        Ok(Value::Null)
    }

    /// The name of a command of Hermes, also of one that Hermes does not have any more.
    async fn command_name(&self, command: &str) -> Done<Value> {
        let find = self.name("hermes_cli.commands:resolve_command");
        if let Some(found) = find.make("", [command]).await? {
            return found.field("name").await;
        }
        let find = self.name("hermes_cli.commands:retired_command");
        find.call("", [command]).await
    }

    /// The refusal for a person who may not answer a question. `args` says which question.
    async fn refusal(&self, check: &str, mut args: Vec<Value>) -> Done<Value> {
        let event = Live::argument(self.call, "event");
        let sender: Value = event.call("sender_id", ()).await?;
        args.push(if is_true(&sender) { sender } else { "".into() });
        let admitted = self.name("gateway.relay.admitted_authors:answer_admitted");
        let policy = self.this.make("_prompt_admin_ids", [&event]).await?;
        let named = json!({
            "admin_ids": policy, "admitted": admitted.make("", [&event]).await?,
        });
        let owner: Value = self.name(check).call_named("", args, named).await?;
        if !is_true(&owner) {
            return Ok(Value::Null);
        }
        let words = self.name("gateway.approval_actor:refusal_text");
        words.call("", [owner]).await
    }

    /// Takes a question back, so that the agent goes on. `false` means that it already has an answer.
    async fn withdraw(
        &self,
        question: &Live<'_>,
        source: &Live<'_>,
        cancelled: &Value,
    ) -> Done<bool> {
        let id: Value = question.field("clarify_id").await?;
        let resolve = self.name("approval.clarify_gateway:resolve_gateway_clarify");
        if !is_true(&resolve.call("", (&id, cancelled)).await?) {
            return Ok(false);
        }
        let bot = self.this.make("_delivery_adapter_for", [source]).await?;
        if let Some(bot) = bot.as_ref()
            && has_in_class(bot, RETIRE).await?
        {
            let retire = async {
                let words = self.say("gateway.clarify.cancelled", json!({})).await?;
                bot.call::<Value>(RETIRE, (&id, words)).await
            };
            if except(retire.await)?.is_err() {
                tracing::debug!("Failed to retire clarify card after cancellation");
            }
        }
        Ok(true)
    }

    /// Takes back the question that stops the turn. A command that changes the turn needs that.
    async fn free_turn(&self, key: &Value, source: &Live<'_>) -> Done<bool> {
        let find = self.name("approval.clarify_gateway:get_pending_for_session");
        let named = json!({"include_choice_prompts": true});
        let Some(question) = find.make_named("", [key], named).await? else {
            return Ok(false);
        };
        let release = "_release_pending_clarify";
        let Truth(is_free) = self.this.call(release, (&question, source)).await?;
        if is_free {
            let id = text(source, &question.field("clarify_id").await?).await?;
            let key = text(source, key).await?;
            tracing::info!(
                "Released pending clarify {id} before a command that needed the turn (session={key})"
            );
        }
        Ok(is_free)
    }

    /// Takes the answer to "do you really want this command?".
    async fn confirm_command(&self, event: &Live<'_>, key: &Value) -> Done<Value> {
        let ask = |name: &str| self.name(&format!("approval.slash_confirm:{name}"));
        let waiting: Value = ask("get_pending").call("", [key]).await?;
        if !is_true(&waiting) {
            return Ok(Value::Null);
        }
        if field(&waiting, "command").is_some_and(|command| *command == "new") {
            // A message from before the question can arrive late.
            let received = number(&event.field("_received_at").await?);
            let asked = field(&waiting, "created_at").and_then(number);
            if received
                .zip(asked)
                .is_some_and(|(received, asked)| received < asked)
            {
                return Ok(Value::Null);
            }
        }
        let blocking = self.name("approval.gate:has_blocking_approval");
        let blocking = except(blocking.call::<Truth>("", [key]).await)?;
        if blocking.is_ok_and(|Truth(is_blocking)| is_blocking) {
            return Ok(Value::Null);
        }
        let written: Option<String> = event.field("text").await?;
        let written = written.unwrap_or_default();
        let written = strip(&written)
            .trim_start_matches(['!', '/'])
            .to_lowercase();
        let command: Value = event.call("get_command", ()).await?;
        let choose = ask("typed_choice");
        let mut choice: Value = choose.call("", [command]).await?;
        if !is_true(&choice) {
            choice = choose.call("", [written]).await?;
        }
        if choice.is_null() {
            ask("clear_if_stale").call::<Value>("", [key]).await?;
            return Ok(Value::Null);
        }
        let id = field(&waiting, "confirm_id").cloned().unwrap_or_default();
        let known = if is_true(&id) { id.clone() } else { "".into() };
        let refusal: Value = self
            .this
            .call("_refused_slash_confirm", (event, key, known))
            .await?;
        if is_true(&refusal) {
            return Ok(refusal);
        }
        // The answer can be a text that the app takes away again after some time.
        let done = ask("resolve").make("", (key, id, choice)).await?;
        Ok(match done {
            Some(done) if done.is_true().await? => json!(done),
            _ => "".into(),
        })
    }
}

/// Whether the class of an object has a method. An object of a test says that it has every method.
async fn has_in_class(object: &Live<'_>, name: &str) -> Done<bool> {
    let class = make(object, "builtins:type", json!([object])).await?;
    Ok(method(class.as_ref(), name).await?.is_some())
}

/// A message to an agent that waits for an answer.
struct Question<'a> {
    gateway: Gateway<'a>,
    event: Live<'a>,
    source: Live<'a>,
    key: Value,
    /// Answered, a wrong choice, no choice at all, and the answer of a question without an answer.
    outcomes: [Value; 4],
}

impl Question<'_> {
    /// An empty text means that the agent has the answer and goes on. `None` means that the message is no answer.
    async fn answer(&self) -> Done<Value> {
        let this = &self.gateway.this;
        let module = |name: &str| {
            let name = format!("approval.clarify_gateway:{name}");
            self.gateway.name(&name)
        };
        let named = json!({"include_choice_prompts": true});
        let find = module("get_pending_for_session");
        let Ok(Some(question)) = except(find.make_named("", [&self.key], named).await)? else {
            return Ok(Value::Null);
        };
        let id: Value = question.field("clarify_id").await?;
        if is_true(&this.call("_refused_clarify", (&self.event, &id)).await?) {
            return Ok(Value::Null);
        }
        let Truth(has_voice) = this
            .call("_pending_event_audio_paths", [&self.event])
            .await?;
        let answer: Value = this
            .call("_prepare_clarify_reply_text", [&self.event])
            .await?;
        if has_voice && !is_true(&answer) {
            return self
                .keep(&id, "voice transcription produced no usable text")
                .await;
        }
        let is_command = answer
            .as_str()
            .is_some_and(|answer| answer.starts_with('/'));
        if !is_true(&answer) || is_command {
            return Ok(Value::Null);
        }
        // The voice message took some time, and the agent can have another question by now.
        let outcome: Value = module("attempt_text_response")
            .call("", (&id, &answer))
            .await?;
        let [resolved, wrong_choice, no_choice, _] = &self.outcomes;
        if outcome == *resolved {
            let [key, name] = [text(this, &self.key).await?, text(this, &id).await?];
            tracing::info!("Gateway intercepted clarify text response (session={key}, id={name})");
            self.show_answer(&question, &id, answer).await?;
            return Ok("".into());
        }
        if outcome == *wrong_choice {
            return self.keep(&id, "invalid selection attempt").await;
        }
        if outcome == *no_choice {
            // The turn can end while Hermes takes the question back.
            let turn: Value = this
                .call("_current_session_run_generation", [&self.key])
                .await?;
            let release = "_release_pending_clarify";
            if is_true(&this.call(release, (&question, &self.source)).await?) {
                // The message takes over this turn, also when the settings say that messages wait.
                self.event.set("_clarify_superseded", turn).await?;
            }
        }
        Ok(Value::Null)
    }

    /// The question stays open.
    async fn keep(&self, id: &Value, why: &str) -> Done<Value> {
        let this = &self.gateway.this;
        let [key, id] = [text(this, &self.key).await?, text(this, id).await?];
        tracing::info!("Gateway retained pending clarify after {why} (session={key}, id={id})");
        Ok("".into())
    }

    /// The app shows again that the agent works, and the question has the answer in place of its buttons.
    async fn show_answer(&self, question: &Live<'_>, id: &Value, answer: Value) -> Done<()> {
        let args = [Object::argument("source")];
        let Some(bot) = self
            .gateway
            .this
            .make("_delivery_adapter_for", args)
            .await?
        else {
            return Ok(());
        };
        let resume = async {
            let chat: Value = self.source.field("chat_id").await?;
            bot.call::<Value>("resume_typing_for_chat", [chat]).await
        };
        if except(resume.await)?.is_err() {
            tracing::debug!("Failed to resume typing after clarify response");
        }
        if !has_in_class(&bot, RETIRE).await? {
            return Ok(());
        }
        let retire = async {
            let known: Value = question.field("response").await?;
            let has_answer = is_true(&known) && known != self.outcomes[3];
            let named = json!({"response": if has_answer { known } else { answer }});
            let words = self.gateway.say("gateway.clarify.answered", named).await?;
            bot.call::<Value>(RETIRE, (id, words)).await
        };
        if except(retire.await)?.is_err() {
            tracing::debug!("Failed to retire clarify card after typed answer");
        }
        Ok(())
    }
}
