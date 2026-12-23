//! The turn waits for the summary, but not too long.

use serde_json::{Value, json};

use super::super::tools::{sleep, tell};
use super::{CLOCK, main_file};
use crate::gateway::{
    access::ask::{Done, except, is_a, must},
    busy::{NONE, fields, made},
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Truth, is_true},
    },
};

const TIMEOUT: &str = "builtins:TimeoutError";
/// The shortest wait.
const MOMENT: f64 = 0.005;

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_wait_for_summary",
        |call| async {
            let attempt = Live::argument(call, "attempt");
            let limits = [
                "timeout_seconds",
                "total_ceiling_seconds",
                "max_turn_hold_seconds",
            ];
            let (idle, most, hold) = fields(&Live::argument(call, "hs"), &limits).await?;
            let wait = Wait {
                start: attempt.field("wait_started").await?,
                run: Live::argument(call, "self"),
                idle,
                most,
                hold,
            };
            Box::pin(wait.summary()).await
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_cancel_or_adopt",
        |call, context: Value| async {
            let run = Live::argument(call, "self");
            let attempt = Live::argument(call, "attempt");
            let fence = attempt.part("commit_fence").await?;
            // The worker has a lock while it writes, and a write can hang. So nobody waits for the lock here.
            while !fence.is_on("commit_in_flight").await? {
                match fence.call("try_cancel_before_commit", ()).await? {
                    None => sleep(&run, 0.025).await?,
                    Some(true) => {
                        tell(&fence, "release_cancelled_compression_lock", ()).await?;
                        let clean = "_hmwa_hygiene_defer_cleanup";
                        tell(&run, clean, (&attempt, context)).await?;
                        return Ok(None);
                    }
                    Some(false) => break,
                }
            }
            let work = Object::argument("attempt.future");
            let done = run.made_by("asyncio:wait_for", (work, Value::Null)).await?;
            must(done)?.item(0).await
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_defer_cleanup",
        |call, context: Value| async {
            let run = Live::argument(call, "self");
            let args = ["attempt.future", "attempt.agent"].map(Object::argument);
            let later = "_defer_agent_cleanup_until_future_done";
            run.call_named::<()>(later, args, json!({"context": context}))
                .await?;
            let attempt = Live::argument(call, "attempt");
            attempt.set("cleanup_deferred", true).await
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_stamp",
        |call, desc: Value, provenance_name: Value, debug_label: Value| async {
            let agent = Live::argument(call, "agent");
            let reason = str_of(&provenance_name);
            let reason = format!("agent.session_activity:ActivityProvenance.{reason}");
            let args = (&agent, desc, Object::name(&reason), debug_label);
            let stamp = main_file!("_stamp_hygiene_compression_provenance");
            agent.function::<()>(stamp, args).await
        }
    ),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_notify",
        |call, meta: Value, message: Value, what: Value| async {
            let run = Live::argument(call, "self");
            let told = tell_person(&run, meta, message).await;
            if let Err(error) = except(told)? {
                let what = str_of(&what);
                tracing::warn!("Failed to deliver {what} to user: {}", error.text());
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_turn_hygiene:GatewayTurnHygieneMixin._hmwa_hygiene_record_failure_cooldown",
        |call, session_key: Value, session_id: Value, reason: Value| async {
            let settings = Live::argument(call, "hs");
            let seconds: f64 = settings.field("failure_cooldown_seconds").await?;
            if seconds < 0.0 {
                return Ok(());
            }
            let run = Live::argument(call, "self");
            let count = Object::name(main_file!("_hygiene_cooldown_for_failure"));
            let args = (count, &run, session_key, seconds);
            let pause: Value = run.function("asyncio:to_thread", args).await?;
            let save = main_file!("_record_hygiene_cooldown");
            run.function::<()>(save, (&run, session_id, pause, reason))
                .await
        }
    )
    .keeps(KEPT),
    turn!(
        "gateway.run:hygiene_wait_should_extend",
        |call, idle: f64, timeout: f64, waited: f64, ceiling: f64, fence_cancelled: Truth| async {
            let _ = call;
            Ok(!fence_cancelled.0 && idle < timeout && waited < ceiling)
        }
    ),
];

pub(super) const KEPT: &[&str] = &["attempt", "hs", "session_entry", "source"];

async fn tell_person(run: &Live<'_>, meta: Value, message: Value) -> Done<()> {
    let source = run.given("source");
    let may_tell = run.other("gateway.bot_peer_notices:automatic_notices_allowed");
    if !may_tell.says("", [&source]).await? {
        return Ok(());
    }
    let adapter = run.make("_delivery_adapter_for", [&source]).await?;
    let Some(adapter) = adapter else {
        return Ok(());
    };
    let chat: Value = source.field("chat_id").await?;
    if !adapter.is_true().await? || !is_true(&chat) {
        return Ok(());
    }
    let named = json!({
        "metadata": meta,
        "logical_platform": Object::argument("source.platform"),
    });
    adapter
        .make_named("emit_warning", (chat, message), named)
        .await
        .map(drop)
}

/// The turn waits. All times are seconds.
struct Wait<'a> {
    run: Live<'a>,
    start: f64,
    /// How long the model may say nothing.
    idle: f64,
    /// How long the whole summary may take.
    most: f64,
    /// How long the message of the person may wait.
    hold: f64,
}

/// The state of the work at one moment.
struct Moment {
    is_cancelled: bool,
    /// The time since the last word of the model.
    silence: f64,
    /// The end of the work, counted from its start. It moves while the model still reads the chat.
    end: f64,
    waited: f64,
}

impl<'a> Wait<'a> {
    async fn look(&self) -> Done<Moment> {
        let fence = Object::argument("attempt.commit_fence");
        let ceiling = "agent.conversation_compression_deadline:effective_ceiling";
        let silence = Object::argument("attempt.commit_fence.seconds_since_progress");
        let state = (
            Object::argument("attempt.commit_fence.is_cancelled"),
            made("operator:call", &[silence]),
            made(ceiling, &(fence, self.most, self.start)),
            made(CLOCK, &NONE),
        );
        let state = self.run.function("builtins:list", [state]).await?;
        let (is_cancelled, silence, end, now): (Truth, f64, f64, f64) = state;
        Ok(Moment {
            is_cancelled: is_cancelled.0,
            silence,
            end,
            waited: now - self.start,
        })
    }

    async fn summary(&self) -> Done<Option<Live<'a>>> {
        loop {
            let before = self.look().await?;
            if before.is_cancelled {
                return Err(HermesError::new(TIMEOUT, ""));
            }
            let idle_rest = (self.idle - before.silence).max(MOMENT);
            let rest = self.hold - before.waited;
            let rest = rest.min(before.end - before.waited).max(MOMENT);
            // A short wait, so that a `/stop` counts at once.
            let slice = idle_rest.min(rest).min(0.25);
            let work = made("asyncio:shield", &[Object::argument("attempt.future")]);
            let error = match self.run.made_by("asyncio:wait_for", (work, slice)).await {
                Ok(done) => return must(done)?.item(0).await,
                Err(error) => error,
            };
            if !is_a(&self.run, &error, &[TIMEOUT]).await? {
                return Err(error);
            }
            self.go_on(error, slice >= idle_rest - 1e-9).await?;
        }
    }

    /// Gives the error when the wait is over.
    async fn go_on(&self, error: HermesError, was_silent: bool) -> Done<()> {
        let now = self.look().await?;
        if now.is_cancelled {
            return Err(error);
        }
        let session = self.run.given("session_entry.session_id");
        let session = session.field("");
        if now.waited >= self.hold {
            let (waited, hold) = (now.waited, self.hold);
            tracing::info!(
                "Session hygiene compression for session {} exceeded the turn-hold budget ({waited:.1}s >= \
                 {hold:.1}s) — abandoning inline wait, proceeding without compression this turn",
                str_of(&session.await?)
            );
            let text = format!("turn-hold budget {hold:.1}s elapsed after {waited:.1}s");
            return Err(HermesError::new(
                main_file!("HygieneTurnHoldExceeded"),
                text,
            ));
        }
        let named = json!({
            "idle": now.silence,
            "timeout": self.idle,
            "waited": now.waited,
            "ceiling": now.end,
            "fence_cancelled": now.is_cancelled,
        });
        let goes_on = self.run.other(main_file!("hygiene_wait_should_extend"));
        if !goes_on.call_named("", (), named).await? {
            return Err(error);
        }
        if was_silent {
            tracing::info!(
                "Session hygiene compression for session {} still streaming after {:.0}s (last progress {:.1}s \
                 ago) — extending wait (ceiling {:.0}s)",
                str_of(&session.await?),
                now.waited,
                now.silence,
                now.end
            );
        }
        Ok(())
    }
}
