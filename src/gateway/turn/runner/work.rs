//! The call of the agent in one turn, and what the gateway does with the chat right after it.

use std::path::Path;

use serde_json::{Value, json};

use super::super::tools::{attributes, or_log, or_nothing, quiet, some};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
        steps::member,
    },
    busy::{NONE, made},
    delivery::objects::shown,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true, is_word, members},
    },
};

pub(super) const API: &str = "gateway.session_api_turn:api_execution.get";
const ACTIVE: &str = "gateway.session_authorities:active_authority";
const CLOCK: &str = "gateway.run_turn_runner:time.monotonic";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_runner:TurnRunner._run_conversation_with_approval",
        |call| async {
            let work = Work::of(Live::argument(call, "self"));
            let agent = Live::argument(call, "agent");
            Box::pin(work.ask_agent(&agent)).await
        }
    )
    .keeps(&[
        "agent",
        "agent_history",
        "observed_group_context",
        "persist_user_message_override",
    ]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._restore_telegram_thread_id_after_split",
        |call, agent_session_id: Value| async {
            let work = Work::of(Live::argument(call, "self"));
            let done = work.find_thread(&agent_session_id).await;
            let failed = "Failed to restore thread_id from binding after session split";
            or_log(done, failed).map(drop)
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._sync_session_after_run",
        |call| async {
            let work = Work::of(Live::argument(call, "self"));
            let items = Box::pin(work.follow_chat()).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(&["agent_history"]),
    turn!(
        "gateway.run_turn_runner:TurnRunner._combined_ephemeral_prompt",
        |call| async {
            let work = Work::of(Live::argument(call, "self"));
            work.prompt().await
        }
    ),
    turn!(
        "gateway.run_turn_runner:TurnRunner._append_auto_media_tags",
        |call, final_response: String| async {
            let result = Live::argument(call, "result");
            with_files(&result, final_response).await
        }
    )
    .keeps(&["result", "agent_history", "history_media_paths"]),
];

/// One turn at work.
pub(super) struct Work<'a> {
    pub(super) run: Live<'a>,
    pub(super) runner: Live<'a>,
    pub(super) context: Live<'a>,
}

/// What every turn needs to look up.
impl<'a> Work<'a> {
    pub(super) fn of(run: Live<'a>) -> Self {
        Self {
            runner: run.given("self._runner"),
            context: run.given("self._ctx"),
            run,
        }
    }

    pub(super) async fn key(&self) -> Done<Value> {
        self.context.field("session_key").await
    }

    /// The owner of the open chats of this gateway.
    pub(super) async fn owner(&self) -> Done<Option<Live<'a>>> {
        self.run.made_by(ACTIVE, [&self.runner]).await
    }

    /// The fixed settings of this chat, if it has some.
    pub(super) async fn policy(&self) -> Done<Option<Live<'a>>> {
        let find = "gateway.session_policy:policy_for_source";
        let source = self.context.child("source").await?;
        self.run.made_by(find, (&self.runner, source)).await
    }

    pub(super) async fn now(&self) -> Done<f64> {
        self.run.function(CLOCK, ()).await
    }
}

