//! The question "may I run this command?" as a text, and the message that its time is over. It is all of
//! `gateway/run_turn_runner_approval_text.py`, all of `gateway/run_turn_runner_approval_settle.py` and all of
//! `gateway/run_turn_runner_approval_transport.py` of Hermes.

use serde_json::{Value, json};

use super::{
    Result,
    approval::{FenceSearch, fence, may_lose_the_end, own_deadline, own_text, timed_out},
    caught,
    objects::shown,
    python_text::len,
    values::{dictionary, is_true},
};
use crate::gateway::rules::{
    Call, Rule,
    live::Live,
    values::{Dict, Tuple},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_turn_runner_approval_text:approval_text_prompt",
        &[],
        |call,
         chat_id: Value,
         session_key: Value,
         request_id: Value,
         command: String,
         description: String,
         prefix: Value,
         flags: Dict| async {
            let adapter = Live::argument(call, "adapter");
            let does_split: Option<Value> = adapter.known_field("splits_long_messages").await?;
            if does_split.is_none_or(|does_split| is_true(&does_split)) {
                let write = Live::name(call, "gateway.run:_format_exec_approval_fallback");
                let args = json!([command, description, prefix]);
                let text: String = write.call_named("", args, flags.0.clone().into()).await?;
                if !may_lose_the_end(&adapter, &chat_id, &text).await? {
                    return Ok(text);
                }
            }
            let is_on = |name: &str, default| flags.0.get(name).map_or(default, is_true);
            let choices = Choices {
                has_always: is_on("allow_permanent", true),
                has_session: is_on("allow_session", true),
                is_risky: is_on("smart_denied", false),
                prefix,
            };
            let question = Question::of(call, &chat_id, choices).await?;
            let (text, is_only_deny) = question.write(&command, &description).await?;
            if is_only_deny {
                let limit = "approval.gate:restrict_gateway_approval_text_to_deny";
                let args = json!([session_key, request_id]);
                let _: Value = Live::name(call, limit).call("", args).await?;
            }
            Ok(text)
        }
    ),
    flow!(
        "gateway.run_turn_runner_approval_text:_cutting_text_prompt",
        &[],
        |call,
         chat_id: Value,
         command: String,
         description: String,
         prefix: Value,
         allow_permanent: Value,
         allow_session: Value,
         smart_denied: Value| async {
            let choices = Choices {
                has_always: is_true(&allow_permanent),
                has_session: is_true(&allow_session),
                is_risky: is_true(&smart_denied),
                prefix,
            };
            let question = Question::of(call, &chat_id, choices).await?;
            Ok(Tuple {
                items: question.write(&command, &description).await?,
            })
        }
    ),
    flow!(
        "gateway.run_turn_runner_approval_settle:register_timeout_notice",
        &[],
        |call, approval_data: Dict, command: Value, card_message_id: Value| async {
            let runner = Live::argument(call, "runner");
            let request = approval_data.0.get("request_id").filter(|id| is_true(id));
            let session: Value = runner.field("_ctx.session_key").await?;
            let (Some(request), true) = (request, is_true(&session)) else {
                return Ok(());
            };
            let timeout = match approval_data.0.get("timeout_s") {
                Some(timeout) if !timeout.is_null() => timeout.clone(),
                _ => {
                    let name = "gateway.run_turn_runner_approval_settle:approval_timeout_seconds";
                    Live::name(call, name).call("", json!([])).await?
                }
            };
            let reason = approval_data.0.get("description");
            let reason = match reason.filter(|reason| is_true(reason)) {
                Some(reason) => reason.clone(),
                None => own_text(call, "default_reason", json!({})).await?.into(),
            };
            let known = json!({
                "runner": runner,
                "command": command,
                "card_message_id": card_message_id,
                "timeout_s": timeout,
                "reason": reason,
            });
            let settle = runner.callback(SETTLE, known, &["answer"]).await?;
            let register = Live::name(call, "approval.gate:register_gateway_settle");
            let _: Value = register.call("", json!([session, request, settle])).await?;
            Ok(())
        }
    ),
    inner!(SETTLE, &[], |call, answer: String| async {
        let runner = Live::argument(call, "runner");
        // The other answers have an own message. After /stop or /new, the chat belongs to a newer turn.
        if answer != "timeout" || !is_current(&runner).await? {
            return Ok(());
        }
        let known = |name| Live::argument(call, name);
        let notice = Live::name(
            call,
            "gateway.run_turn_runner_approval_settle:_post_timeout_notice",
        );
        let args = json!([
            runner.part("_ctx").await?,
            known("command"),
            known("card_message_id"),
            known("timeout_s"),
            known("reason"),
        ]);
        let notice = notice.part_of("", args).await?;
        let args = json!([notice, "Approval timeout notice scheduling error"]);
        let _: Value = runner.call("_schedule", args).await?;
        Ok(())
    }),
    flow!(
        "gateway.run_turn_runner_approval_settle:_post_timeout_notice",
        &[],
        |call, command: String, card_message_id: Value, timeout_s: Value, reason: String| async {
            let context = Live::argument(call, "ctx");
            let adapter = context.part("_status_adapter").await?;
            let source: Option<Live<'_>> = context.child("source").await?;
            let is_allowed = Live::name(call, "gateway.bot_peer_notices:automatic_notices_allowed");
            if !is_true(&is_allowed.call("", json!([source])).await?) {
                return Ok(());
            }
            let notice = timed_out(call, timeout_s).await?;
            let metadata: Value = context.field("_status_thread_metadata").await?;
            let interim = Live::name(call, "gateway.run:_interim_metadata");
            let metadata: Value = interim.call("", json!([metadata])).await?;
            let chat: Value = context.field("_status_chat_id").await?;
            let post = async {
                if is_true(&card_message_id) {
                    let card = Card {
                        adapter: &adapter,
                        chat: &chat,
                        message: &card_message_id,
                    };
                    if card.end(&notice, &command, &reason).await? {
                        return Ok(());
                    }
                }
                let named = json!({"metadata": metadata});
                let args = json!([chat, notice]);
                adapter.make_named("send", args, named).await.map(drop)
            };
            if caught(post.await)?.is_err() {
                tracing::debug!("Approval timeout notice failed");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_turn_runner_approval_settle:_timed_out_card_body",
        &[],
        |call, chat_id: Value, notice: String, command: String, reason: String| async {
            let adapter = Live::argument(call, "adapter");
            ended_card(&adapter, &chat_id, &notice, &command, &reason).await
        }
    ),
    flow!(
        "gateway.run_turn_runner_approval_settle:_edit_card",
        &[],
        |call,
         chat_id: Value,
         message_id: Value,
         notice: String,
         command: String,
         reason: String| async {
            let card = Card {
                adapter: &Live::argument(call, "adapter"),
                chat: &chat_id,
                message: &message_id,
            };
            card.end(&notice, &command, &reason).await
        }
    ),
    flow!(
        "gateway.run_turn_runner_approval_transport:approval_transport",
        &[],
        |call| transport(call)
    ),
    inner!(NOTIFY, &[], |call, data: Value| async {
        let turn = Live::argument(call, "turn");
        turn.call::<Value>("_approval_notify_sync", json!([data]))
            .await
    }),
    inner!(NOTIFY_LATER, &[], |call| async {
        let presenter = Live::argument(call, "presenter");
        if presenter.child("_ctx._status_adapter").await?.is_none() {
            return Err(crate::gateway::rules::HermesError::new(
                "builtins:RuntimeError",
                "Approval notification unavailable: no chat can show this prompt",
            ));
        }
        let args = json!([Live::argument(call, "data")]);
        let named = json!({"background": true});
        let _: Value = presenter
            .call_named("_render_approval_sync", args, named)
            .await?;
        Ok(())
    }),
    inner!(IS_CURRENT, &[], |_call| async { Ok(true) }),
];

const SETTLE: &str =
    "gateway.run_turn_runner_approval_settle:register_timeout_notice.<locals>.settle";
const NOTIFY: &str =
    "gateway.run_turn_runner_approval_transport:approval_transport.<locals>.notify";
const NOTIFY_LATER: &str =
    "gateway.run_turn_runner_approval_transport:approval_transport.<locals>.background_notify";
const IS_CURRENT: &str =
    "gateway.run_turn_runner_approval_transport:approval_transport.<locals>.<lambda>";

/// Whether the turn of this runner still owns the chat.
pub(super) async fn is_current(runner: &Live<'_>) -> Result<bool> {
    let context = runner.part("_ctx").await?;
    match context.method("_run_still_current").await? {
        Some(is_current) => Ok(is_true(&is_current.call("", json!([])).await?)),
        None => Ok(true),
    }
}

/// The answers that the person can give.
struct Choices {
    has_always: bool,
    has_session: bool,
    /// The check of Hermes said no, so the question has fewer answers and another title.
    is_risky: bool,
    /// `/`, or another letter in an app that keeps `/` for itself.
    prefix: Value,
}

/// The question for an adapter that cuts a long text. The answers come before the command, so a cut never takes them.
struct Question<'a> {
    call: &'a Call,
    size: Live<'a>,
    most: i64,
    heading: String,
    choices: Vec<String>,
}

