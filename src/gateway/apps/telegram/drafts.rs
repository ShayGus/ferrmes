//! The small things around an answer: the draft that a person sees while the agent writes, the sign that the bot
//! writes, the delete of a message, and the one message that shows a state.
//!
//! Telegram counts these too. While it wants a wait for a chat, a draft is left out, because the next one shows the
//! same text and more. A delete waits.

use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    errors::Problem,
    markdown::to_telegram,
    rich_send::needs_rich,
    routes::{number, typing_topic},
    send::Target,
    sent::{Sent, failed, sent},
    typing::{can_pass, rest},
};
use crate::gateway::{
    delivery::{
        caught,
        chunks::{Measure, messages},
    },
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Object, Truth, Tuple, to_text},
    },
};

/// How often a delete waits for the same chat.
const MOST_WAITS: usize = 3;
const BUDGET: &str = "plugins.platforms.telegram.telegram_flood_window:claim_ai_action";
const LATER_DELETE: &str =
    "plugins.platforms.telegram.telegram_flood_window:delete_message.<locals>._after_window";

/// A draft that did not go out.
fn left_out(wait: impl Into<Value>) -> Sent {
    let mut result = sent(Value::Null).with_raw(json!({"skipped": true}));
    result.fields.retry_after = wait.into();
    result
}