/// The call of the agent.
impl<'a> Work<'a> {
    /// The agent works, and a dangerous command waits for a yes in the chat.
    async fn ask_agent(&self, agent: &Live<'a>) -> Done<Option<Live<'a>>> {
        let run = &self.run;
        let key = or_nothing(&self.key().await?);
        let bind = "approval.context:set_current_session_key";
        let token = run.made_by(bind, [&key]).await?;
        let transport = "gateway.run_turn_runner_approval_transport:approval_transport";
        let transport = run.made_by(transport, [run]).await?;
        let register = "approval.gate:register_gateway_notify";
        run.made_by(register, (&key, transport)).await?;
        let result = Box::pin(self.converse(agent)).await;
        let forget = "approval.gate:unregister_gateway_notify";
        run.made_by(forget, [&key]).await?;
        // A question that still waits would hold the thread after the end of the turn.
        let clear = "approval.clarify_gateway:clear_session";
        quiet(run.made_by(clear, [&key]).await)?;
        let reset = "approval.context:reset_current_session_key";
        run.made_by(reset, [token]).await?;
        result
    }

    /// The message for the agent, and the message for the database.
    async fn messages(&self) -> Done<(Option<Live<'a>>, Option<Live<'a>>)> {
        const SAVED: &str = "persist_user_message_override";
        let (run, context) = (&self.run, &self.context);
        let message = run.make("_native_image_run_message", ()).await?;
        let others = run.given("observed_group_context");
        let mut saved = Object::argument(SAVED).into();
        let own = self.context.child("message").await?;
        if let [Some(message), Some(own)] = [&message, &own]
            && message.is_one_of(&["builtins:str"]).await?
            && own.is_one_of(&["builtins:str"]).await?
        {
            let texts: (String, String) = (
                message.call("__str__", ()).await?,
                own.call("__str__", ()).await?,
            );
            let old = Live::is_one_of(&run.given(SAVED), &["builtins:str"]).await?;
            if let Some(note) = texts.0.strip_suffix(&texts.1)
                && old
                && !note.is_empty()
            {
                // The note has the place of a file that the agent did not get.
                let old: String = run.given(SAVED).call("__str__", ()).await?;
                saved = json!(format!("{note}{old}"));
            }
        }
        if others.is_true().await? {
            let keep = "gateway.run_turn_runner:_observed_turn_persist_message";
            saved = json!(run.made_by(keep, (&message, saved, own)).await?);
        }
        let quote = match context.child("persist_user_display_metadata").await? {
            Some(details) if details.is_true().await? => details.make("get", ["reply_to"]).await?,
            _ => None,
        };
        let add_quote = "gateway.run_turn_runner:_reply_context_model_message";
        let pair = must(run.made_by(add_quote, (message, quote, saved)).await?)?;
        let wrap = "gateway.run:_wrap_current_message_with_observed_context";
        let message = run.made_by(wrap, (pair.item(0).await?, others)).await?;
        Ok((message, pair.item(1).await?))
    }

    async fn accepts(&self, agent: &Live<'_>, name: &str) -> Done<bool> {
        let accepts = "gateway.run_turn_runner:_accepts_keyword";
        let method = agent.child("run_conversation").await?;
        self.run.function(accepts, (method, name)).await
    }

    /// Who wrote the message.
    async fn author(&self, api: Option<&Live<'a>>) -> Done<Value> {
        if let Some(api) = api {
            return Ok(json!(api.make("get", ["turn_author"]).await?));
        }
        let known = "gateway.session_ingress:admission_author.get";
        if let Some(author) = self.run.made_by(known, ()).await?
            && author.is_true().await?
        {
            return Ok(json!(author));
        }
        let source = self.context.part("source").await?;
        let [id, name, is_bot] = attributes(&source, ["user_id", "user_name", "is_bot"]).await?;
        Ok(json!({"id": some(&id), "name": some(&name), "is_bot": is_true(&is_bot)}))
    }

    /// The other arguments for the agent.
    async fn details(
        &self,
        agent: &Live<'a>,
        api: Option<&Live<'a>>,
        saved: Option<&Live<'a>>,
    ) -> Done<Dictionary> {
        let mut named = Dictionary::default();
        let history = Object::argument("agent_history");
        named.put("conversation_history", json!(history));
        let fields = [
            "session_id",
            "title_user_message",
            "persist_user_display_kind",
            "inbound_message_id",
        ];
        let [session, title, kind, id] = attributes(&self.context, fields).await?;
        named.put("task_id", session);
        if let Some(api) = api {
            let details = api.make("get", ["relay_metadata"]).await?;
            if let Some(details) = details
                && details.is_true().await?
                && self.accepts(agent, "relay_metadata").await?
            {
                named.put("relay_metadata", json!(details));
            }
        }
        if self.accepts(agent, "turn_author").await? {
            named.put("turn_author", self.author(api).await?);
        }
        if !title.is_null() {
            named.put("title_user_message", title);
        }
        if let Some(saved) = saved {
            named.put("persist_user_message", json!(saved));
        }
        if is_true(&kind) {
            named.put("persist_user_display_kind", kind);
        }
        if let Some(details) = self.context.child("persist_user_display_metadata").await?
            && details.is_true().await?
        {
            named.put("persist_user_display_metadata", json!(details));
        }
        let arm = "gateway.session_onboarding:arm_onboarding_turn";
        let owner = Object::argument("self._approval_owner");
        let start = self.run.made_by(arm, (agent, owner, history)).await?;
        if start.is_some() && self.accepts(agent, "prelude").await? {
            named.put("prelude", json!(start));
        }
        let time = Object::argument("persist_user_timestamp_override");
        let time: Value = self.run.function("copy:copy", [time]).await?;
        if !time.is_null() {
            named.put("persist_user_timestamp", time);
        }
        if !id.is_null() {
            named.put("persist_user_platform_id", str_of(&id));
        }
        Ok(named)
    }

    async fn converse(&self, agent: &Live<'a>) -> Done<Option<Live<'a>>> {
        let (run, context) = (&self.run, &self.context);
        let (message, saved) = Box::pin(self.messages()).await?;
        let api = run.made_by(API, ()).await?;
        let named = self.details(agent, api.as_ref(), saved.as_ref()).await?;
        let captured = "gateway.session_results:execution_result.get";
        let captured = run.made_by(captured, ()).await?;
        let before = tokens(agent).await?;
        let [is_muted, session, kind, wants_reply] = attributes(
            context,
            [
                "mute_notification_reply",
                "session_id",
                "persist_user_display_kind",
                "reply_expected",
            ],
        )
        .await?;
        let scope = run.other("agent.notification_presentation:notification_turn");
        let muted = json!({"muted": is_muted, "session_id": or_nothing(&session)});
        let is_muted = is_true(&is_muted);
        let work = self.converse_in(agent, message, named, (kind, wants_reply), is_muted);
        let result = scope.within_named("", [agent], muted, work).await?;
        if let Some(captured) = captured {
            let after = tokens(agent).await?;
            let [incoming, outgoing] =
                [after.0 - before.0, after.1 - before.1].map(|count| count.max(0));
            let usage = json!({
                "input_tokens": incoming,
                "output_tokens": outgoing,
                "total_tokens": incoming + outgoing,
            });
            captured.put("", "usage", usage).await?;
            let settle = "gateway.run_turn_runner:_settle_api_runtime_lock";
            run.made_by(settle, (agent, &result, captured)).await?;
        }
        Ok(result)
    }

    async fn converse_in(
        &self,
        agent: &Live<'a>,
        message: Option<Live<'a>>,
        mut named: Dictionary,
        reply: (Value, Value),
        is_muted: bool,
    ) -> Done<Option<Live<'a>>> {
        const NEEDS_REPLY: &str = "_silence_marker_needs_reply";
        let may_be_silent = self.run.other("gateway.response_filters:silence_allowed");
        let may_be_silent = may_be_silent.says("", reply).await?;
        agent.set(NEEDS_REPLY, !may_be_silent).await?;
        if may_be_silent
            && !is_muted
            && member(&self.context, "source.platform").await? == "local"
            && self.accepts(agent, "hold_silence_reply").await?
        {
            named.put("hold_silence_reply", true);
        }
        let result = agent
            .make_named("run_conversation", [message], named.into())
            .await;
        agent.set(NEEDS_REPLY, false).await?;
        result
    }
}

/// The tokens that the agent used so far: read and written.
async fn tokens(agent: &Live<'_>) -> Done<(i64, i64)> {
    let fields = ["session_prompt_tokens", "session_completion_tokens"];
    let [read, written] = attributes(agent, fields).await?;
    let count = |value: &Value| value.as_i64().unwrap_or_default();
    Ok((count(&read), count(&written)))
}

/// After the call of the agent.
impl Work<'_> {
    /// The topic of a Telegram chat, when the message did not have it.
    async fn find_thread(&self, session: &Value) -> Done<()> {
        let named = json!({"session_id": session});
        let find = "persistence.routing.get_topic_binding_for_session";
        let Some(known) = self.runner.make_named(find, (), named).await? else {
            return Ok(());
        };
        let thread: Value = known.field("thread_id").await?;
        if !is_true(&thread) {
            return Ok(());
        }
        let thread = str_of(&thread);
        self.context
            .part("source")
            .await?
            .set("thread_id", &thread)
            .await?;
        let old: Value = self.context.field("session_id").await?;
        let [old, new] = [&old, session].map(shown);
        tracing::debug!(
            "Restored source.thread_id={thread} from binding after session split {old} → {new}"
        );
        Ok(())
    }