impl<'a> Question<'a> {
    async fn of(call: &'a Call, chat: &Value, choices: Choices) -> Result<Self> {
        let adapter = Live::argument(call, "adapter");
        let most = adapter
            .call("max_message_length_for_chat", json!([chat]))
            .await?;
        let size = adapter
            .part_of("message_len_fn_for_chat", json!([chat]))
            .await?;
        let heading = if choices.is_risky {
            own_text(call, "smart_deny_heading", json!({})).await?
        } else {
            format!("⚠️ **{}**", own_text(call, "header", json!({})).await?)
        };
        let mut keys = vec!["text_choice_once"];
        if choices.has_session && !choices.is_risky {
            keys.push("text_choice_session");
            if choices.has_always {
                keys.push("text_choice_always");
            }
        }
        keys.push("text_choice_deny");
        let mut texts = Vec::new();
        for key in keys {
            texts.push(own_text(call, key, json!({"prefix": choices.prefix})).await?);
        }
        Ok(Self {
            call,
            size,
            most,
            heading,
            choices: texts,
        })
    }

    async fn size(&self, text: &str) -> Result<i64> {
        self.size.call("", json!([text])).await
    }

    async fn with(
        &self,
        choices: &[String],
        notice: &str,
        reason: &str,
        command: &str,
        fence: &str,
    ) -> Result<String> {
        let choices = match choices {
            [only] => format!("{only}.\n"),
            [first @ .., last] => {
                let joiner = own_text(self.call, "text_choice_joiner", json!({})).await?;
                let last = json!({"choice": last});
                first.join(&joiner) + &own_text(self.call, "text_choice_last", last).await?
            }
            [] => String::new(),
        };
        let deadline = own_deadline(self.call).await?;
        let label = own_text(self.call, "reason_label", json!({})).await?;
        let heading = &self.heading;
        Ok(format!(
            "{heading}\n\n{choices}{notice}{deadline}\n\n{label}: {reason}\n{fence}\n{command}\n{fence}"
        ))
    }

