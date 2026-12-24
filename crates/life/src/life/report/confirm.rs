//! Which gateway sends the reports. More than one gateway of a computer can have the same address, and a lock decides.
//! The gateway asks for the lock before each report, because another one can have taken it while this one stood still.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::own;
use crate::{
    commands::step::{Step, is_a},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
    },
};

const FREE_LATER: &str =
    "gateway.status_report.reporter:StatusReporter._still_the_sender.<locals>.<lambda>";
const FREE: &str = "gateway.status_report.reporter:StatusReporter._confirm.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status_report.reporter:StatusReporter._still_the_sender",
        |call, deadline: f64| async { still_sends(&Live::argument(call, "self"), deadline).await }
    ),
    inner!(FREE_LATER, |call| async {
        let this = Live::argument(call, "self");
        let args = (this.given("done"), true);
        this.call::<IgnoredAny>("_give_back_if_held", args)
            .await
            .map(drop)
    }),
    // One question at a time, so a report and a goodbye get the same answer.
    flow!(
        "gateway.status_report.reporter:StatusReporter._become_sender",
        |call| async {
            let this = Live::argument(call, "self");
            let question = match open_question(&this).await? {
                Some(question) => question,
                None => {
                    let events = own(&this, "asyncio.get_running_loop")
                        .part_of("", ())
                        .await?;
                    let work = this.later("_confirm", ()).await?;
                    let question = events.later("create_task", [work]).await?;
                    let question = question.ok_or_else(nothing)?;
                    this.set("_confirming", &question).await?;
                    let read = own(&this, "consume_detached_task_result");
                    question
                        .call::<IgnoredAny>("add_done_callback", [read])
                        .await?;
                    question
                }
            };
            own(&this, "asyncio.shield")
                .call::<Value>("", [question])
                .await
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._confirm",
        |call| async { confirm(&Live::argument(call, "self")).await }
    ),
    inner!(FREE, |call, was_sender: Value| async {
        let this = Live::argument(call, "self");
        let args = (this.given("done"), was_sender);
        this.call::<IgnoredAny>("_give_back_if_held", args)
            .await
            .map(drop)
    }),
    flow!(
        "gateway.status_report.reporter:StatusReporter._give_back",
        |call| async {
            let this = Live::argument(call, "self");
            let args = (own(&this, "_LOCK_SCOPE"), this.part("_target.url").await?);
            let release = own(&this, "release_scoped_lock");
            release.call::<IgnoredAny>("", args).await.map(drop)
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._give_back_if_held",
        |call, was_sender: bool| async {
            let this = Live::argument(call, "self");
            let taking = this.given("taking");
            let has_lock = was_sender
                || (!is_true(&taking.call("cancelled", ()).await?)
                    && taking.make("exception", ()).await?.is_none()
                    && is_true(&taking.part_of("result", ()).await?.value(0).await?));
            if has_lock {
                this.call::<IgnoredAny>("_give_back", ()).await?;
            }
            Ok(())
        }
    ),
    // Says each reason only once.
    flow!(
        "gateway.status_report.reporter:StatusReporter._stand_by",
        |call, level: Value, why: String| async {
            let this = Live::argument(call, "self");
            if this
                .field::<Option<String>>("_standing_by_for")
                .await?
                .as_ref()
                == Some(&why)
            {
                return Ok(());
            }
            this.set("_standing_by_for", &why).await?;
            let args = (level, "status report: %s; standing by", why);
            own(&this, "logger")
                .call::<IgnoredAny>("log", args)
                .await
                .map(drop)
        }
    ),
];

fn nothing() -> HermesError {
    HermesError::new("builtins:TypeError", "there is no task")
}

/// The question about the lock that waits for its answer.
async fn open_question<'a>(this: &Live<'a>) -> Step<Option<Live<'a>>> {
    match this.child("_confirming").await? {
        Some(question) if !is_true(&question.call("done", ()).await?) => Ok(Some(question)),
        _ => Ok(None),
    }
}

/// Asks for the lock in a thread.
async fn take<'a>(this: &Live<'a>) -> Step<Live<'a>> {
    let args = (
        own(this, "acquire_scoped_lock"),
        own(this, "_LOCK_SCOPE"),
        this.part("_target.url").await?,
    );
    this.part_of("_submit", args).await
}

/// Whether this gateway still has the lock while it stops. No answer in time is no.
async fn still_sends(this: &Live<'_>, end: f64) -> Step<bool> {
    if let Some(question) = open_question(this).await? {
        return Ok(is_true(&this.call("_outlast", (question, end)).await?));
    }
    let taking = take(this).await?;
    let answer = own(this, "asyncio.wrap_future")
        .later("", [&taking])
        .await?;
    let Some(answer) = this.make("_outlast", (answer, end)).await? else {
        // A late answer takes the lock after the gateway gave it back, so the thread gives it back then.
        this.set("_is_sender", false).await?;
        let free = this
            .callback(FREE_LATER, json!({"self": this}), &["done"])
            .await?;
        taking
            .call::<IgnoredAny>("add_done_callback", [free])
            .await?;
        return Ok(false);
    };
    let does_send = is_true(&answer.value(0).await?);
    this.set("_is_sender", does_send).await?;
    Ok(does_send)
}

async fn confirm(this: &Live<'_>) -> Step<bool> {
    let taking = take(this).await?;
    let answer = own(this, "asyncio.wrap_future")
        .later("", [&taking])
        .await?;
    let answer = own(this, "asyncio.shield").part_of("", [answer]).await;
    let taken = match answer {
        Ok(answer) => Some(is_true(&answer.value(0).await?)),
        // The event loop ends, so only the thread can give the lock back.
        Err(error) if error.is_cancel() => {
            let known =
                json!({"self": this, "was_sender": this.field::<bool>("_is_sender").await?});
            this.set("_is_sender", false).await?;
            let free = this.callback(FREE, known, &["done"]).await?;
            taking
                .call::<IgnoredAny>("add_done_callback", [free])
                .await?;
            return Err(error);
        }
        Err(error) => {
            let does_stop = this.field::<bool>("_stopped").await?;
            if !does_stop && !is_a(this, &error, &["builtins:OSError"]).await? {
                return Err(error);
            }
            None
        }
    };
    let does_send: bool = this.field("_is_sender").await?;
    if this.field("_stopped").await? {
        if taken.unwrap_or(does_send) {
            this.call::<IgnoredAny>("_give_back", ()).await?;
        }
        this.set("_is_sender", false).await?;
        return Ok(false);
    }
    let Some(taken) = taken else {
        // The folder of the locks does not work. No other gateway can take the lock from there either.
        if does_send {
            return Ok(true);
        }
        let why = "the gateway lock directory is not usable (it must be writable by this user, on a disk with free \
                   space)";
        let args = (own(this, "logging.WARNING"), why);
        this.call::<IgnoredAny>("_stand_by", args).await?;
        return Ok(false);
    };
    this.set("_is_sender", taken).await?;
    if taken {
        this.set("_standing_by_for", ()).await?;
    } else {
        let args = (
            own(this, "logging.INFO"),
            "another gateway on this machine is the sender",
        );
        this.call::<IgnoredAny>("_stand_by", args).await?;
    }
    Ok(taken)
}