    /// A long conversation gets a new id when the agent makes it shorter. The chat must follow it. It gives whether
    /// the conversation became shorter with the same id, the new id, and how many old messages the result has.
    async fn follow_chat(&self) -> Done<(bool, Value, usize)> {
        let (runner, context) = (&self.runner, &self.context);
        let holder = context.part("agent_holder").await?;
        let agent = holder.item(0).await?;
        let session: Value = context.field("session_id").await?;
        let (mut is_shorter, mut new) = (false, session.clone());
        if let Some(agent) = &agent {
            is_shorter = agent.is_on("_last_compaction_in_place").await?;
            let own: Option<Value> = agent.known_field("session_id").await?;
            new = own.unwrap_or(new);
        }
        let is_split = agent.is_some() && is_true(&self.key().await?) && new != session;
        if is_split {
            self.split(&session, &new).await?;
        }
        let id: Value = context.field("inbound_message_id").await?;
        let own = self.run.other("gateway.session_cli_turn:cli_turn");
        let own = own.part_of("", [id]).await?;
        // A model for only one turn does not become the model of the chat.
        if !own.says("get", ["model_override"]).await? {
            let sync = "_sync_session_model_from_agent";
            runner.make(sync, (&new, &agent)).await?;
        }
        let count = if is_split || is_shorter {
            0
        } else {
            self.run.given("agent_history").length().await?
        };
        Ok((is_shorter, new, count))
    }