    /// The text, and whether "Deny" is the only answer.
    async fn write(&self, command: &str, reason: &str) -> Result<(String, bool)> {
        let own_fence = fence(command);
        let full = self.with(&self.choices, "", reason, command, &own_fence);
        let full = full.await?;
        if self.size(&full).await? <= self.most {
            return Ok((full, false));
        }
        let deny = &self.choices[self.choices.len() - 1..];
        let notice = own_text(self.call, "text_prompt_deny_only", json!({})).await? + "\n";
        let whole = self.with(deny, &notice, reason, command, &own_fence);
        let whole = whole.await?;
        if self.size(&whole).await? <= self.most {
            return Ok((whole, true));
        }
        let total = json!({"total": len(command)});
        let notice = own_text(self.call, "truncated_deny_only", total).await? + "\n";
        // The notice says that the command is shorter, so it must be shorter.
        let longest = self.size(command).await? - 1;
        let dots = self.size("...").await?;
        let fit = async |fence: String| {
            let frame = self.with(deny, &notice, reason, "", &fence).await?;
            let room = self.most - self.size(&frame).await? - dots;
            let args = json!([command, longest.min(room).max(0), self.size]);
            let start = Live::name(self.call, "gateway.platforms.base:fit_prefix");
            start.call::<String>("", args).await
        };
        let mut search = FenceSearch::of(command);
        while let Some(fence) = search.next() {
            search.note(&fit(fence).await?);
        }
        let shown = fit(search.last()).await?;
        let fence = fence(&shown);
        let text = self.with(deny, &notice, reason, &shown, &fence).await?;
        Ok((text, true))
    }
}

/// A card with buttons in the chat.
struct Card<'a> {
    adapter: &'a Live<'a>,
    chat: &'a Value,
    message: &'a Value,
}

impl Card<'_> {
    /// Changes the card to "the time is over". `false` means that the notice must go out as a new message.
    async fn end(&self, notice: &str, command: &str, reason: &str) -> Result<bool> {
        let Some(edit) = self.adapter.child("edit_message").await? else {
            return Ok(false);
        };
        let edited = async {
            let text = ended_card(self.adapter, self.chat, notice, command, reason).await?;
            let args = json!([self.chat, self.message, text]);
            edit.make_named("", args, json!({"finalize": true})).await
        };
        let Ok(result) = caught(edited.await)? else {
            tracing::debug!("Approval card edit failed; sending the notice as a new message");
            return Ok(false);
        };
        let Some(result) = result else {
            return Ok(false);
        };
        let is_done: Option<Value> = result.known_field("success").await?;
        let raw: Option<Value> = result.known_field("raw_response").await?;
        let raw = raw.as_ref().and_then(dictionary);
        let is_skipped = raw.and_then(|raw| raw.get("skipped")).is_some_and(is_true);
        Ok(is_done.is_some_and(|is_done| is_true(&is_done)) && !is_skipped)
    }
}

