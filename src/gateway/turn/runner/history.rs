//! What the agent reads at the start of a turn: the messages before, the new message, and notes about a turn that
//! broke off.

use serde_json::{Value, json};

use super::super::tools::{attributes, is_dict, or_nothing, quiet, some};
use crate::gateway::{
    access::ask::{Done, except, must},
    busy::made,
    delivery::objects::quoted,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const API: &str = "gateway.session_api_turn:api_execution.get";
const TEXT: &[&str] = &["builtins:str"];
const LIST: &[&str] = &["builtins:list"];

/// After so many turns without a new row in the database, somebody must look at it.
const TOO_MANY_LOST_TURNS: &str = "gateway.run_turn_runner:_TRANSCRIPT_LAG_ESCALATION_TURNS";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_runner:_reply_context_model_message",
        |call| async {
            let message = Live::argument(call, "run_message");
            let quote = Object::argument("reply_to");
            let saved = Live::optional(call, "persist_user_message");
            let note = "agent.reply_quote:reply_context_note";
            if !message.other(note).says("", [&quote]).await? {
                return Ok(Tuple {
                    items: (Some(message), saved),
                });
            }
            let saved = own_words(&message, saved).await?;
            let with_quote = "agent.reply_quote:with_reply_context";
            let message = message.made_by(with_quote, (&message, quote)).await?;
            Ok(Tuple {
                items: (message, Some(saved)),
            })
        }
    )
    .keeps(&["run_message", "reply_to", "persist_user_message"]),
    turn!(
        "gateway.run_turn_runner:_observed_turn_persist_message",
        |call| async {
            let [message, text] =
                ["run_message", "live_text"].map(|name| Live::argument(call, name));
            let own = Live::optional(call, "override");
            if !message.is_one_of(LIST).await? {
                return Ok(own.unwrap_or(text));
            }
            Ok(with_own_text(&message, own, &text)
                .await?
                .unwrap_or(message))
        }
    )
    .keeps(&["run_message", "override", "live_text"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._load_turn_history",
        |call, reused_cached_agent: Truth| async {
            let past = Past::of(Live::argument(call, "self"));
            let agent = Live::argument(call, "agent");
            let items = Box::pin(past.load(&agent, reused_cached_agent.0)).await?;
            Ok(Tuple { items })
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._prepend_pending_note",
        |call, attr: String| async {
            let past = Past::of(Live::argument(call, "self"));
            let key: Value = past.context.field("session_key").await?;
            let Some(notes) = past.runner.child(&attr).await? else {
                return Ok(());
            };
            if !is_true(&key) || !notes.is_true().await? {
                return Ok(());
            }
            let note: Value = notes.call("pop", (key, Value::Null)).await?;
            if !is_true(&note) {
                return Ok(());
            }
            past.put_before(&format!("{}\n\n", str_of(&note))).await
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._resume_note_interactive",
        |call| async {
            let past = Past::of(Live::argument(call, "self"));
            let source = past.context.part("source").await?;
            let adapter = past.runner.make("_delivery_adapter_for", [source]).await?;
            let Some(adapter) = adapter else {
                return Ok(true);
            };
            let has_person: Option<Value> = adapter.known_field("interactive_resume").await?;
            Ok(has_person.is_none_or(|has| is_true(&has)))
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._prepare_turn_message",
        |call| async {
            let past = Past::of(Live::argument(call, "self"));
            let history = Live::argument(call, "agent_history");
            let saved = Box::pin(past.prepare(&history)).await?;
            let time: Value = past.context.field("persist_user_timestamp").await?;
            Ok(Tuple {
                items: (saved, time),
            })
        }
    )
    .keeps(&["agent_history"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._native_image_run_message",
        |call| async {
            let past = Past::of(Live::argument(call, "self"));
            past.with_images().await
        }
    ),
];

/// The message without the quote, for the database.
async fn own_words<'a>(message: &Live<'a>, saved: Option<Live<'a>>) -> Done<Live<'a>> {
    let is_list = match &saved {
        Some(saved) => saved.is_one_of(LIST).await?,
        None => false,
    };
    if is_list || !message.is_one_of(LIST).await? {
        return Ok(saved.unwrap_or_else(|| message.clone()));
    }
    // A message with an image is a list of parts, and the database needs a list for it too.
    let copies = made("builtins:map", &(Object::name("builtins:dict"), message));
    let parts = must(message.made_by("builtins:list", [copies]).await?)?;
    if let Some(saved) = saved
        && saved.is_one_of(TEXT).await?
        && parts.is_true().await?
    {
        let first = must(parts.item(0).await?)?;
        if first.call::<Value>("get", ["type"]).await? == "text" {
            first.put("", "text", saved).await?;
        }
    }
    Ok(parts)
}

/// The parts of a message with an image, with the clean text in the place of the one that the model gets.
async fn with_own_text<'a>(
    message: &Live<'a>,
    own: Option<Live<'a>>,
    text: &Live<'a>,
) -> Done<Option<Live<'a>>> {
    let Some(own) = own else {
        return Ok(None);
    };
    if !message.is_true().await? || !own.is_one_of(TEXT).await? || !text.is_one_of(TEXT).await? {
        return Ok(None);
    }
    let Some(first) = message.item(0).await? else {
        return Ok(None);
    };
    if !is_dict(&first).await? || first.call::<Value>("get", ["type"]).await? != "text" {
        return Ok(None);
    }
    let shown: Value = first.call("get", ("text", "")).await?;
    let text: String = text.call("__str__", ()).await?;
    let shown = str_of(&shown);
    let Some(rest) = shown.strip_prefix(&text) else {
        return Ok(None);
    };
    let own: String = own.call("__str__", ()).await?;
    let first = first.part_of("copy", ()).await?;
    first.put("", "text", own + rest).await?;
    let parts = message.part_of("copy", ()).await?;
    parts.put("", 0, first).await?;
    Ok(Some(parts))
}

/// The chat before this turn.
struct Past<'a> {
    run: Live<'a>,
    runner: Live<'a>,
    context: Live<'a>,
}

/// The messages for the agent, what others wrote in a group, and the files that the chat already has.
type Loaded<'a> = (Option<Live<'a>>, Option<Live<'a>>, Option<Live<'a>>);