    async fn split(&self, old: &Value, new: &Value) -> Done<()> {
        let (runner, context) = (&self.runner, &self.context);
        let key = self.key().await?;
        let [old_text, new_text] = [old, new].map(shown);
        let key_text = some(&key).map_or_else(|| "?".to_owned(), str_of);
        tracing::info!("Session split detected: {old_text} → {new_text} (compression)");
        let entry = runner.make("session_store._entries.get", [&key]).await?;
        let Some(entry) = entry else { return Ok(()) };
        let [own] = attributes(&entry, ["session_id"]).await?;
        let source = context.part("source").await?;
        let mut is_saved = false;
        if !context.says("_run_still_current", ()).await? {
            let generation: Value = context.field("run_generation").await?;
            tracing::info!(
                "Skipping session split sync for stale run {key_text} — generation {} is no longer current",
                shown(&generation)
            );
        } else if own == *new {
            is_saved = true;
        } else if own != *old {
            tracing::info!(
                "Skipping session split sync for {key_text} because the session binding moved from {old_text} to \
                 {} before compression finished",
                shown(&own)
            );
        } else if !new.is_null() {
            let adopt = "session_store.adopt_compression_child";
            if runner.says(adopt, (&key, old, new)).await? {
                let record = "session_store._record_gateway_session_peer";
                runner.make(record, (new, &key, &source)).await?;
                is_saved = true;
            } else {
                tracing::info!(
                    "Skipping session split sync for {key_text}: the route moved off {old_text}"
                );
            }
        }
        if !is_saved {
            return Ok(());
        }
        let [platform, kind, thread] =
            attributes(&source, ["platform", "chat_type", "thread_id"]).await?;
        if is_word(&platform, "telegram")
            && kind == "dm"
            && thread.is_null()
            && runner.child("persistence").await?.is_some()
        {
            let find = "_restore_telegram_thread_id_after_split";
            self.run.make(find, [new]).await?;
        }
        let named = json!({"reason": "agent-run-compression"});
        let sync = "_sync_telegram_topic_binding";
        runner
            .make_named(sync, (source, entry), named)
            .await
            .map(drop)
    }

