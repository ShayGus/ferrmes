//! The queue of the events for timed jobs. Each job has one batch that waits and at most one batch that runs.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Record, Tuple},
    },
    turn::tools::{CANCELLED, fields, given, inside, sleep, spawn, tell},
};

macro_rules! queue {
    ($name:literal) => {
        concat!("gateway.platforms.webhook_batch:CronEventBatcher.", $name)
    };
}

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::plain(queue!("__init__"), &[], |_| {
        fields(&[
            ("_run", given("run")),
            ("_clock", given("clock")),
            ("_pending", made("builtins:dict", &NONE)),
            ("_running", made("builtins:dict", &NONE)),
        ])
    }),
    flow!(queue!("status"), |call, key: Value| async {
        state(&Live::argument(call, "self"), &key, json!({})).await
    }),
    flow!(
        queue!("add"),
        |call, key: Value, event: Record<Name>, settings: Dictionary| async {
            add(
                &Live::argument(call, "self"),
                &key,
                &event.fields,
                &settings,
            )
            .await
        }
    )
    .alone(),
    flow!(queue!("flush"), |call, key: Value| async {
        flush(&Live::argument(call, "self"), &key).await
    })
    .alone(),
    flow!(queue!("_timer"), |call, key: Value, delay: f64| async {
        let this = Live::argument(call, "self");
        if delay > 0.0
            && let Err(error) = sleep(&this, delay).await
        {
            return if error.is(CANCELLED) {
                Ok(())
            } else {
                Err(error)
            };
        }
        settle(&this, &key, &this.given("batch")).await
    })
    .alone(),
    flow!(queue!("_settle"), |call, key: Value| async {
        let this = Live::argument(call, "self");
        settle(&this, &key, &this.given("batch")).await
    }),
    flow!(queue!("_run_then_next"), |call, key: Value| async {
        run(&Live::argument(call, "self"), &key).await
    })
    .alone(),
    flow!(queue!("flush_all"), |call| async {
        let this = Live::argument(call, "self");
        let keys = this.function::<Vec<Value>>("builtins:list", [inside(&this, "_pending")]);
        for key in keys.await? {
            let batch = this.part_of("_pending.__getitem__", [&key]).await?;
            batch.set("ready", true).await?;
            settle(&this, &key, &batch).await?;
        }
        Ok::<_, HermesError>(())
    })
    .alone(),
];

/// The names of an event: its route and the id that the service gave it.
#[derive(Deserialize, PartialEq)]
struct Name {
    route_name: String,
    delivery_id: String,
}

/// The events that wait for a job, and whether the job runs. `more` are other parts of the answer.
async fn state(this: &Live<'_>, key: &Value, more: Value) -> Done<Value> {
    let events = match this.make("_pending.get", [key]).await? {
        Some(batch) => batch.field("events").await?,
        None => Vec::<Record<Name>>::new(),
    };
    let ids: Vec<_> = events
        .iter()
        .map(|event| &event.fields.delivery_id)
        .collect();
    let is_running: bool = this.call("_running.__contains__", [key]).await?;
    let mut state = json!({"pending": ids.len(), "delivery_ids": ids, "running": is_running});
    if let (Value::Object(state), Value::Object(more)) = (&mut state, more) {
        state.extend(more);
    }
    Ok(state)
}

/// The number for a setting. `None` in the settings is the default.
async fn number(this: &Live<'_>, kind: &str, value: Option<&Value>, default: f64) -> Done<f64> {
    match value.filter(|value| !value.is_null()) {
        Some(value) => this.function(kind, [value]).await,
        None => Ok(default),
    }
}

