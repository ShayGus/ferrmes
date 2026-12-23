//! The summary did not come in time, or somebody stopped the turn. No worker may change the chat behind the back of a
//! newer turn.

use serde_json::{Value, json};

use super::{
    super::tools::{attributes, tell},
    CLOCK, main_file,
    wait::KEPT,
};
use crate::gateway::{
    access::ask::{Done, except},
    busy::NONE,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, is_true},
    },
};

const SAVE_PAUSE: &str = main_file!("_record_hygiene_cooldown");
const SHORT_PAUSE: &str = main_file!("_HYGIENE_TURNHOLD_RETRY_SECONDS");
const LATE: &str = "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_on_turn_hold.<locals>.\
                    _hyg_adopt_or_space_retry";
const CANCELLED: &str = "session hygiene compression cancelled at commit fence";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_on_turn_hold",
        |call, session_key: Value, exc: HermesError| async {
            Box::pin(Late::of(Live::argument(call, "self"), session_key).hold(exc)).await
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_on_timeout",
        |call, session_key: Value, exc: HermesError| async {
            Box::pin(Late::of(Live::argument(call, "self"), session_key).timeout(exc)).await
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_on_unwind",
        |call, session_key: Value| async {
            Late::of(Live::argument(call, "self"), session_key).unwind().await
        }
    )
    .keeps(KEPT),
    inner!(LATE, |call, _sid: Value, _skey: Value| async {
        let given = |name| Live::argument(call, name);
        let run = given("_gw");
        let session = str_of(&_sid);
        if is_saved(&given("_fut"), &given("_agent"), &_sid).await.unwrap_or(false) {
            tracing::info!(
                "Session hygiene compression for session {session} finished after the turn-hold was released — \
                 summary adopted at the watermark-fenced commit boundary (#97963)"
            );
            let forget = main_file!("_reset_hygiene_failure_streak");
            let forgot = run.function::<()>(forget, (&run, _skey)).await;
            if let Err(error) = except(forgot)? {
                let error = error.text();
                tracing::debug!("hygiene streak reset after deferred adoption failed: {error}");
            }
            return Ok(());
        }
        let reason = "hygiene compression deferred: turn-hold budget expired and the detached attempt did not \
                      commit";
        let args = (&run, _sid, Object::name(SHORT_PAUSE), reason);
        run.function::<()>(SAVE_PAUSE, args).await
    })
    .keeps(&["_gw", "_agent", "_fut"]),
];

/// Whether the worker gave the chat its summary.
async fn is_saved(work: &Live<'_>, agent: &Live<'_>, session: &Value) -> Done<bool> {
    if work.make("exception", ()).await?.is_some() {
        return Ok(false);
    }
    if agent.is_on("_last_compaction_in_place").await? {
        return Ok(true);
    }
    let now: Option<Value> = agent.known_field("session_id").await?;
    Ok(now.is_some_and(|now| now != *session))
}

struct Late<'a> {
    run: Live<'a>,
    attempt: Live<'a>,
    /// It says whether the worker may still write.
    fence: Live<'a>,
    entry: Live<'a>,
    key: Value,
}

impl<'a> Late<'a> {
    fn of(run: Live<'a>, key: Value) -> Self {
        Self {
            attempt: run.given("attempt"),
            fence: run.given("attempt.commit_fence"),
            entry: run.given("session_entry"),
            run,
            key,
        }
    }

    async fn session(&self) -> Done<Value> {
        self.entry.field("session_id").await
    }

    async fn waited(&self) -> Done<f64> {
        let start: f64 = self.attempt.field("wait_started").await?;
        Ok(self.run.function::<f64>(CLOCK, NONE).await? - start)
    }

    async fn clean_later(&self, why: &str) -> Done<()> {
        tell(
            &self.run,
            "_hmwa_hygiene_defer_cleanup",
            (&self.attempt, why),
        )
        .await
    }