impl Adapter<'_> {
    async fn draft_in_pause(&self, target: &Target<'_>) -> Done<Option<Sent>> {
        let Some(wait) = self.pause(target).await? else {
            return Ok(None);
        };
        let (app, chat) = (self.name(), &target.text);
        tracing::debug!(
            "[{app}] skipping draft frame for chat {chat}: flood window {wait:.1}s left"
        );
        Ok(Some(left_out(wait)))
    }

    /// Takes one of the few calls that Telegram allows for drafts and for the sign that the bot writes.
    async fn draft_over_budget(&self, target: &Target<'_>) -> Done<Option<Sent>> {
        let wait: Value = self.it.function(BUDGET, (&self.it, target.given)).await?;
        Ok(is_true(&wait).then(|| left_out(wait)))
    }

    async fn draft(&self, target: &Target<'_>, draft: &Value, text: &str) -> Done<Sent> {
        if !self.is("_bot", false) {
            return Ok(failed("not_connected"));
        }
        if let Some(result) = self.draft_in_pause(target).await? {
            return Ok(result);
        }
        let draft: Value = number(&self.shown(draft).await?)?.into();
        // An app that shows the start of a text again wants the same text each time, so without a form.
        let is_plain = self.setting::<Value>("DRAFT_STREAM_PREFIX_STABLE") == Some(true.into());
        if !is_plain && self.wants_rich_draft(text).await? {
            if let Some(result) = self.draft_over_budget(target).await? {
                return Ok(result);
            }
            if self.draft_rich(target, &draft, text).await? {
                return Ok(sent(Value::Null));
            }
        }
        if let Some(result) = self.draft_in_pause(target).await? {
            return Ok(result);
        }
        if self.it.child("_bot.send_message_draft").await?.is_none() {
            return Ok(failed("api_unavailable"));
        }
        let most = self.most();
        let text = if is_plain {
            Measure::Utf16.start(text, most).to_owned()
        } else {
            messages(text, most, Measure::Utf16)
                .into_iter()
                .next()
                .unwrap_or_default()
        };
        // The last message is a rich one, and the normal form would show its tables as lists.
        let is_rich_later = self.is("_rich_messages_enabled", false)
            && !self.is("_rich_drafts_enabled", false)
            && needs_rich(&text);
        let topic = target.place.draft(&self.reply_mode())?;
        let forms = if is_plain || is_rich_later {
            &[false][..]
        } else {
            &[true, false]
        };
        let (app, chat) = (self.name(), &target.text);
        for has_form in forms {
            let mut named = Map::from_iter([
                ("chat_id".to_owned(), target.chat.clone()),
                ("draft_id".to_owned(), draft.clone()),
            ]);
            if *has_form {
                named.insert(
                    "text".to_owned(),
                    to_telegram(&self.it, &text).await?.into(),
                );
                let form = Object::name("telegram.constants:ParseMode.MARKDOWN_V2");
                named.insert("parse_mode".to_owned(), form.into());
            } else {
                named.insert("text".to_owned(), text.as_str().into());
            }
            named.extend(topic.clone());
            if let Some(result) = self.draft_over_budget(target).await? {
                return Ok(result);
            }
            let send = self.ask_telegram("send_message_draft", &[], named);
            let error = match caught(send.await)? {
                Ok(answer) => {
                    let is_shown = match answer {
                        Some(answer) => answer.is_true().await?,
                        None => false,
                    };
                    return Ok(if is_shown {
                        sent(Value::Null)
                    } else {
                        failed("draft_rejected")
                    });
                }
                Err(error) => error,
            };
            let problem = Problem::new(&self.it, error).await?;
            let what = format!("(chat={chat} draft_id={draft})");
            let shown = problem.safe_text().await;
            if *has_form && problem.is_bad_request().await {
                tracing::debug!(
                    "[{app}] sendMessageDraft MarkdownV2 rejected, retrying as plain text {what}: {shown}"
                );
                continue;
            }
            tracing::debug!("[{app}] sendMessageDraft failed {what}: {shown}");
            if self.note_flood(target, &problem).await?
                && let Some(result) = self.draft_in_pause(target).await?
            {
                return Ok(result);
            }
            return Ok(failed(shown));
        }
        Ok(failed("draft_rejected"))
    }

    /// Shows that the bot writes.
    async fn show_writing(&self, target: &Target<'_>) -> Done<()> {
        let may_show = self
            .it
            .known_field::<Truth>("config.typing_indicator")
            .await?;
        if may_show.is_some_and(|may_show| !may_show.0) || !self.is("_bot", false) {
            return Ok(());
        }
        let args = (&self.it, target.given);
        let Truth(is_time) = self
            .it
            .function(&format!("{ADAPTER}:typing_may_fire"), args)
            .await?;
        if !is_time {
            return Ok(());
        }
        let thread = typing_topic(target.thread.as_deref())?;
        let show = async |thread: Option<Option<i64>>| {
            let mut named = json!({"chat_id": target.chat, "action": "typing"});
            if let Some(thread) = thread {
                named["message_thread_id"] = thread.into();
            }
            self.it
                .call_named::<()>("_bot.send_chat_action", (), named)
                .await?;
            let forget = "_telegram_typing_cooldown_until.pop";
            self.it.call::<()>(forget, (&target.text, None::<()>)).await
        };
        let Err(error) = caught(show(Some(thread)).await)? else {
            return Ok(());
        };
        let problem = Problem::new(&self.it, error).await?;
        let mut is_new = true;
        if target.place.is_own_topic() && thread.is_some() {
            let budget: Value = self
                .it
                .function(&format!("{ADAPTER}:claim_ai_action"), args)
                .await?;
            if !is_true(&budget) {
                let Err(error) = caught(show(None).await)? else {
                    return Ok(());
                };
                self.rest_typing(target, &Problem::new(&self.it, error).await?)
                    .await?;
                is_new = false;
            }
        }
        if is_new {
            self.rest_typing(target, &problem).await?;
        }
        let (app, shown) = (self.name(), problem.safe_text().await);
        tracing::debug!("[{app}] Failed to send Telegram typing indicator: {shown}");
        Ok(())
    }

    /// Stops the sign for some time after a fault that can pass.
    async fn rest_typing(&self, target: &Target<'_>, problem: &Problem<'_>) -> Done<()> {
        if can_pass(problem).await? {
            rest(
                &self.it,
                &to_text(target.given).ok_or_else(for_python)?,
                problem,
            )
            .await?;
        }
        Ok(())
    }

    async fn delete_now(&self, target: &Target<'_>, id: &Value) -> Done<bool> {
        let delete = async {
            let id = number(&self.shown(id).await?)?;
            let named = json!({"chat_id": target.chat, "message_id": id});
            self.it
                .call_named::<()>("_bot.delete_message", (), named)
                .await
        };
        let Err(error) = caught(delete.await)? else {
            return Ok(true);
        };
        let problem = Problem::new(&self.it, error).await?;
        self.note_flood(target, &problem).await?;
        let (app, id, shown) = (
            self.name(),
            self.shown(id).await?,
            problem.safe_text().await,
        );
        tracing::debug!("[{app}] Failed to delete Telegram message {id}: {shown}");
        Ok(false)
    }

    /// Deletes a message when Telegram takes calls for its chat again. A long wait goes on without the caller.
    async fn delete(
        &self,
        target: &Target<'_>,
        id: &Value,
        must_be_sure: bool,
        is_later: bool,
    ) -> Done<bool> {
        let (app, chat) = (self.name(), &target.text);
        for waits in 0..=MOST_WAITS + 1 {
            let Some(wait) = self.pause(target).await? else {
                return self.delete_now(target, id).await;
            };
            if waits > MOST_WAITS {
                break;
            }
            if !is_later && wait > self.most_wait().await? {
                if must_be_sure {
                    return Ok(false);
                }
                tracing::info!(
                    "[{app}] deferring message delete in chat {chat} past its flood window ({wait:.0}s)"
                );
                return self.delete_later(target, id).await;
            }
            self.sleep(&wait.into()).await?;
        }
        tracing::warn!(
            "[{app}] message delete in chat {chat} dropped: flood window kept re-arming"
        );
        Ok(false)
    }

    async fn delete_later(&self, target: &Target<'_>, id: &Value) -> Done<bool> {
        let known = json!({"adapter": self.it, "chat_id": target.given, "message_id": id});
        let work = self.it.callback(LATER_DELETE, known, &[]).await?;
        let Some(work) = work else {
            return Ok(false);
        };
        let work = work.later("", ()).await?;
        let clock = self
            .it
            .other("asyncio:get_running_loop")
            .part_of("", ())
            .await?;
        let task = clock.later("create_task", [work]).await?;
        let running = self.it.child("_background_tasks").await?;
        if let Some(running) = running
            && running.is_one_of(&["builtins:set"]).await?
        {
            running.call::<()>("add", [&task]).await?;
            if let Some(task) = task {
                task.call::<()>("add_done_callback", [running.part("discard").await?])
                    .await?;
            }
        }
        Ok(true)
    }

    async fn delete_message(
        &self,
        target: &Target<'_>,
        id: &Value,
        must_be_sure: bool,
    ) -> Done<bool> {
        if self.is("_bot", false) {
            return self.delete(target, id, must_be_sure, false).await;
        }
        let Some(live) = self.it.make("_replacement_telegram_adapter", ()).await? else {
            return Ok(false);
        };
        let method = if must_be_sure {
            "delete_message_confirmed"
        } else {
            "delete_message"
        };
        live.call(method, (target.given, id)).await
    }
}

