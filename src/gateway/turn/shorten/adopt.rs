//! The summary takes the place of the long chat.

use serde_json::{Value, json};

use super::{
    super::tools::{attributes, in_worker_named, some, tell},
    main_file,
};
use crate::gateway::{
    access::ask::Done,
    busy::fields,
    commands::loose::grouped,
    python::str_of,
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const ESTIMATE: &str = "agent.model_metadata:estimate_messages_tokens_rough";
const SAY: &str = "gateway.run_turn_hygiene:t";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_adopt_transcript",
        |call, _quick_key: Value, run_generation: Value| async {
            let summary = Summary {
                run: Live::argument(call, "self"),
                attempt: Live::argument(call, "attempt"),
                entry: Live::argument(call, "session_entry"),
                messages: Live::argument(call, "_compressed"),
                turn: (_quick_key, run_generation),
            };
            let items = Box::pin(summary.adopt()).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_apply_result",
        |call, session_key: Value| async {
            let applied = Applied {
                run: Live::argument(call, "self"),
                attempt: Live::argument(call, "attempt"),
                key: session_key,
            };
            Box::pin(applied.apply()).await
        }
    )
    .keeps(KEPT),
];

const KEPT: &[&str] = &[
    "attempt",
    "hs",
    "_compressed",
    "history",
    "plan",
    "session_entry",
    "source",
];

/// The summary of a chat, before the chat has it.
struct Summary<'a> {
    run: Live<'a>,
    attempt: Live<'a>,
    entry: Live<'a>,
    messages: Live<'a>,
    /// The chat and the number of the turn.
    turn: (Value, Value),
}

impl Summary<'_> {
    async fn count(&self, messages: &Live<'_>) -> Done<i64> {
        self.run.function(ESTIMATE, [messages]).await
    }

    /// Says whether the chat has a new id, whether it has the summary under the old id, and its new size.
    async fn adopt(&self) -> Done<(bool, bool, usize, i64)> {
        let (run, agent) = (&self.run, self.run.given("attempt.agent"));
        let new: Value = agent.field("session_id").await?;
        let old: Value = self.entry.field("session_id").await?;
        let mut has_new_id = new != old;
        let mut is_in_place = agent.is_on("_last_compaction_in_place").await?;
        let before = self.count(&run.given("history")).await?;
        let after = self.count(&self.messages).await?;
        if has_new_id && after > before {
            tracing::warn!(
                "Gateway hygiene compression for session {} would grow transcript (~{} -> ~{} tokens); keeping the \
                 original transcript unchanged",
                str_of(&old),
                grouped(before),
                grouped(after)
            );
            has_new_id = false;
        }
        // The new chat is in the database before the entry points to it, so a failure loses no message.
        if has_new_id && !self.move_to(&old, &new).await? {
            (has_new_id, is_in_place) = (false, false);
        }
        let plan = run.given("plan");
        let (old_count, old_tokens, limit): (usize, i64, i64) = fields(
            &plan,
            &["msg_count", "approx_tokens", "warn_token_threshold"],
        )
        .await?;
        let (count, tokens) = if has_new_id || is_in_place {
            self.entry.set("last_prompt_tokens", 0).await?;
            // A summary that made the chat longer is not used.
            let messages = if has_new_id || new == old {
                &self.messages
            } else {
                &run.given("history")
            };
            self.attempt.set("history", messages).await?;
            (messages.length().await?, self.count(messages).await?)
        } else {
            let why = "gateway.run_turn:hygiene_no_commit_reason";
            let why: String = run.function(why, [&agent]).await?;
            tracing::warn!(
                "Gateway hygiene compression for session {} did not rotate or compact in place ({why}) — preserving \
                 the original transcript instead of overwriting it with the summary (#21301).",
                str_of(&old)
            );
            (old_count, old_tokens)
        };
        tracing::info!(
            "Session hygiene: compressed {old_count} → {count} msgs, ~{} → ~{} tokens",
            grouped(old_tokens),
            grouped(tokens)
        );
        if tokens >= limit {
            tracing::warn!(
                "Session hygiene: still ~{} tokens after compression",
                grouped(tokens)
            );
        }
        Ok((has_new_id, is_in_place, count, tokens))
    }

    /// The chat goes on under a new id. Says whether the database has it.
    async fn move_to(&self, old: &Value, new: &Value) -> Done<bool> {
        let (run, entry) = (&self.run, &self.entry);
        let store = run.part("async_session_store").await?;
        let args = (old, new, &self.messages);
        if !store
            .says("persist_rotated_compression_child", args)
            .await?
        {
            tracing::error!(
                "Session hygiene: failed to persist compressed transcript for rotated session {} → {}; keeping the \
                 live entry on the original session so the conversation is not dropped",
                str_of(old),
                str_of(new)
            );
            return Ok(false);
        }
        entry.set("session_id", new).await?;
        let (key, number) = &self.turn;
        tell(run, "_rebind_turn_lease", (key, number, new)).await?;
        tell(&store, "_save", ()).await?;
        let args = (Object::argument("source"), entry);
        let why = json!({"reason": "hygiene-compression"});
        in_worker_named::<()>(run, "_sync_telegram_topic_binding", args, why).await?;
        Ok(true)
    }
}