impl<'a> Past<'a> {
    fn of(run: Live<'a>) -> Self {
        Self {
            runner: run.given("self._runner"),
            context: run.given("self._ctx"),
            run,
        }
    }

    async fn files_of(&self, history: &Live<'a>) -> Done<Option<Live<'a>>> {
        let files = "gateway.run_media_append:_collect_history_media_paths";
        self.run.made_by(files, [history]).await
    }

    async fn load(&self, agent: &Live<'a>, is_old_agent: bool) -> Done<Loaded<'a>> {
        const LIVE: &str = "_live_resume_history";
        let (run, context) = (&self.run, &self.context);
        run.set(LIVE, Value::Null).await?;
        if let Some(api) = run.made_by(API, ()).await?
            && let Some(history) = api.make("__getitem__", ["history"]).await?
        {
            let history = Self::for_api(&api, history, agent).await?;
            run.set(LIVE, &history).await?;
            let files = self.files_of(&history).await?;
            return Ok((Some(history), None, files));
        }
        let settings = context.child("user_config").await?;
        let has_times = "gateway.run:_message_timestamps_enabled";
        let has_times: Value = run.function(has_times, [settings]).await?;
        let named = json!({
            "channel_prompt": context.field::<Value>("channel_prompt").await?,
            "inject_timestamps": has_times,
        });
        let build = run.other("gateway.run:_build_gateway_agent_history");
        let rows = context.child("history").await?;
        let found = build.part_of_named("", [rows], named).await?;
        let mut history = must(found.item(0).await?)?;
        let others = found.item(1).await?;
        let session: Value = context.field("session_id").await?;
        let [own_session] = attributes(agent, ["session_id"]).await?;
        if is_old_agent && own_session == session {
            history = self.newest(agent, history).await?;
        }
        let files = self.files_of(&history).await?;
        Ok((Some(history), others, files))
    }

    /// A caller of the API sends the messages itself.
    async fn for_api(api: &Live<'a>, history: Live<'a>, agent: &Live<'a>) -> Done<Live<'a>> {
        if !api.says("get", ["resume_unanswered"]).await? || !history.is_true().await? {
            return Ok(history);
        }
        let count = history.length().await?;
        let last = must(history.item(count - 1).await?)?;
        if !is_dict(&last).await? || last.call::<Value>("get", ["role"]).await? != "user" {
            return Ok(history);
        }
        // The last try saved the message of the person and then broke off. This turn goes on with that row.
        let history = must(history.made_by("builtins:list", [&history]).await?)?;
        let content = api.make("__getitem__", ["content"]).await?;
        let adopt = "agent.session_persistence:adopt_unanswered_turn";
        history.made_by(adopt, (&history, content, agent)).await?;
        Ok(history)
    }

    /// The agent can know more than the database, if the database lost some rows. Then its own messages win.
    async fn newest(&self, agent: &Live<'a>, saved: Live<'a>) -> Done<Live<'a>> {
        const LOST: &str = "_transcript_lag_streaks";
        let run = &self.run;
        let own = agent.child("_session_messages").await?;
        let select = "gateway.run:_select_cached_agent_history";
        let selected = must(run.made_by(select, (&saved, own)).await?)?;
        let counts = if let Some(counts) = self.runner.child(LOST).await? {
            counts
        } else {
            let counts = must(run.made_by("builtins:dict", ()).await?)?;
            self.runner.set(LOST, &counts).await?;
            counts
        };
        let key: Value = self.context.field("session_key").await?;
        if selected.same(&saved).await? {
            counts.call::<Value>("pop", (key, Value::Null)).await?;
            return Ok(saved);
        }
        let count: i64 = counts.call("get", (&key, 0)).await?;
        let count = count + 1;
        counts.put("", &key, count).await?;
        let too_many: i64 = run.other(TOO_MANY_LOST_TURNS).field("").await?;
        let line = format!(
            "Persisted transcript lagged live cached history for session {} (disk={}, memory={}, \
             consecutive_turns={count}); preserving live conversation context (possible FTS write corruption)",
            str_of(&key),
            saved.length().await?,
            selected.length().await?,
        );
        if count >= too_many {
            tracing::error!(
                "{line}; state.db is not receiving this session's writes and needs operator attention"
            );
        } else {
            tracing::warn!("{line}");
        }
        run.set("_live_resume_history", &selected).await?;
        let clean = "gateway.run_turn_runner:canonicalize_replay_history";
        must(run.made_by(clean, [selected]).await?)
    }

    /// Puts a note before the message of the person.
    async fn put_before(&self, note: &str) -> Done<()> {
        let message = Object::argument("self._ctx.message");
        let message: Value = self
            .run
            .function("operator:concat", (note, message))
            .await?;
        self.context.set("message", message).await
    }

    async fn note(&self, name: &str) -> Done<()> {
        self.run
            .make("_prepend_pending_note", [name])
            .await
            .map(drop)
    }

    /// The text of the message. `None` is a message with other parts.
    async fn text(&self) -> Done<Option<String>> {
        let message = self.context.child("message").await?;
        match message {
            Some(message) if message.is_one_of(TEXT).await? => {
                Ok(Some(message.call("__str__", ()).await?))
            }
            _ => Ok(None),
        }
    }

    /// Whether something happened a short time ago.
    async fn is_fresh(&self, time: Option<Live<'_>>, window: &Value) -> Done<bool> {
        let is_fresh = self.run.other("gateway.run:_is_fresh_gateway_interruption");
        let named = json!({"window_secs": window});
        Ok(is_true(&is_fresh.call_named("", [time], named).await?))
    }

    /// Writes notes for the agent before the message, and gives the text for the database without them.
    async fn prepare(&self, history: &Live<'a>) -> Done<Option<Live<'a>>> {
        let (run, context) = (&self.run, &self.context);
        let mut saved = context.child("persist_user_message").await?;
        let id: Value = context.field("inbound_message_id").await?;
        let own = "gateway.session_cli_turn:cli_turn";
        let own = must(run.made_by(own, [id]).await?)?;
        let own_text = own.make("get", ["api_text"]).await?;
        let mut clean = None;
        if let Some(text) = &own_text {
            // The program in the terminal wrote its own notes into this text.
            if saved.is_none() {
                saved = context.child("message").await?;
            }
            clean.clone_from(&saved);
            context.set("message", text).await?;
        }
        self.note("_pending_model_notes").await?;
        let window: Value = run
            .function("gateway.run:_auto_continue_freshness_window", ())
            .await?;
        let rows = context.child("history").await?;
        let last = "gateway.run:_last_transcript_timestamp";
        let last = run.made_by(last, [rows]).await?;
        let is_fresh = self.is_fresh(last, &window).await?;
        let broken = Broken::of(self, history, &window).await?;
        let is_new_break = is_fresh || broken.as_ref().is_some_and(|broken| broken.is_fresh);
        match &broken {
            Some(broken) if is_new_break => {
                let has_text = self
                    .text()
                    .await?
                    .is_some_and(|text| !strip(&text).is_empty());
                let own = broken.prepare(self).await?;
                if !has_text || saved.is_none() {
                    saved = own;
                }
            }
            _ if is_fresh && ends_with_tool(history).await? => {
                if saved.is_none() {
                    saved = context.child("message").await?;
                }
                let message = context.field::<Value>("message").await?;
                if some(&message).is_none() {
                    context.set("message", "").await?;
                }
                self.put_before(
                    "[System note: A new message has arrived. The conversation history contains pending tool \
                     outputs from an interrupted turn. IGNORE those pending results. Address the user's NEW \
                     message below FIRST. Do NOT re-execute old tool calls from the history.]\n\n",
                )
                .await?;
            }
            _ => {}
        }
        self.note("_pending_skills_reload_notes").await?;
        if own_text.is_some() {
            saved = clean;
        }
        // The first turn after a restart has no text of a person. The agent must not get an empty message.
        if let Some(broken) = &broken
            && self
                .text()
                .await?
                .is_some_and(|text| strip(&text).is_empty())
        {
            let note = "gateway.run:build_resume_recovery_note";
            let named = broken.facts(self).await?;
            let note = run.other(note);
            let args = (&broken.reason, "");
            let note: Value = note.call_named("", args, named).await?;
            context.set("message", note).await?;
        }
        Ok(saved)
    }

    /// The message with its images, or the text alone if no image can be read.
    async fn with_images(&self) -> Done<Value> {
        let (run, context) = (&self.run, &self.context);
        let message = json!(Object::argument("self._ctx.message"));
        if let Some(api) = run.made_by(API, ()).await?
            && let Some(content) = api.make("get", ["content"]).await?
            && content.is_one_of(LIST).await?
        {
            return Ok(json!(content));
        }
        let key: Value = context.field("session_key").await?;
        let images: Value = self
            .runner
            .call("_consume_pending_native_image_paths", [&key])
            .await?;
        let take = "gateway.run_inbound_native_media:consume_native_media";
        let media = run.made_by(take, (&self.runner, or_nothing(&key))).await?;
        if let Some(media) = media
            && media.is_true().await?
        {
            let build = "gateway.run_inbound_native_media:native_media_run_content";
            let args = (run, &message, images, media);
            return Ok(json!(run.made_by(build, args).await?));
        }
        if !is_true(&images) {
            return Ok(message);
        }
        match except(self.image_parts(&message, &images).await)? {
            Ok(Some(parts)) => return Ok(json!(parts)),
            Ok(None) => {}
            Err(error) => tracing::warn!(
                "Native image attachment failed, falling back to text: {}",
                error.text()
            ),
        }
        Ok(message)
    }

    async fn image_parts(&self, message: &Value, images: &Value) -> Done<Option<Live<'a>>> {
        let run = &self.run;
        let build = "agent.image_routing:build_native_content_parts";
        let found = must(run.made_by(build, (message, images)).await?)?;
        let missing = must(found.item(1).await?)?;
        if missing.is_true().await? {
            tracing::warn!(
                "Native image attachment: skipped {} unreadable path(s): {}",
                missing.length().await?,
                quoted(run, &missing).await?
            );
        }
        let parts = must(found.item(0).await?)?;
        let kind = made("operator:methodcaller", &["get", "type"]);
        let kinds = made("builtins:map", &(kind, &parts));
        let kinds: Vec<Value> = run.function("builtins:list", [kinds]).await?;
        Ok(kinds
            .iter()
            .any(|kind| kind == "image_url")
            .then_some(parts))
    }
}

/// Whether the last turn broke off after a tool.
async fn ends_with_tool(history: &Live<'_>) -> Done<bool> {
    if !history.is_true().await? {
        return Ok(false);
    }
    let last = must(history.item(history.length().await? - 1).await?)?;
    Ok(last.call::<Value>("get", ["role"]).await? == "tool")
}

/// The last turn of the chat ended with the gateway, and this one goes on with it.
struct Broken<'a> {
    entry: Live<'a>,
    history: Live<'a>,
    reason: String,
    is_fresh: bool,
}

impl<'a> Broken<'a> {
    async fn of(past: &Past<'a>, history: &Live<'a>, window: &Value) -> Done<Option<Self>> {
        let key: Value = past.context.field("session_key").await?;
        if !is_true(&key) {
            return Ok(None);
        }
        let entry = past.runner.make("session_store._entries.get", [&key]).await;
        let Some(entry) = quiet(entry)?.flatten() else {
            return Ok(None);
        };
        if !entry.is_on("resume_pending").await? {
            return Ok(None);
        }
        let [reason] = attributes(&entry, ["resume_reason"]).await?;
        let reason = some(&reason).map_or_else(|| "restart_timeout".to_owned(), str_of);
        // The database can have an older time than the break itself.
        let time = entry.child("last_resume_marked_at").await?;
        Ok(Some(Self {
            is_fresh: past.is_fresh(time, window).await?,
            history: history.clone(),
            entry,
            reason,
        }))
    }