    /// The text that the agent gets besides the conversation: about the place, and from the settings of the chat.
    async fn prompt(&self) -> Done<String> {
        let context = &self.context;
        if let Some(api) = self.run.made_by(API, ()).await? {
            let settings = api.part_of("__getitem__", ["settings"]).await?;
            let prompt: Value = settings.call("get", ["ephemeral_system_prompt"]).await?;
            return Ok(or_nothing(&prompt));
        }
        let [prompt, own] = attributes(context, ["context_prompt", "channel_prompt"]).await?;
        let mut all = or_nothing(&prompt);
        let source = context.part("source").await?;
        let [platform, chat, thread, parent] = attributes(
            &source,
            ["platform", "chat_id", "thread_id", "parent_chat_id"],
        )
        .await?;
        let chat = some(&chat).cloned().unwrap_or_else(|| "".into());
        let named = json!({"thread_id": thread, "parent_id": parent, "source": source});
        let find = "_get_system_prompt_for_channel";
        let of_channel: Value = self
            .runner
            .call_named(find, (platform, chat), named)
            .await?;
        for more in [strip(&or_nothing(&own)).to_owned(), or_nothing(&of_channel)] {
            if !more.is_empty() {
                let both = format!("{all}\n\n{more}");
                strip(&both).clone_into(&mut all);
            }
        }
        Ok(all)
    }
}

/// Adds the files that a tool made in this turn and that the answer does not name.
async fn with_files(result: &Live<'_>, text: String) -> Done<String> {
    const VOICE: &str = "[[audio_as_voice]]";
    let names_files = text.contains("MEDIA:");
    if names_files && text.contains(VOICE) {
        return Ok(text);
    }
    let length: usize = result
        .function("builtins:len", [Object::argument("agent_history")])
        .await?;
    let named = json!({
        "history_offset": length,
        "history_media_paths": Object::argument("history_media_paths"),
    });
    let messages = result.make("get", ("messages", NONE)).await?;
    let collect = result.other("gateway.run_media_append:_collect_auto_append_media_tags");
    let found: Tuple<(Value, Truth)> = collect.call_named("", [messages], named).await?;
    let (tags, Truth(is_voice)) = found.items;
    let tags: Vec<String> = members(&tags).into_iter().flatten().map(str_of).collect();
    if !names_files {
        if tags.is_empty() {
            return Ok(text);
        }
        let mut all = vec![text];
        all.extend(is_voice.then(|| VOICE.to_owned()));
        let start = all.len();
        for tag in tags {
            if !all[start..].contains(&tag) {
                all.push(tag);
            }
        }
        return Ok(all.join("\n"));
    }
    if !is_voice {
        return Ok(text);
    }
    // The answer names the voice file itself, so only the word that makes it a voice message is missing.
    let extract = "gateway.run_turn_runner:BasePlatformAdapter.extract_media";
    let parts: Live<'_> = result.other(extract).part_of("", [&text]).await?;
    let known: Vec<Value> = must(parts.item(0).await?)?.call("copy", ()).await?;
    let known = known
        .iter()
        .filter_map(|row| members(row)?.first().map(str_of));
    let known = expanded(result, &known.collect::<Vec<_>>()).await?;
    let sounds: Value = result
        .other("gateway.run_turn_runner:_AUDIO_EXTS")
        .field("")
        .await?;
    let sounds: Vec<String> = members(&sounds).into_iter().flatten().map(str_of).collect();
    let is_sound = |tag: &&String| {
        let end = Path::new(tag).extension();
        let end = end.map(|end| format!(".{}", end.to_string_lossy().to_lowercase()));
        end.is_some_and(|end| sounds.contains(&end))
    };
    let made = tags.iter().filter(is_sound);
    let made = made.map(|tag| tag.strip_prefix("MEDIA:").unwrap_or(tag).to_owned());
    let made = expanded(result, &made.collect::<Vec<_>>()).await?;
    Ok(if made.iter().any(|path| known.contains(path)) {
        format!("{VOICE}\n{text}")
    } else {
        text
    })
}

/// The paths, with the home folder in the place of `~`.
async fn expanded(near: &Live<'_>, paths: &[String]) -> Done<Vec<String>> {
    let all = made("builtins:map", &(Object::name("os.path:expanduser"), paths));
    near.function("builtins:list", [all]).await
}