/// Shows a state in one message: the first time it sends it, and then it changes it.
async fn show_state(
    adapter: &Live<'_>,
    chat: &Value,
    state: &Value,
    text: &str,
    metadata: &Value,
) -> Done<Value> {
    let words: (String, String) = (
        adapter.function("builtins:str", [chat]).await?,
        adapter.function("builtins:str", [state]).await?,
    );
    let key = json!(Tuple { items: words });
    let lock = if let Some(lock) = adapter.make("_status_locks.get", [&key]).await? {
        lock
    } else {
        let lock = adapter.other("asyncio:Lock").part_of("", ()).await?;
        adapter.put("_status_locks", &key, &lock).await?;
        lock
    };
    let work = async {
        let known: Value = adapter.call("_status_message_ids.get", [&key]).await?;
        if !known.is_null() {
            let named = json!({"finalize": true, "metadata": metadata});
            let result = adapter
                .part_of_named("edit_message", (chat, &known, text), named)
                .await?;
            if result.field::<Truth>("success").await?.0 {
                let id: Value = result.field("message_id").await?;
                let now: Value = adapter.call("_status_message_ids.get", [&key]).await?;
                if is_true(&id) && now == known {
                    let id: String = adapter.function("builtins:str", [&id]).await?;
                    adapter.put("_status_message_ids", &key, id).await?;
                }
                return Ok(json!(result));
            }
            adapter
                .call::<()>("_status_message_ids.pop", (&key, None::<()>))
                .await?;
        }
        let named = json!({"metadata": metadata});
        let result = adapter.part_of_named("send", (chat, text), named).await?;
        let id: Value = result.field("message_id").await?;
        if result.field::<Truth>("success").await?.0 && is_true(&id) {
            let states = adapter.part("_status_message_ids").await?;
            let most: usize = adapter.field("_STATUS_MESSAGE_IDS_MAX").await?;
            if states.length().await? >= most {
                let all: Vec<Value> = states.function("builtins:list", [&states]).await?;
                for old in all.iter().take(most / 2) {
                    states.call::<()>("pop", (old, None::<()>)).await?;
                }
            }
            let id: String = adapter.function("builtins:str", [&id]).await?;
            states.put("", &key, id).await?;
        }
        Ok(json!(result))
    };
    lock.hold("", work).await
}