    /// What the note about the break needs: whether a person can answer, and what the last turn did.
    async fn facts(&self, past: &Past<'a>) -> Done<Value> {
        let run = &past.run;
        let has_person: Value = run.call("_resume_note_interactive", ()).await?;
        let evidence = if let Some(live) = run.child("_live_resume_history").await? {
            let class = "gateway.run_turn_runner:ResumeEvidence";
            run.made_by(class, [live]).await?
        } else {
            let prompt: Value = past.context.field("channel_prompt").await?;
            let is_group = "gateway.run:_uses_telegram_observed_group_context";
            let is_group: Value = run.function(is_group, [prompt]).await?;
            let read = "gateway.run_turn_runner:resume_evidence_history";
            let store = past.runner.child("session_store").await?;
            let args = (store, &self.entry, &past.context, &self.history);
            let named = json!({"separate_observed": is_group});
            run.other(read).make_named("", args, named).await?
        };
        Ok(json!({"interactive": has_person, "history": evidence, "shown": self.history}))
    }

    /// Writes the note into the message, and gives the text for the database.
    async fn prepare(&self, past: &Past<'a>) -> Done<Option<Live<'a>>> {
        let prepare = past
            .run
            .other("gateway.run:_prepare_resume_pending_message");
        let message = Object::argument("self._ctx.message");
        let named = self.facts(past).await?;
        let args = (&self.reason, message);
        let prepared = prepare.part_of_named("", args, named).await?;
        let message = prepared.item(0).await?;
        past.context.set("message", message).await?;
        prepared.item(1).await
    }
}
