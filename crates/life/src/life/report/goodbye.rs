//! The last report before the computer sleeps, and the last one before the gateway stops.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{answer_of, constant, now, own};
use crate::{
    commands::step::{Step, new},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
    },
};

/// The last steps of a stop. With a report, it sends the report, and without one, it reads the state.
const LAST: &str = "gateway.status_report.reporter:StatusReporter._say_stopping.<locals>.<lambda>";
const IN_TIME: &str =
    "gateway.status_report.reporter:StatusReporter._done_by.<locals>.by_the_deadline";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status_report.reporter:StatusReporter.goodbye",
        |call| async { say_goodbye(&Live::argument(call, "self")).await }
    ),
    // The computer did not sleep, or it works again. So the quiet minute after the goodbye ends.
    flow!(
        "gateway.status_report.reporter:StatusReporter.awake",
        |call| async {
            let this = Live::argument(call, "self");
            if now(&this).await? >= this.field("_no_beat_before").await? {
                return Ok(());
            }
            let count: i64 = this.field("_awakes").await?;
            this.set("_awakes", count + 1).await?;
            let end: f64 = this.field("_held_off_until").await?;
            this.set("_due_at", end).await?;
            this.set("_no_beat_before", end).await
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._goodbye_done",
        |call| async {
            let this = Live::argument(call, "self");
            let task = this.given("task");
            this.call::<IgnoredAny>("_goodbyes.discard", [&task])
                .await?;
            if !is_true(&task.call("cancelled", ()).await?)
                && let Some(error) = task.make("exception", ()).await?
            {
                let kind: String = error.field("__class__.__name__").await?;
                tracing::debug!("status report: goodbye not sent ({kind})");
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._say_goodbye",
        |call, seq: Value, quiet_until: f64, awakes: i64| async {
            let this = Live::argument(call, "self");
            if !is_true(&this.call("_become_sender", ()).await?) {
                tracing::debug!("status report: goodbye not sent (not the sender)");
                return Ok(());
            }
            let about = json!({"seq": seq});
            let body = this
                .part_of_named("_next_report", ["goodbye"], about)
                .await?;
            if this.field::<i64>("_awakes").await? != awakes || now(&this).await? >= quiet_until {
                tracing::debug!(
                    "status report: goodbye not sent (held up until its quiet minute had ended)"
                );
                return Ok(());
            }
            let args = (own(&this, "post_report"), this.part("_target").await?, body);
            let about = json!({
                "timeout": own(&this, "_GOODBYE_TIMEOUT_S"), "opener": this.child("_opener").await?,
            });
            let outcome = this.part_of_named("_off_loop", args, about).await?;
            this.call::<IgnoredAny>("_hold_after_goodbye", [&outcome])
                .await?;
            let kind: String = outcome.field("kind").await?;
            tracing::info!(
                "status report: goodbye {kind} ({})",
                answer_of(&outcome).await?
            );
            Ok(())
        }
    ),
    // Nobody sends a goodbye again, but the host can ask for a wait before the next report.
    flow!(
        "gateway.status_report.reporter:StatusReporter._hold_after_goodbye",
        |call| async {
            let this = Live::argument(call, "self");
            let wait: Value = this
                .call("_wait_asked_for", [this.given("outcome")])
                .await?;
            if wait.is_null() {
                return Ok(());
            }
            this.set("_receiver_holds_off", true).await?;
            let end: f64 = this.field("_no_beat_before").await?;
            let end = end.max(this.field("_held_off_until").await?);
            this.set("_no_beat_before", end).await?;
            let next: f64 = this.field("_due_at").await?;
            this.set("_due_at", next.max(end)).await
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._say_stopping",
        |call| async { say_stop(&Live::argument(call, "self")).await }
    ),
    inner!(LAST, |call| async {
        let this = Live::argument(call, "self");
        let Some(body) = this.given("body").child("").await? else {
            return this.make("_read_scoped_source", ()).await;
        };
        let about = json!({"timeout": this.given("left"), "opener": this.child("_opener").await?});
        let post = own(&this, "post_report");
        post.make_named("", (this.part("_target").await?, body), about)
            .await
    }),
    // A thread that comes to the work too late does not do it.
    flow!(
        "gateway.status_report.reporter:StatusReporter._done_by",
        |call, deadline: f64| async {
            let this = Live::argument(call, "self");
            let time: f64 = own(&this, "time.monotonic").call("", ()).await?;
            let until = time + (deadline - loop_time(&this).await?);
            let known = json!({"fn": this.given("fn"), "until": until});
            let work = this.callback(IN_TIME, known, &[]).await?;
            let work = this.part_of("_submit", [work]).await?;
            let work = own(&this, "asyncio.wrap_future").later("", [work]).await?;
            this.make("_outlast", (work, deadline)).await
        }
    ),
    inner!(IN_TIME, |call, until: f64| async {
        let work = Live::argument(call, "fn");
        let left = until - own(&work, "time.monotonic").call::<f64>("", ()).await?;
        if left <= 0.0 {
            return Err(HermesError::new(
                "builtins:TimeoutError",
                "past the stop deadline",
            ));
        }
        work.make("", [left]).await
    }),
    // A cancel does not end the wait, and an error is as an answer that comes too late.
    flow!(
        "gateway.status_report.reporter:StatusReporter._outlast",
        |call, deadline: f64| async {
            let work = Live::argument(call, "work");
            let read = own(&work, "consume_detached_task_result");
            work.call::<IgnoredAny>("add_done_callback", [read]).await?;
            loop {
                let left = deadline - loop_time(&work).await?;
                let is_done = is_true(&work.call("done", ()).await?);
                if is_done || left <= 0.0 {
                    break;
                }
                let all = new("builtins:set", [[&work]], json!({}));
                let wait = own(&work, "asyncio.wait");
                let wait = wait.call_named::<IgnoredAny>("", [all], json!({"timeout": left}));
                match wait.await {
                    Err(error) if !error.is_cancel() => return Err(error),
                    _ => (),
                }
            }
            if loop_time(&work).await? >= deadline
                || !is_true(&work.call("done", ()).await?)
                || is_true(&work.call("cancelled", ()).await?)
                || work.make("exception", ()).await?.is_some()
            {
                return Ok(None);
            }
            work.make("result", ()).await
        }
    ),
];

/// The time of the clock of the event loop.
pub(super) async fn loop_time(near: &Live<'_>) -> Step<f64> {
    let events = own(near, "asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    events.call("time", ()).await
}

async fn next_number(this: &Live<'_>) -> Step<Value> {
    this.function("builtins:next", [this.part("_seqs").await?])
        .await
}

/// Starts the report and does not wait for it, because the computer sleeps soon.
async fn say_goodbye(this: &Live<'_>) -> Step<()> {
    if !is_true(&this.field("_is_sender").await?)
        || is_true(&this.field("_receiver_holds_off").await?)
        || is_true(&this.field("_stopping").await?)
    {
        return Ok(());
    }
    this.set("_retry_body", ()).await?;
    let said: i64 = this.field("_goodbyes_said").await?;
    this.set("_goodbyes_said", said + 1).await?;
    let end = now(this).await? + constant::<f64>(this, "_GOODBYE_QUIET_S").await?;
    this.set("_no_beat_before", end).await?;
    this.set("_clock_seen_at", now(this).await?).await?;
    this.set("_due_at", end).await?;
    let events = own(this, "asyncio.get_running_loop")
        .part_of("", ())
        .await?;
    // The number is lower than that of each later report, so the host knows which one is newer.
    let args = (
        next_number(this).await?,
        end,
        this.field::<i64>("_awakes").await?,
    );
    let work = this.later("_say_goodbye", args).await?;
    let Some(task) = events.later("create_task", [work]).await? else {
        return Ok(());
    };
    this.call::<IgnoredAny>("_goodbyes.add", [&task]).await?;
    let end = this.part("_goodbye_done").await?;
    task.call::<IgnoredAny>("add_done_callback", [end])
        .await
        .map(drop)
}

/// Tells the host that this gateway stops. The program waits for the answer, but not longer than some seconds.
async fn say_stop(this: &Live<'_>) -> Step<()> {
    this.set("_stopping", true).await?;
    if !is_true(&this.field("_is_sender").await?)
        || is_true(&this.field("_receiver_holds_off").await?)
        || now(this).await? < this.field("_no_beat_before").await?
    {
        return Ok(());
    }
    let number = next_number(this).await?;
    let end = loop_time(this).await? + constant::<f64>(this, "_STOP_TIMEOUT_S").await?;
    if !is_true(&this.call("_still_the_sender", [end]).await?) {
        tracing::debug!(
            "status report: stopping not sent (not the sender, or no lock answer in time)"
        );
        return Ok(());
    }
    let read = this
        .callback(LAST, json!({"self": this, "body": null}), &["left"])
        .await?;
    let Some(source) = this.make("_done_by", (end, read)).await? else {
        tracing::debug!("status report: stopping not sent (status not read: late or failed)");
        return Ok(());
    };
    let about = json!({
        "seq": number, "boot_id": this.part("boot_id").await?, "source": source, "running": false,
    });
    let body = own(this, "build_report")
        .part_of_named("", ["beat"], about)
        .await?;
    let post = this
        .callback(LAST, json!({"self": this, "body": body}), &["left"])
        .await?;
    match this.make("_done_by", (end, post)).await? {
        None => tracing::debug!("status report: stopping not answered (late or failed)"),
        Some(outcome) => {
            let kind: String = outcome.field("kind").await?;
            let answer = answer_of(&outcome).await?;
            tracing::info!("status report: stopping {kind} ({answer})");
        }
    }
    Ok(())
}