/// The adapter for a draft or a delete, when no test has its own function for the form of the text.
fn with_own_form(adapter: Adapter<'_>) -> Done<Adapter<'_>> {
    if adapter.own("format_message") {
        Ok(adapter)
    } else {
        Err(for_python())
    }
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_flood_window:send_draft",
        settings!(
            ".adapter.",
            "DRAFT_STREAM_PREFIX_STABLE",
            "format_message.__qualname__"
        ),
        |call, chat_id: Value, draft_id: Value, content: String, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            with_own_form(Adapter::given(call))?
                .draft(&target, &draft_id, &content)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_flood_window:delete_message",
        settings!(".adapter."),
        |call, chat_id: Value, message_id: Value, confirmed: bool| async {
            let target = Target::new(&chat_id, None)?;
            Adapter::given(call)
                .delete_message(&target, &message_id, confirmed)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_draft",
        settings!(
            "",
            "DRAFT_STREAM_PREFIX_STABLE",
            "format_message.__qualname__"
        ),
        |call, chat_id: Value, draft_id: Value, content: String, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            with_own_form(Adapter::of(call))?
                .draft(&target, &draft_id, &content)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.delete_message",
        settings!(""),
        |call, chat_id: Value, message_id: Value| async {
            let target = Target::new(&chat_id, None)?;
            Adapter::of(call)
                .delete_message(&target, &message_id, false)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_flood_window:delete_message_confirmed",
        settings!(".adapter."),
        |call, chat_id: Value, message_id: Value| async {
            let target = Target::new(&chat_id, None)?;
            Adapter::given(call)
                .delete_message(&target, &message_id, true)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_or_update_status",
        |call, chat_id: Value, status_key: Value, content: String, metadata: Value| async {
            let adapter = Live::argument(call, "self");
            show_state(&adapter, &chat_id, &status_key, &content, &metadata).await
        }
    ),
    flow!(
        LATER_DELETE,
        settings!(".adapter."),
        |call, chat_id: Value, message_id: Value| async {
            let target = Target::new(&chat_id, None)?;
            Adapter::given(call)
                .delete(&target, &message_id, false, true)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_typing",
        settings!("", "_dm_topic_fallback.__qualname__"),
        |call, chat_id: Value, metadata: Option<Dict>| async {
            let target = Target::new(&chat_id, metadata.as_ref())?;
            let adapter = Adapter::of(call);
            if !adapter.own("_dm_topic_fallback") {
                return Err(for_python());
            }
            adapter.show_writing(&target).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_status:send_or_update_status",
        |call, chat_id: Value, status_key: Value, content: String, metadata: Value| async {
            let adapter = Live::argument(call, "adapter");
            show_state(&adapter, &chat_id, &status_key, &content, &metadata).await
        }
    ),
];