/// Puts an event into the batch of its job. The batch starts when it is full, or when no other event comes for a while.
async fn add(this: &Live<'_>, key: &Value, event: &Name, settings: &Dictionary) -> Done<Value> {
    const NAMES: [&str; 3] = ["max_events", "window_seconds", "max_wait_seconds"];
    const DEFAULTS: [f64; 3] = [20.0, 30.0, 300.0];
    let batch = if let Some(batch) = this.make("_pending.get", [key]).await? {
        batch
    } else {
        let now: Value = this.call("_clock", ()).await?;
        let new = this.other("gateway.platforms.webhook_batch:_Batch");
        let new = new.part_of_named("", (), json!({"first_at": now})).await?;
        this.put("_pending", key, &new).await?;
        new
    };
    let events: Vec<Record<Name>> = batch.field("events").await?;
    if events.iter().any(|held| held.fields == *event) {
        return state(this, key, json!({"queued": false})).await;
    }
    let [most, window, longest] = NAMES.map(|name| settings.named(name));
    let most = number(this, "builtins:int", most, DEFAULTS[0]).await?;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Hermes made an `int` of it, and a number below zero is 0 here"
    )]
    let most = most as usize;
    if events.len() >= most {
        // The batch is full and waits for the one that runs. It does not grow without a limit.
        return state(this, key, json!({"queued": false, "full": true})).await;
    }
    tell(&batch, "events.append", [this.given("event")]).await?;
    if events.len() + 1 >= most {
        settle(this, key, &batch).await?;
    } else {
        let window = number(this, "builtins:float", window, DEFAULTS[1]).await?;
        let longest = number(this, "builtins:float", longest, DEFAULTS[2]).await?;
        let (first, now): (f64, f64) = (
            batch.field("first_at").await?,
            this.call("_clock", ()).await?,
        );
        let delay = window.min((first + longest - now).max(0.0));
        if let Some(timer) = batch.child("timer").await? {
            stop(&timer).await?;
        }
        if !batch.field::<bool>("ready").await? {
            let timer = spawn(this, "_timer", (key, &batch, delay)).await?;
            batch.set("timer", &timer).await?;
        }
    }
    state(this, key, json!({"queued": true})).await
}

/// Cancels a task that still runs.
async fn stop(task: &Live<'_>) -> Done<()> {
    if !task.says("done", ()).await? {
        tell(task, "cancel", ()).await?;
    }
    Ok(())
}

/// Starts the batch now, or as soon as the one that runs ends.
async fn flush(this: &Live<'_>, key: &Value) -> Done<Value> {
    let Some(batch) = this.make("_pending.get", [key]).await? else {
        return state(this, key, json!({"flushed": 0, "started": false})).await;
    };
    let count = batch.field::<Vec<Record<Name>>>("events").await?.len();
    settle(this, key, &batch).await?;
    let still_waits = is_waiting(this, key, &batch).await?;
    state(
        this,
        key,
        json!({"flushed": count, "started": !still_waits}),
    )
    .await
}

/// Whether this batch is the one that waits for the job.
async fn is_waiting(this: &Live<'_>, key: &Value, batch: &Live<'_>) -> Done<bool> {
    match this.make("_pending.get", [key]).await? {
        Some(waiting) => waiting.same(batch).await,
        None => Ok(false),
    }
}

/// Starts a batch. A timer that holds a batch that runs already must not start the next one.
async fn settle(this: &Live<'_>, key: &Value, batch: &Live<'_>) -> Done<()> {
    if !is_waiting(this, key, batch).await? {
        return Ok(());
    }
    if let Some(timer) = batch.child("timer").await? {
        let own = this.other("asyncio:current_task").later("", ()).await?;
        let is_own = match own {
            Some(own) => own.same(&timer).await?,
            None => false,
        };
        if !is_own {
            stop(&timer).await?;
        }
    }
    batch.set("timer", Value::Null).await?;
    if this.call("_running.__contains__", [key]).await? {
        return batch.set("ready", true).await; // more events can still join it
    }
    tell(this, "_pending.__delitem__", [key]).await?;
    let (profile, job) = names(key)?;
    let events: Vec<Record<Name>> = batch.field("events").await?;
    let ids: Vec<_> = events
        .iter()
        .map(|event| &*event.fields.delivery_id)
        .collect();
    tracing::info!(
        "[webhook] batch start job={job} profile={} events={} deliveries={}",
        if profile.is_empty() {
            "default"
        } else {
            &profile
        },
        ids.len(),
        ids.join(",")
    );
    let task = spawn(this, "_run_then_next", (key, inside(batch, "events"))).await?;
    this.put("_running", key, &task).await
}

/// The profile and the job of a batch.
fn names(key: &Value) -> Done<(String, String)> {
    let names: Result<Tuple<(String, String)>, _> = serde_json::from_value(key.clone());
    names
        .map(|names| names.items)
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))
}

/// Runs a batch, and then the next one if it is due.
async fn run(this: &Live<'_>, key: &Value) -> Done<()> {
    let done = this.call::<()>("_run", (key, given("events"))).await;
    let done = except(done).map(|done| {
        if let Err(error) = done {
            let names = names(key).unwrap_or_default();
            let (job, profile) = (names.1, names.0);
            tracing::error!("[webhook] batched run failed job={job} profile={profile}: {error}");
        }
    });
    tell(this, "_running.pop", (key, Value::Null)).await?;
    if let Some(next) = this.make("_pending.get", [key]).await?
        && next
            .field::<Value>("ready")
            .await
            .map(|ready| is_true(&ready))?
    {
        settle(this, key, &next).await?;
    }
    done
}