    /// The summary, if the worker writes it at this moment.
    async fn cancel(&self, why: &str) -> Done<Option<Live<'a>>> {
        let cancel = "_hmwa_hygiene_cancel_or_adopt";
        self.run.make(cancel, (&self.attempt, why)).await
    }

    async fn stamp(&self, text: &str, kind: &str, line: &str) -> Done<()> {
        let agent = Object::argument("attempt.agent");
        tell(&self.run, "_hmwa_hygiene_stamp", (agent, text, kind, line)).await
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

    /// The message of the person waited long enough. This is no failure of the summary.
    async fn hold(&self, error: HermesError) -> Done<Option<Live<'a>>> {
        const WHY: &str = "session hygiene turn-hold";
        let run = &self.run;
        let names = ["commit_watermark_fenced", "is_cancelled"];
        let [keeps_new_messages, is_cancelled] = attributes(&self.fence, names).await?;
        let session = self.session().await?;
        let mut more = "";
        if is_true(&keeps_new_messages) && !is_true(&is_cancelled) {
            // The worker can finish, because its write keeps the messages that come after its start.
            self.clean_later(WHY).await?;
            let agent = Object::argument("attempt.agent");
            let known = json!({"_gw": run, "_sid": session, "_skey": self.key, "_agent": agent});
            let done = run.callback(LATE, known, &["_fut"]).await?;
            tell(&self.attempt, "future.add_done_callback", [done]).await?;
            more = " — the watermark-fenced worker keeps its commit admission and the summary will be adopted when \
                    it finishes";
        } else {
            if let Some(summary) = self.cancel(WHY).await? {
                return Ok(Some(summary));
            }
            let reason = "hygiene compression deferred: turn-hold budget expired while the summary was still \
                          streaming";
            let args = (run, &session, Object::name(SHORT_PAUSE), reason);
            run.function::<()>(SAVE_PAUSE, args).await?;
        }
        self.stamp(
            "session hygiene compression turn-hold",
            "AGENT_COMPRESSION_TURNHOLD",
            "hygiene compression turn-hold activity stamp failed",
        )
        .await?;
        let waited = self.waited().await?;
        tracing::info!(
            "Session hygiene compression for session {} exceeded turn-hold budget ({waited:.1}s); proceeding without \
             compression this turn{more}",
            str_of(&session)
        );
        let text = "gateway.run_turn_hygiene:t";
        let text = run.function(text, ["gateway.compress.turnhold_deferred"]);
        self.say(text.await?, "compression-turnhold notice").await?;
        Err(error)
    }

    async fn timeout(&self, error: HermesError) -> Done<Option<Live<'a>>> {
        let (run, fence) = (&self.run, &self.fence);
        let is_at_end = fence.is_on("deadline_exceeded").await?;
        if is_at_end {
            // The worker looks at the end only between two steps. Its lock stays until it ends.
            let keep = "retain_compression_lock_until_worker_done";
            tell(fence, keep, ()).await?;
        }
        let was_cancelled = fence.is_on("is_cancelled").await?;
        if let Some(summary) = self.cancel("session hygiene timeout").await? {
            return Ok(Some(summary));
        }
        let reason = match (was_cancelled, is_at_end) {
            (true, _) => CANCELLED,
            (_, true) => "session hygiene compression total ceiling exhausted",
            _ => "session hygiene compression timed out with no output from the summary model",
        };
        let session = self.session().await?;
        let settings = Object::argument("hs");
        let args = (settings, &self.key, &session, reason);
        tell(run, "_hmwa_hygiene_record_failure_cooldown", args).await?;
        let text = if was_cancelled {
            CANCELLED
        } else {
            "session hygiene compression timed out"
        };
        self.stamp(
            text,
            "AGENT_COMPRESSION_TIMEOUT",
            "hygiene compression timeout activity stamp failed",
        )
        .await?;
        let session = str_of(&session);
        if was_cancelled {
            tracing::warn!(
                "Session hygiene compression for session {session} was cancelled at the commit fence; continuing \
                 without compression"
            );
            return Err(error);
        }
        let waited = self.waited().await?;
        let has_words: Value = fence.field("progress_observed").await?;
        if is_at_end {
            tracing::warn!(
                "Session hygiene compression for session {session} reached its total ceiling after {waited:.1}s \
                 (progress observed={}); continuing without compression",
                str_of(&has_words)
            );
        } else {
            let silence: f64 = fence.call("seconds_since_progress", ()).await?;
            let most: f64 = run.given("hs").field("total_ceiling_seconds").await?;
            tracing::warn!(
                "Session hygiene compression for session {session} made no progress for {silence:.1}s (total wait \
                 {waited:.1}s, ceiling {most:.1}s); continuing without compression"
            );
        }
        let text = run.other(main_file!("_hygiene_compression_timeout_message"));
        let named = json!({
            "total_exhausted": is_at_end,
            "elapsed": waited,
            "idle_timeout": Object::argument("hs.timeout_seconds"),
            "progress_observed": has_words,
        });
        let text = text.call_named("", (), named).await?;
        self.say(text, "compression-timeout warning").await?;
        Err(error)
    }

    /// The turn ends before the summary. The worker must not write it later.
    async fn unwind(&self) -> Done<()> {
        let run = &self.run;
        tell(&self.fence, "revoke_commit_admission", ()).await?;
        if !self.attempt.is_on("cleanup_deferred").await? {
            self.clean_later("session hygiene unwind").await?;
        }
        let seconds: f64 = run.given("hs").field("failure_cooldown_seconds").await?;
        if seconds < 0.0 {
            return Ok(());
        }
        let save = async {
            let count = main_file!("_hygiene_cooldown_for_failure");
            let pause: Value = run.function(count, (run, &self.key, seconds)).await?;
            let args = (run, self.session().await?, pause, CANCELLED);
            run.function::<()>(SAVE_PAUSE, args).await
        };
        if let Err(error) = except(save.await)? {
            let error = error.text();
            tracing::debug!("hygiene unwind cooldown record failed: {error}");
        }
        Ok(())
    }
}