/// The work after the summary: count failures, and tell the person about them.
struct Applied<'a> {
    run: Live<'a>,
    attempt: Live<'a>,
    key: Value,
}

impl Applied<'_> {
    async fn apply(&self) -> Done<()> {
        let run = &self.run;
        let given = ["attempt", "_compressed", "history", "plan"].map(Object::argument);
        let more = ["session_entry", "source", "_quick_key", "run_generation"];
        let more: Value = more
            .map(|name| (name.to_owned(), json!(Object::argument(name))))
            .into_iter()
            .collect();
        let adopt = "_hmwa_hygiene_adopt_transcript";
        let adopted: Tuple<(Truth, Truth, usize, i64)> = run.call_named(adopt, given, more).await?;
        let (has_new_id, is_in_place, count, tokens) = adopted.items;
        let is_saved = has_new_id.0 || is_in_place.0;
        let compressor = self.attempt.child("agent.context_compressor").await?;
        let was_cancelled = !is_saved && self.attempt.is_on("commit_fence.is_cancelled").await?;
        let has_failed = match &compressor {
            Some(compressor) => compressor.is_on("_last_compress_aborted").await?,
            None => false,
        };
        if was_cancelled || has_failed {
            return self.failed(compressor.as_ref(), was_cancelled).await;
        }
        let named = json!({
            "aborted": false,
            "rotated": has_new_id.0,
            "in_place": is_in_place.0,
            "msg_count": Object::argument("plan.msg_count"),
            "new_count": count,
            "approx_tokens": Object::argument("plan.approx_tokens"),
            "new_tokens": tokens,
        });
        let is_better = run.other(main_file!("hygiene_compaction_recovered"));
        if is_better.call_named("", (), named).await? {
            let forget = Object::name(main_file!("_reset_hygiene_failure_streak"));
            run.function::<()>("asyncio:to_thread", (forget, run, &self.key))
                .await?;
        }
        let Some(compressor) = &compressor else {
            return Ok(());
        };
        // The model for summaries failed, and the main model did the work. Only the user can repair that setting.
        let failure = [
            "_last_aux_model_failure_model",
            "_last_aux_model_failure_error",
        ];
        let [model, error] = attributes(compressor, failure).await?;
        if !is_true(&model) {
            return Ok(());
        }
        let error = self.or_unknown(&error).await?;
        let say = run.other(SAY);
        let named = json!({"model": model, "error": error});
        let text = say.call_named("", ["gateway.compress.aux_failed"], named);
        self.say(text.await?, "aux-model-fallback notice").await
    }

    async fn failed(&self, compressor: Option<&Live<'_>>, was_cancelled: bool) -> Done<()> {
        let run = &self.run;
        let error = match compressor {
            Some(compressor) => {
                let [error] = attributes(compressor, ["_last_summary_error"]).await?;
                error
            }
            None => Value::Null,
        };
        let reason = if was_cancelled {
            &"session hygiene compression cancelled at commit fence".into()
        } else {
            &error
        };
        let [settings, session] = ["hs", "session_entry.session_id"].map(Object::argument);
        let args = (settings, &self.key, session, reason);
        tell(run, "_hmwa_hygiene_record_failure_cooldown", args).await?;
        let args = (
            Object::argument("attempt.agent"),
            "session hygiene compression aborted",
            "AGENT_COMPRESSION_COOLDOWN",
            "hygiene compression abort activity stamp failed",
        );
        tell(run, "_hmwa_hygiene_stamp", args).await?;
        if was_cancelled {
            return Ok(());
        }
        // The text of the provider can have a key in it.
        let hide = run.other("agent.redact:redact_sensitive_text");
        let error = [self.or_unknown(&error).await?];
        let error: Value = hide.call_named("", error, json!({"force": true})).await?;
        tracing::warn!("Session hygiene compression aborted: {}", str_of(&error));
        let text = run.function(SAY, ["gateway.compress.hygiene_failed"]);
        self.say(text.await?, "compression-failure warning").await
    }

    async fn or_unknown(&self, error: &Value) -> Done<Value> {
        match some(error) {
            Some(error) => Ok(error.clone()),
            None => {
                self.run
                    .function(SAY, ["gateway.shared.unknown_error"])
                    .await
            }
        }
    }

    async fn say(&self, text: Value, what: &str) -> Done<()> {
        let [source, place] = ["source", "attempt.meta"].map(Object::argument);
        tell(
            &self.run,
            "_hmwa_hygiene_notify",
            (source, place, text, what),
        )
        .await
    }
}