/// The notice, and under it the reason and the command. It must fit in one message of the app.
async fn ended_card(
    adapter: &Live<'_>,
    chat: &Value,
    notice: &str,
    command: &str,
    reason: &str,
) -> Result<String> {
    let (command, reason) = (without_fences(command), without_fences(reason));
    let size = adapter
        .part_of("message_len_fn_for_chat", json!([chat]))
        .await?;
    let measure = async |text: &str| size.call::<i64>("", json!([text])).await;
    let fit = async |text: &str, most: i64| {
        let start = adapter.other("gateway.run_turn_runner_approval_settle:fit_prefix");
        start
            .call::<String>("", json!([text, most, size, "..."]))
            .await
    };
    let translate = async |key: &str, values: Value| {
        let translate = adapter.other("agent.i18n:t");
        let key = format!("gateway.exec_approval.{key}");
        translate
            .call_named::<String>("", json!([key]), values)
            .await
    };
    let mut notice = notice.to_owned();
    if !reason.is_empty() {
        let label = translate("reason_label", json!({})).await?;
        notice = format!("{notice}\n{label}: {}", fit(&reason, 500).await?);
    }
    let body = async |command: &str| {
        let values = json!({"notice": notice, "command": command});
        translate("timed_out_card_body", values).await
    };
    let frame = measure(&body("").await?).await?;
    let most: i64 = adapter
        .call("max_message_length_for_chat", json!([chat]))
        .await?;
    let room = most - frame - measure("...").await?;
    body(&fit(&command, room.max(0)).await?).await
}

/// Puts a letter without width between three or more backticks, so that they do not end the block of the card.
fn without_fences(text: &str) -> String {
    let mut parts = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        let run = rest[start..].len() - rest[start..].trim_start_matches('`').len();
        parts += &rest[..start];
        parts += &vec!["`"; run].join("\u{200b}");
        rest = &rest[start + run..];
    }
    parts + rest
}

/// The function that shows the questions of a turn. It has a second one for tasks in the background: they ask after
/// the turn ended, so it does not use the turn any more.
async fn transport(call: &Call) -> Result<Option<Live<'_>>> {
    let turn = Live::argument(call, "turn");
    let context = turn.part("_ctx").await?;
    let runner = turn.child("_runner").await?;
    let field = async |name: &str| context.child(name).await;
    let metadata: Option<Value> = context.field("_status_thread_metadata").await?;
    let is_current = turn.callback(IS_CURRENT, json!({}), &[]).await?;
    let origin = json!({
        "session_key": field("session_key").await?,
        "session_id": field("session_id").await?,
        "source": field("source").await?,
        "_loop_for_step": field("_loop_for_step").await?,
        "_status_chat_id": field("_status_chat_id").await?,
        "_status_thread_metadata": metadata.unwrap_or_else(|| json!({})),
        "_status_adapter_pinned": field("_status_adapter_pinned").await?,
        "_status_adapter_resolver": field("_status_adapter_resolver").await?,
        "_run_still_current": is_current,
    });
    let origin = Live::name(call, "gateway.turn_context:TurnContext")
        .make_named("", json!([]), origin)
        .await?;
    // Without `__init__`, because that one belongs to the turn that ends.
    let class = Live::name(call, "gateway.run_turn_runner:TurnRunner");
    let presenter = class.part_of("__new__", json!([class])).await?;
    presenter.set("_runner", runner).await?;
    presenter.set("_ctx", origin).await?;
    let known = json!({"turn": turn});
    let notify = turn.callback(NOTIFY, known, &["data"]).await?;
    let platform: Option<Value> = context.known_field("source.platform.value").await?;
    let platform = platform.filter(is_true).as_ref().map(shown);
    let surfaces = Live::name(
        call,
        "gateway.session_context:NON_MESSAGING_SESSION_SURFACES",
    );
    let args = json!([platform.unwrap_or_default()]);
    let is_no_chat: bool = surfaces.call("__contains__", args).await?;
    let is_local = Live::name(call, "gateway.run_turn_progress:local_viewer_turn");
    if !is_no_chat && !is_true(&is_local.call("", json!([turn])).await?) {
        let known = json!({"presenter": presenter});
        let later = turn.callback(NOTIFY_LATER, known, &["data"]).await?;
        if let Some(notify) = &notify {
            notify.set("background_notify", later).await?;
        }
    }
    Ok(notify)
}
