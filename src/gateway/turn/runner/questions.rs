//! The agent asks the person: a question with some choices, or a dangerous command that needs a yes.
//!
//! The agent waits in its own thread, and the question goes out on the event loop.

use serde_json::{Value, json};

use super::{
    super::tools::{all_of, attributes, or_log, or_nothing, quiet, some, tell},
    wire::Owner,
};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
        steps::member,
    },
    delivery::objects::shown,
    python::str_of,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const FALLBACK: &str =
    "gateway.run_turn_runner:TurnRunner._ask_clarify_question.<locals>._text_fallback";
const NO_SURFACE: &str = "gateway.run_turn_runner_clarify_delivery:UNDELIVERED_NO_SURFACE";
const DELIVERY: &str = "gateway.run_turn_runner_clarify_delivery";
const DECLINED: &str = "gateway.run_turn_runner:_ExecApprovalDeclined";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_runner:_settled_result",
        |call, outcome: Value| async {
            if outcome == "ambiguous" {
                return Ok(None);
            }
            let named = json!({"timeout": 0});
            let result = Live::argument(call, "fut");
            Ok(quiet(result.make_named("result", (), named).await)?.flatten())
        }
    )
    .keeps(&["fut"]),
    turn!(
        "gateway.run_turn_runner:_renders_exec_approval_buttons",
        |call| async {
            let class = Live::argument(call, "adapter_cls");
            if let Some(has_buttons) = class.method("supports_exec_approval_buttons").await? {
                let base = Object::name("gateway.platforms.base:BasePlatformAdapter");
                let is_known = "builtins:issubclass";
                if class.function(is_known, (&class, base)).await? {
                    return has_buttons.says("", ()).await;
                }
            }
            Ok(class.child("send_exec_approval").await?.is_some())
        }
    )
    .keeps(&["adapter_cls"]),
    turn!(
        "gateway.run_turn_runner:_clarify_expired_notice",
        |call| async { text(&Live::name(call, "gateway.run_turn_runner:t"), "expired").await }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._send_shared_clarify",
        |call| async {
            let [run, entry] = ["self", "entry"].map(|name| Live::argument(call, name));
            let part = |name| run.other(&format!("{DELIVERY}:{name}"));
            tell(&part("await_clarify_context"), "", [&run]).await?;
            if !part("clarify_card_still_wanted")
                .says("", (&run, &entry))
                .await?
            {
                return part("withdrawn_result").make("", ()).await;
            }
            let named = all_of(call, "kwargs").await?;
            let adapter = run.part("_ctx._status_adapter").await?;
            let card = adapter
                .later_named("send_clarify", (), named.into())
                .await?;
            part("deliver_clarify").make("", (&run, &entry, card)).await
        }
    )
    .keeps(&["entry", "kwargs"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._clarify_callback_sync",
        |call, questions: Vec<Dictionary>| async {
            let run = Live::argument(call, "self");
            Box::pin(ask_all(&run, &questions)).await
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._ask_clarify_question",
        |call, choices: Value, rearm: Truth| async {
            let run = Live::argument(call, "self");
            let context = run.given("self._ctx");
            let Some(adapter) = context.child("_status_adapter").await? else {
                let items = (json!(Object::name(NO_SURFACE)), false);
                return Ok(Tuple { items });
            };
            if !adapter.is_true().await? {
                let items = (json!(Object::name(NO_SURFACE)), false);
                return Ok(Tuple { items });
            }
            let question = Question {
                key: context.field::<Value>("session_key").await?,
                chat: context.field("_status_chat_id").await?,
                run,
                adapter,
            };
            let items = Box::pin(question.ask(choices, rearm.0)).await?;
            Ok(Tuple { items })
        }
    ),
    inner!(FALLBACK, |call| async {
        let [run, entry] = ["self", "entry"].map(|name| Live::argument(call, name));
        let named: Value = all_of(call, "card").await?.into();
        let adapter = Object::argument("self._ctx._status_adapter");
        let make = run.other("gateway.run_turn_runner_clarify_delivery:text_fallback_coro");
        let Some(work) = make.later_named("", [adapter], named).await? else {
            return Ok(None);
        };
        let deliver = run.other("gateway.run_turn_runner_clarify_delivery:deliver_clarify");
        let deliver = deliver.later("", (&run, entry, &work)).await?;
        let failed = "Clarify text fallback failed to schedule";
        let sent = run.make("_schedule", (deliver, failed)).await?;
        if sent.is_none() {
            tell(&work, "close", ()).await?;
        }
        Ok(sent)
    })
    .keeps(&["entry", "card"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._approval_notify_sync",
        |call| async {
            let run = Live::argument(call, "self");
            let request = Object::argument("approval_data");
            let Some(owner) = Owner::of(&run).await? else {
                return tell(&run, "_render_approval_sync", [request]).await;
            };
            let args = (&owner.session, &owner.generation);
            tell(&owner.authority, "check_approval_generation", args).await?;
            // If the chat app refuses the question, no other place may answer it.
            tell(&run, "_render_approval_sync", [&request]).await?;
            let limit = "gateway.local_viewer_events:prompt_timeout_s";
            let limit: Value = run.function(limit, (&run, "approval")).await?;
            let key = Object::argument("self._ctx.session_key");
            let args = (&owner.session, &owner.generation, key, request);
            let named = json!({"timeout_s": limit});
            let register = owner.authority.make_named("register_approval", args, named);
            register.await.map(drop)
        }
    )
    .keeps(&["approval_data"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._render_approval_sync",
        |call, background: Truth| async {
            let run = Live::argument(call, "self");
            let context = run.given("self._ctx");
            let adapter = context.part("_status_adapter").await?;
            Box::pin(approve(call, &run, &context, &adapter, background.0)).await
        }
    )
    .keeps(&["approval_data"]),
];

/// A text about a question, in the language of the person.
async fn text(say: &Live<'_>, name: &str) -> Done<Value> {
    say.call("", [format!("gateway.clarify.{name}")]).await
}

/// Asks one question after the other. It stops at the first one that the person does not answer.
async fn ask_all(run: &Live<'_>, questions: &[Dictionary]) -> Done<Value> {
    if run
        .other("gateway.run_turn_runner:_finite_viewer_turn")
        .says("", ())
        .await?
    {
        // The program that shows this turn ends, so nobody can answer.
        let reply = "gateway.session_finite:finite_clarify_reply";
        return run.function(reply, ()).await;
    }
    let has_panel = run.other("gateway.session_cli_turn:clarify_batch_turn");
    if has_panel.says("", [run]).await? {
        let ask = "gateway.session_clarify_batch:ask_clarify_batch";
        return run
            .function(ask, (run, Object::argument("questions")))
            .await;
    }
    let is_local = member(run, "_ctx.source.platform").await? == "local";
    let hint = if is_local {
        String::new()
    } else {
        let hint = text(&run.other("gateway.run_turn_runner:t"), "skip_hint").await?;
        format!("\n{}", str_of(&hint))
    };
    let mut answers = Dictionary::default();
    let mut reply = Dictionary::default();
    reply.put("answers", json!({}));
    reply.put("outcome", "submitted");
    for (index, entry) in questions.iter().enumerate() {
        let question = format!("{}{hint}", str_of(&entry.value("question")));
        let args = (
            question,
            entry.value("choices"),
            entry.some("multi_select").is_some(),
        );
        let named = json!({"rearm": index + 1 == questions.len()});
        let answer: Tuple<(Value, Truth)> =
            run.call_named("_ask_clarify_question", args, named).await?;
        let (answer, Truth(is_answered)) = answer.items;
        if answer == "\0cancelled" {
            reply.put("outcome", "cancelled");
            break;
        }
        if !is_answered {
            let known = [
                "UNDELIVERED",
                "UNDELIVERED_DECLINED",
                "UNDELIVERED_NO_SURFACE",
            ];
            let known = known.map(|name| Object::name(&format!("{DELIVERY}:{name}")));
            let known: Vec<Value> = run.function("builtins:list", [known]).await?;
            let outcome = if known.contains(&answer) {
                "undelivered"
            } else {
                "timed_out"
            };
            reply.put("outcome", outcome);
            reply.put("notice", answer);
            break;
        }
        let answer = Some(answer).filter(|answer| answer != "\0skipped");
        answers.set(entry.value("qid"), json!(answer));
    }
    reply.put("answers", answers);
    Ok(reply.into())
}

/// One question in the chat.
struct Question<'a> {
    run: Live<'a>,
    adapter: Live<'a>,
    key: Value,
    chat: Value,
}

impl Question<'_> {
    /// Sends the question and waits for the answer. The second value says whether there is one.
    async fn ask(&self, choices: Value, is_last: bool) -> Done<(Value, bool)> {
        let (run, key) = (&self.run, or_nothing(&self.key));
        let id: String = run
            .other("uuid:uuid4")
            .part_of("", ())
            .await?
            .field("hex")
            .await?;
        let id: String = id.chars().take(10).collect();
        let choices = if is_true(&choices) {
            run.function("builtins:list", [choices]).await?
        } else {
            Value::Null
        };
        let card = json!({
            "chat_id": self.chat,
            "question": Object::argument("question"),
            "choices": choices,
            "clarify_id": id,
            "session_key": key,
            "metadata": Object::argument("self._ctx._status_thread_metadata"),
        });
        let is_multiple: Truth = run
            .function("builtins:bool", [Object::argument("multi_select")])
            .await?;
        let named = json!({
            "clarify_id": id,
            "session_key": key,
            "question": Object::argument("question"),
            "choices": choices,
            "multi_select": is_multiple.0,
        });
        let register = run.other("approval.clarify_gateway:register");
        let entry = register.make_named("", (), named).await?;
        self.make_place().await?;
        let work = run.later_named("_send_shared_clarify", [&entry], card.clone());
        let work = work.await?;
        let sent = run
            .make("_schedule", (work, "Clarify send failed to schedule"))
            .await?;
        let known = json!({"self": run, "entry": entry, "card": card});
        let fallback = run.callback(FALLBACK, known, &[]).await?;
        let named = json!({
            "clarify_id": id,
            "session_key": key,
            "clarify_mod": Object::name("approval:clarify_gateway"),
            "fallback": fallback,
        });
        let wait = run.other("gateway.run_turn_runner_clarify_delivery:_clarify_send_then_wait");
        let answer: Tuple<(Value, Value)> = wait.call_named("", [sent], named).await?;
        if let Some(owner) = Owner::of(run).await? {
            let live = owner
                .authority
                .part_of("sessions.__getitem__", [&owner.session])
                .await?;
            let args = (&owner.session, &owner.generation);
            live.make("controls.snapshot", args).await?;
            let settle = "gateway.session_prompt_restore:settle_prompt";
            run.made_by(settle, (&owner.authority, &owner.session, &id))
                .await?;
        }
        let (answer, is_answered) = answer.items;
        let is_answered = is_true(&is_answered);
        if !is_answered {
            self.retire(&id).await?;
        } else if is_last {
            self.go_on().await?;
        }
        Ok((answer, is_answered))
    }

    /// The text that the agent wrote before comes above the question, and the chat stops to show that the agent types.
    async fn make_place(&self) -> Done<()> {
        let run = &self.run;
        let say = run.other("gateway.run_turn_runner:t");
        let below = text(&say, "native_stream_placeholder").await?;
        let named = json!({"reopen": true});
        let close = "_close_native_stream_boundary";
        run.make_named(close, ("Clarify", below), named).await?;
        let pause = "pause_typing_for_chat";
        quiet(self.adapter.make(pause, [&self.chat]).await)?;
        let writer = run.make("_stream_consumer", ()).await?;
        if let Some(writer) = writer
            && let Some(flush) = writer.method("flush_pending_sync").await?
        {
            let named = json!({"timeout": 3.0});
            let done = flush.make_named("", (), named).await;
            or_log(done, "Stream-consumer flush before clarify prompt failed")?;
        }
        Ok(())
    }

    /// Nobody answered, so the question in the chat must not look open.
    async fn retire(&self, id: &str) -> Done<()> {
        let run = &self.run;
        let class = run.made_by("builtins:type", [&self.adapter]).await?;
        let Some(class) = class else { return Ok(()) };
        let Some(retire) = class.method("retire_clarify_card").await? else {
            return Ok(());
        };
        let notice = "gateway.run_turn_runner:_clarify_expired_notice";
        let notice: Value = run.function(notice, ()).await?;
        let work = retire.later("", (&self.adapter, id, notice)).await?;
        let failed = "Clarify card retire failed to schedule";
        run.make("_schedule", (work, failed)).await.map(drop)
    }

    /// The agent goes on, and the chat shows at once that it types.
    async fn go_on(&self) -> Done<()> {
        if let Some(writer) = self.run.make("_stream_consumer", ()).await? {
            let done = writer.make("request_reopen_seed", ()).await;
            or_log(done, "request_reopen_seed after clarify answer failed")?;
        }
        let done = self
            .adapter
            .make("resume_typing_for_chat", [&self.chat])
            .await;
        or_log(done, "resume_typing_for_chat after clarify answer failed")?;
        Ok(())
    }
}

/// A dangerous command that waits for a yes.
struct Approval<'a> {
    run: Live<'a>,
    context: Live<'a>,
    adapter: Live<'a>,
    chat: Value,
    key: String,
    id: Value,
    command: Value,
    reason: Value,
    /// What the person can choose besides "once".
    flags: Dictionary,
}

