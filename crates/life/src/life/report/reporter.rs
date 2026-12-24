//! When a report goes out, and what the answer does to the next one.
//!
//! The clock on the wall decides that. After the computer slept, the time of the next report is over, so the first report
//! goes out at once. The state changes only in the event loop. Files and requests have two threads of their own.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{answer_of, constant, now, own};
use crate::{
    commands::step::{Step, except, named},
    python::is_true,
    rules::{HermesError, Rule, live::Live, macros::flow},
};

/// After an error, one more try comes so soon, in seconds.
const RETRY: &str = "_QUICK_RETRY_S";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status_report.reporter:_jittered",
        |call, interval_s: f64| async {
            let near = Live::name(call, "gateway.status_report.reporter:_JITTER");
            let part: f64 = near.field("").await?;
            let limits = (interval_s * (1.0 - part), interval_s * (1.0 + part));
            own(&near, "random.uniform").call::<f64>("", limits).await
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter.__init__",
        |call| async { set_up(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter.run",
        |call| async { run(&Live::argument(call, "self")).await }
    ),
    // The threads begin with the first work, so a reporter that starts again gets new ones.
    flow!(
        "gateway.status_report.reporter:StatusReporter._submit",
        |call| async {
            let this = Live::argument(call, "self");
            let threads = match this.child("_pool").await? {
                Some(threads) => threads,
                None => {
                    let class = own(&this, "concurrent.futures.ThreadPoolExecutor");
                    let about = json!({"thread_name_prefix": own(&this, "_THREAD_NAME")});
                    let threads = class
                        .part_of_named("", [own(&this, "_THREADS")], about)
                        .await?;
                    this.set("_pool", &threads).await?;
                    threads
                }
            };
            let context = own(&this, "contextvars.copy_context")
                .part_of("", ())
                .await?;
            let mut args = vec![context.part("run").await?, this.given("fn")];
            args.extend(this.given("args").items().await?);
            let known = named(&this.given("kwargs")).await?;
            threads.part_of_named("submit", args, known).await
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._off_loop",
        |call| async {
            let this = Live::argument(call, "self");
            let mut args = vec![this.given("fn")];
            args.extend(this.given("args").items().await?);
            let known = named(&this.given("kwargs")).await?;
            let work = this.part_of_named("_submit", args, known).await?;
            own(&this, "asyncio.wrap_future").make("", [work]).await
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._poll_failed",
        |call, goodbye_since: bool| async {
            let this = Live::argument(call, "self");
            if !goodbye_since {
                let next = now(&this).await? + jittered(&this).await?;
                let floor: f64 = this.field("_no_beat_before").await?;
                this.set("_due_at", next.max(floor)).await?;
            }
            let kind: String = this.given("exc").field("__class__.__name__").await?;
            if !this
                .call::<bool>("_poll_failures.__contains__", [&kind])
                .await?
            {
                this.call::<IgnoredAny>("_poll_failures.add", [&kind])
                    .await?;
                tracing::warn!("status report: no report this interval ({kind})");
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter.poll",
        |call| async { poll(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._next_report",
        |call, kind: Value| async {
            let this = Live::argument(call, "self");
            let number = match this.given("seq").child("").await? {
                Some(number) => number,
                None => {
                    this.other("builtins:next")
                        .part_of("", [this.part("_seqs").await?])
                        .await?
                }
            };
            let read = this.part("_read_scoped_source").await?;
            let source = this.make("_off_loop", [read]).await?;
            let about = json!({
                "seq": number, "boot_id": this.part("boot_id").await?, "source": source,
            });
            own(&this, "build_report")
                .part_of_named("", [kind], about)
                .await
        }
    ),
    // Only the home of the profile, because the state is two files in it.
    flow!(
        "gateway.status_report.reporter:StatusReporter._read_scoped_source",
        |call| async {
            let this = Live::argument(call, "self");
            let profile = own(&this, "scope_for_profile");
            let profile = profile
                .part_of("", [this.part("_launch_home").await?])
                .await?;
            let about = json!({"secrets": {}, "terminal": false});
            own(&this, "bind_state")
                .within_named("", [profile], about, this.make("_read_source", ()))
                .await
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._wait_asked_for",
        |call| async {
            let this = Live::argument(call, "self");
            let outcome = this.given("outcome");
            let kind: String = outcome.field("kind").await?;
            let wait = match kind.as_str() {
                "throttled" => {
                    let most: f64 = constant(&this, "_RETRY_AFTER_MAX_S").await?;
                    let wait: Option<f64> = seconds(&outcome.field("retry_after_s").await?);
                    wait.map(|wait| wait.min(most))
                }
                "rejected" => {
                    let count = this.field::<usize>("_rejections").await? + 1;
                    this.set("_rejections", count).await?;
                    let waits = own(&this, "_REJECTED_BACKOFF_S");
                    let last = waits.length().await?.saturating_sub(1);
                    Some(waits.value(last.min(count - 1)).await?)
                }
                _ => None,
            };
            if let Some(wait) = wait {
                let end: f64 = this.field("_held_off_until").await?;
                let end = end.max(now(&this).await? + wait);
                this.set("_held_off_until", end).await?;
            }
            Ok(wait)
        }
    ),
    flow!(
        "gateway.status_report.reporter:StatusReporter._settle",
        |call, retried: bool, after_goodbye: bool| async {
            settle(&Live::argument(call, "self"), retried, after_goodbye).await
        }
    ),
    flow!(
        "gateway.status_report.reporter:status_reporter_from_launch_env",
        |call| async {
            let near = Live::argument(call, "environ");
            let target = own(&near, "report_target_from_env")
                .make("", [&near])
                .await?;
            let Some(target) = target else {
                return Ok(None);
            };
            let home = own(&near, "get_process_hermes_home")
                .part_of("", ())
                .await?;
            let profile: Value = own(&near, "profile_name_for_home")
                .call("", [&home])
                .await?;
            if profile != "default" {
                tracing::info!(
                    "status report: off for this gateway (only the default profile's gateway reports)"
                );
                return Ok(None);
            }
            let class = own(&near, "StatusReporter");
            class
                .make_named("", [target], json!({"launch_home": home}))
                .await
        }
    ),
];

/// A time that can be infinite.
fn seconds(value: &Value) -> Option<f64> {
    match value.get("$float") {
        Some(_) => Some(f64::INFINITY),
        None => value.as_f64(),
    }
}

async fn jittered(this: &Live<'_>) -> Step<f64> {
    let interval: Value = this.field("_interval_s").await?;
    own(this, "_jittered").call("", [interval]).await
}

async fn set_up(this: &Live<'_>) -> Step<()> {
    let id: Value = own(this, "secrets.token_hex").call("", [16]).await?;
    let numbers = own(this, "itertools.count").part_of("", [1]).await?;
    let set = this.other("builtins:set");
    let mut fields = Map::from_iter([
        ("boot_id".to_owned(), id),
        ("_target".to_owned(), json!(this.given("target"))),
        ("_launch_home".to_owned(), json!(this.given("launch_home"))),
        ("_read_source".to_owned(), json!(this.given("read_source"))),
        ("_opener".to_owned(), json!(this.given("opener"))),
        ("_seqs".to_owned(), json!(numbers)),
        ("_interval_s".to_owned(), json!(own(this, "INTERVAL_S"))),
        (
            "_poll_failures".to_owned(),
            json!(set.part_of("", ()).await?),
        ),
        ("_goodbyes".to_owned(), json!(set.part_of("", ()).await?)),
    ]);
    let mut all = |names: &[&str], value: &Value| {
        fields.extend(names.iter().map(|name| ((*name).to_owned(), value.clone())));
    };
    all(&["_goodbyes_said", "_awakes", "_rejections"], &json!(0));
    all(
        &[
            "_due_at",
            "_last_poll_at",
            "_clock_seen_at",
            "_no_beat_before",
            "_held_off_until",
        ],
        &json!(0.0),
    );
    all(
        &[
            "_retry_body",
            "_standing_by_for",
            "_last_kind",
            "_pool",
            "_confirming",
        ],
        &Value::Null,
    );
    all(
        &["_receiver_holds_off", "_is_sender", "_stopped", "_stopping"],
        &json!(false),
    );
    this.call("__dict__.update", [fields]).await
}

async fn is_on(this: &Live<'_>, name: &str) -> Step<bool> {
    Ok(is_true(&this.field(name).await?))
}

async fn run(this: &Live<'_>) -> Step<()> {
    this.set("_stopped", false).await?;
    let is_running = this.given("is_running");
    let work = async {
        match poll_forever(this, &is_running).await {
            Ok(()) => this.call::<IgnoredAny>("_say_stopping", ()).await.map(drop),
            // A stop cancels this task too, sometimes before it saw that the gateway stops.
            Err(error) if error.is_cancel() => {
                if !is_true(&is_running.call("", ()).await?) {
                    this.call::<IgnoredAny>("_say_stopping", ()).await?;
                }
                Err(error)
            }
            Err(error) => Err(error),
        }
    };
    let done = work.await;
    this.set("_stopped", true).await?;
    let tasks = this.other("builtins:list");
    for task in tasks
        .part_of("", [this.part("_goodbyes").await?])
        .await?
        .items()
        .await?
    {
        task.call::<IgnoredAny>("cancel", ()).await?;
    }
    if is_on(this, "_is_sender").await? {
        // A question about the lock that still waits for its answer gives the lock back itself.
        let does_wait = match this.child("_confirming").await? {
            Some(question) => !is_true(&question.call("done", ()).await?),
            None => false,
        };
        if !does_wait {
            this.set("_is_sender", false).await?;
            this.call::<IgnoredAny>("_give_back", ()).await?;
        }
    }
    if let Some(threads) = this.child("_pool").await? {
        this.set("_pool", ()).await?;
        let about = json!({"wait": false});
        threads
            .call_named::<IgnoredAny>("shutdown", (), about)
            .await?;
    }
    done
}

async fn poll_forever(this: &Live<'_>, is_running: &Live<'_>) -> Step<()> {
    while is_true(&is_running.call("", ()).await?) {
        let said: i64 = this.field("_goodbyes_said").await?;
        if let Err(error) = except(this.call::<IgnoredAny>("poll", ()).await)? {
            let is_new = this.field::<i64>("_goodbyes_said").await? != said;
            let about = json!({"goodbye_since": is_new});
            this.call_named::<IgnoredAny>("_poll_failed", [error], about)
                .await?;
        }
        // Only the sleep counts: the step before it can wait for an answer for some seconds.
        this.set("_clock_seen_at", now(this).await?).await?;
        let sleep = own(this, "asyncio.sleep");
        sleep.call::<IgnoredAny>("", [this.given("tick")]).await?;
        let gap = now(this).await? - this.field::<f64>("_clock_seen_at").await?;
        if gap >= constant(this, "_RESUMED_GAP_S").await? {
            this.call::<IgnoredAny>("awake", ()).await?;
        }
    }
    Ok(())
}

/// Sends a report when its time has come.
async fn poll(this: &Live<'_>) -> Step<()> {
    let mut time = now(this).await?;
    let back = this.field::<f64>("_last_poll_at").await? - time;
    if back > 0.0 {
        // Somebody set the clock back.
        for name in ["_due_at", "_no_beat_before", "_held_off_until"] {
            this.set(name, this.field::<f64>(name).await? - back)
                .await?;
        }
    }
    this.set("_last_poll_at", time).await?;
    if time < this.field::<f64>("_due_at").await? {
        return Ok(());
    }
    let said: i64 = this.field("_goodbyes_said").await?;
    let is_new = async || Ok::<_, HermesError>(this.field::<i64>("_goodbyes_said").await? != said);
    let tasks = this.part("_goodbyes").await?;
    if tasks.length().await? > 0 {
        // The host must get the goodbye first. It has a limit, because it can hang.
        let most = json!({"timeout": own(this, "_GOODBYE_TIMEOUT_S")});
        let wait = own(this, "asyncio.wait");
        wait.call_named::<IgnoredAny>("", [tasks], most).await?;
        time = now(this).await?;
        if time < this.field::<f64>("_due_at").await? || is_new().await? {
            return Ok(());
        }
    }
    if !is_true(&this.call("_become_sender", ()).await?) {
        if !is_new().await? {
            let next = time + jittered(this).await?;
            let floor: f64 = this.field("_no_beat_before").await?;
            this.set("_due_at", next.max(floor)).await?;
        }
        return Ok(());
    }
    let again = this.child("_retry_body").await?;
    this.set("_retry_body", ()).await?;
    let is_again = again.is_some();
    let body = match again {
        Some(body) => body,
        None => this.part_of("_next_report", ["beat"]).await?,
    };
    if is_new().await? {
        return Ok(()); // the goodbye said more than this report
    }
    let args = (own(this, "post_report"), this.part("_target").await?, &body);
    let about = json!({
        "timeout": own(this, "_BEAT_TIMEOUT_S"), "opener": this.child("_opener").await?,
    });
    let outcome = this.part_of_named("_off_loop", args, about).await?;
    let about = json!({"retried": is_again, "after_goodbye": is_new().await?});
    this.call_named::<IgnoredAny>("_settle", (outcome, body), about)
        .await
        .map(drop)
}

/// The time of the next report. A goodbye can have gone out while this one waited for its answer.
async fn settle(this: &Live<'_>, is_again: bool, after_goodbye: bool) -> Step<()> {
    let time = now(this).await?;
    let outcome = this.given("outcome");
    let kind: String = outcome.field("kind").await?;
    if kind == "stored" {
        this.set("_rejections", 0).await?;
        let interval = match seconds(&outcome.field("report_interval_s").await?) {
            Some(told) => {
                let least: f64 = constant(this, "INTERVAL_MIN_S").await?;
                told.max(least).min(constant(this, "INTERVAL_MAX_S").await?)
            }
            None => constant(this, "INTERVAL_S").await?,
        };
        this.set("_interval_s", interval).await?;
    }
    let asked: Option<f64> = this.call("_wait_asked_for", [&outcome]).await?;
    let mut wait = match asked {
        Some(wait) => wait,
        None => jittered(this).await?,
    };
    if kind == "failed" && !is_again && !after_goodbye {
        wait = constant(this, RETRY).await?;
        this.set("_retry_body", this.given("body")).await?;
    }
    this.set("_receiver_holds_off", asked.is_some()).await?;
    let floor: f64 = this.field("_no_beat_before").await?;
    let next = if after_goodbye && asked.is_none() {
        floor
    } else {
        floor.max(time + wait)
    };
    this.set("_due_at", next).await?;
    let last: Option<String> = this.field("_last_kind").await?;
    this.set("_last_kind", &kind).await?;
    let answer = answer_of(&outcome).await?;
    let text = format!(
        "status report: {kind} ({answer}), next in {:.0}s",
        next - time
    );
    if last.as_ref() == Some(&kind) {
        tracing::debug!("{text}");
    } else if kind == "stored" {
        tracing::info!("{text}");
    } else {
        tracing::warn!("{text}");
    }
    Ok(())
}