/// Asks the person for a yes, with buttons or with a text. A command in the background fails if nobody gets the
/// question.
async fn approve<'a>(
    call: &'a Call,
    run: &Live<'a>,
    context: &Live<'a>,
    adapter: &Live<'a>,
    in_background: bool,
) -> Done<()> {
    let chat: Value = context.field("_status_chat_id").await?;
    if !in_background {
        // Slack closes the field for the answer while the agent types.
        tell(adapter, "pause_typing_for_chat", [&chat]).await?;
        run.make("_close_native_stream_boundary", ["Approval"])
            .await?;
    }
    let request = Live::argument(call, "approval_data");
    let hide = run.other("gateway.run:_redact_approval_command");
    let command: Value = request.call("get", ("command", "")).await?;
    let command: Value = hide.call("", [command]).await?;
    let reason: Value = request.call("get", ["description"]).await?;
    let mut reason: Value = hide.call("", [reason]).await?;
    if !is_true(&reason) {
        let usual = "gateway.run_turn_runner:ea_default_reason_text";
        reason = run.function(usual, ()).await?;
    }
    if run.is_on("_runner._voice_realtime_controllers").await? {
        let args = (context, "Hermes needs your approval in Discord.");
        run.make("_runner._notify_voice_realtime_blocked", args)
            .await?;
    }
    let mut flags = Dictionary::default();
    for (name, usual) in [
        ("allow_permanent", true),
        ("allow_session", true),
        ("smart_denied", false),
    ] {
        flags.put(name, request.call::<Value>("get", (name, usual)).await?);
    }
    let key: Value = context.field("session_key").await?;
    let approval = Approval {
        run: run.clone(),
        context: context.clone(),
        adapter: adapter.clone(),
        chat,
        key: or_nothing(&key),
        id: request.call("get", ["request_id"]).await?,
        command,
        reason,
        flags,
    };
    let class = run.made_by("builtins:type", [adapter]).await?;
    let has_buttons = run.other("gateway.run_turn_runner:_renders_exec_approval_buttons");
    if has_buttons.says("", [class]).await? {
        match except(approval.with_buttons().await)? {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            // The chat app refused this place, so the text must not go there too.
            Err(error) if error.is(DECLINED) => return Err(error),
            Err(error) => {
                tracing::warn!(
                    "Button-based approval failed, falling back to text: {}",
                    error.text()
                );
            }
        }
    }
    if let Err(error) = except(approval.with_text(in_background).await)? {
        tracing::error!("Failed to send approval request: {}", error.text());
        if in_background {
            return Err(error);
        }
    }
    Ok(())
}

impl Approval<'_> {
    /// What happened to the question. A question without an answer of the chat app can still be there.
    async fn outcome(&self, sent: Option<&Live<'_>>) -> Done<String> {
        let read = self.run.other("gateway.run:_approval_send_outcome");
        let named = json!({"timeout": 15});
        read.call_named("", [sent], named).await
    }

    /// Says later in the chat that the time is over, if nobody answers.
    async fn watch(&self, message: Value) -> Done<()> {
        let watch = "gateway.run_turn_runner_approval_settle:register_timeout_notice";
        let named = json!({"command": self.command, "card_message_id": message});
        let args = (&self.run, Object::argument("approval_data"));
        let watch = self.run.other(watch);
        watch.make_named("", args, named).await.map(drop)
    }

    /// `false` means that the chat needs the question as a text.
    async fn with_buttons(&self) -> Done<bool> {
        let (run, id) = (&self.run, &self.id);
        let mut named = self.flags.clone();
        for (name, value) in [
            ("chat_id", self.chat.clone()),
            ("command", self.command.clone()),
            ("session_key", self.key.clone().into()),
            ("description", self.reason.clone()),
            (
                "metadata",
                json!(Object::argument("self._ctx._status_thread_metadata")),
            ),
            ("request_id", id.clone()),
        ] {
            named.put(name, value);
        }
        let adapter = &self.adapter;
        let work = adapter.later_named("send_exec_approval", (), named.into());
        let work = work.await?;
        let failed = "send_exec_approval scheduling error";
        let Some(sent) = run.make("_schedule", (work, failed)).await? else {
            let text = "send_exec_approval: loop unavailable";
            return Err(HermesError::new("builtins:RuntimeError", text));
        };
        match self.outcome(Some(&sent)).await?.as_str() {
            "sent" => {
                let named = json!({"timeout": 0});
                let result = sent.make_named("result", (), named).await?;
                let message: Option<Value> = match result {
                    Some(result) => result.known_field("message_id").await?,
                    None => None,
                };
                let message = message.unwrap_or_default();
                let place = self.context.child("_status_thread_metadata").await?;
                let thread: Value = match place {
                    Some(place) => place.call("get", ["thread_id"]).await?,
                    None => Value::Null,
                };
                let key: Value = self.context.field("session_key").await?;
                let [message_text, id, key, chat, thread] =
                    [&message, id, &key, &self.chat, &thread].map(shown);
                tracing::info!(
                    "Exec approval card delivered (message_id={message_text}, request_id={id}, session={key}, \
                     requested_chat={chat}, requested_thread={thread})"
                );
                self.watch(message).await?;
                Ok(true)
            }
            "ambiguous" => {
                tracing::warn!(
                    "Button-based approval send timed out — treating as possibly-delivered (no re-send; the \
                     prompt stays armed for a late tap)"
                );
                Ok(true)
            }
            "declined" => {
                tracing::warn!(
                    "Button-based approval DECLINED by the connector's egress guard — not falling back to text \
                     (the destination is not approved for this connection)"
                );
                // The error ends the wait of the agent, so the command does not run.
                let text =
                    "exec approval undeliverable: connector egress declined this destination";
                Err(HermesError::new(DECLINED, text))
            }
            _ => {
                tracing::warn!(
                    "Button-based approval failed (send returned error), falling back to text"
                );
                Ok(false)
            }
        }
    }

    async fn with_text(&self, in_background: bool) -> Done<()> {
        let run = &self.run;
        let prefix: Option<Value> = self.adapter.known_field("typed_command_prefix").await?;
        let args = (
            &self.adapter,
            &self.chat,
            &self.key,
            &self.id,
            &self.command,
            &self.reason,
            prefix.unwrap_or_else(|| "/".into()),
        );
        let write = run.other("gateway.run_turn_runner_approval_text:approval_text_prompt");
        let text: Value = write
            .call_named("", args, self.flags.clone().into())
            .await?;
        let place: Value = self.context.field("_status_thread_metadata").await?;
        let mut place = Dictionary::or_empty(some(&place));
        place.put("is_approval_prompt", true);
        let mark = "gateway.run:_interim_metadata";
        let place: Value = run.function(mark, [place]).await?;
        let named = json!({"metadata": place});
        let work = self.adapter.later_named("send", (&self.chat, text), named);
        let work = work.await?;
        let failed = "Approval text-send scheduling error";
        let sent = run.make("_schedule", (work, failed)).await?;
        let outcome = self.outcome(sent.as_ref()).await?;
        if let Some(sent) = &sent {
            self.note(sent, &outcome).await?;
            self.watch(Value::Null).await?;
        }
        if in_background && outcome != "sent" && outcome != "ambiguous" {
            let text = "Approval notification was not delivered";
            return Err(HermesError::new("builtins:RuntimeError", text));
        }
        Ok(())
    }

    /// Writes into the log what happened to the text.
    async fn note(&self, sent: &Live<'_>, outcome: &str) -> Done<()> {
        let settled = "gateway.run_turn_runner:_settled_result";
        let result = self.run.made_by(settled, (sent, outcome)).await?;
        let [is_there, message, error] = match &result {
            Some(result) => attributes(result, ["success", "message_id", "error"]).await?,
            None => Default::default(),
        };
        let key: Value = self.context.field("session_key").await?;
        let [is_there, message, error, id, key] =
            [&is_there, &message, &error, &self.id, &key].map(shown);
        let line = format!(
            "Exec approval text prompt send (success={is_there}, outcome={outcome}, message_id={message}, \
             error={error}, request_id={id}, session={key})"
        );
        if outcome == "sent" {
            tracing::info!("{line}");
        } else {
            tracing::warn!("{line}");
        }
        Ok(())
    }
}
