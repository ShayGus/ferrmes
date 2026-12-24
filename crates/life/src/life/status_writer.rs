//! The thread that writes the file `gateway_state.json`. It has only the newest state: while the disk is slow, a new
//! state takes the place of the one that waits. So nobody waits for the disk, except those who ask for it.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use crate::{
    access::settings::as_float,
    commands::step::Step,
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Tuple},
    },
};

const WRITER: &str = "gateway.status:_runtime_status_writer";
const LOCK: &str = "gateway.status:_runtime_status_state_lock";
const CLOCK: &str = "gateway.status:time.monotonic";
const KNOWN: &str = "gateway.status:_gateway_running_pid_cache";
const KNOWN_LOCK: &str = "gateway.status:_gateway_running_pid_cache_lock";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status:_RuntimeStatusWriter.__init__",
        |call| async {
            let this = Live::argument(call, "self");
            this.set("_write_fn", this.given("write_fn")).await?;
            let lock = this.other("gateway.status:threading.Condition");
            this.set("_condition", lock.part_of("", ()).await?).await?;
            for name in ["_pending", "_last_error", "_thread"] {
                this.set(name, ()).await?;
            }
            for name in ["_writing", "_submitted", "_completed", "_successful"] {
                this.set(&format!("{name}_generation"), 0).await?;
            }
            this.set("_failure_logged", false).await
        }
    ),
    flow!("gateway.status:_RuntimeStatusWriter.submit", |call| async {
        let this = Live::argument(call, "self");
        this.hold("_condition", submit(&this)).await
    }),
    flow!(
        "gateway.status:_RuntimeStatusWriter.wait",
        |call, generation: i64, timeout: Value| async {
            let this = Live::argument(call, "self");
            this.hold("_condition", wait(&this, generation, as_float(&timeout)))
                .await
        }
    ),
    flow!(
        "gateway.status:_RuntimeStatusWriter.flush",
        |call, timeout: Value| async {
            let this = Live::argument(call, "self");
            let last = this.field::<i64>("_submitted_generation");
            let last = this.hold("_condition", async { last.await }).await?;
            if last == 0 {
                return Ok(json!(true));
            }
            this.call_named("wait", [last], json!({"timeout": timeout}))
                .await
        }
    ),
    flow!(
        "gateway.status:_RuntimeStatusWriter.settled",
        |call, generation: i64| async {
            let this = Live::argument(call, "self");
            let settled = async {
                if this.field::<i64>("_successful_generation").await? >= generation {
                    return Ok(Some(true));
                }
                let is_over = this.field::<i64>("_completed_generation").await? >= generation
                    && this.field::<i64>("_writing_generation").await? == 0
                    && this.child("_pending").await?.is_none();
                Ok(is_over.then_some(false))
            };
            this.hold("_condition", settled).await
        }
    ),
    flow!("gateway.status:_RuntimeStatusWriter._run", |call| async {
        write_forever(&Live::argument(call, "self")).await
    }),
    flow!("gateway.status:_get_runtime_status_writer", |call| async {
        let near = Live::name(call, LOCK);
        let writer = async {
            if let Some(writer) = near.other(WRITER).child("").await? {
                return Ok(writer);
            }
            let class = near.other("gateway.status:_RuntimeStatusWriter");
            let writer = class.part_of("", ()).await?;
            let names = near.other("gateway.status:__dict__");
            names.put("", "_runtime_status_writer", &writer).await?;
            Ok(writer)
        };
        near.hold("", writer).await
    }),
    flow!(
        "gateway.status:flush_runtime_status",
        |call, timeout: Value| async {
            match Live::name(call, WRITER).child("").await? {
                Some(writer) => {
                    writer
                        .call_named("flush", (), json!({"timeout": timeout}))
                        .await
                }
                None => Ok(json!(true)),
            }
        }
    ),
    flow!(
        "gateway.status:flush_runtime_status_async",
        |call, timeout: Value| async {
            let Some(writer) = Live::name(call, WRITER).child("").await? else {
                return Ok(json!(true));
            };
            let most = as_float(&timeout).unwrap_or_default().max(0.0);
            let aside = writer.other("gateway.status:asyncio.to_thread");
            let flush = writer.part("flush").await?;
            aside
                .call_named("", [flush], json!({"timeout": most}))
                .await
        }
    ),
    flow!(
        "gateway.status:get_running_pid_cached",
        |call, cleanup_stale: Value, ttl_seconds: Value| async {
            let near = Live::name(call, "gateway.status:get_running_pid");
            running(
                &near,
                &cleanup_stale,
                as_float(&ttl_seconds).unwrap_or_default(),
            )
            .await
        }
    ),
];

async fn submit(this: &Live<'_>) -> Step<i64> {
    let number = this.field::<i64>("_submitted_generation").await? + 1;
    this.set("_submitted_generation", number).await?;
    let copy = this.other("gateway.status:copy.deepcopy");
    let copy = copy.part_of("", [this.given("payload")]).await?;
    let items = (number, this.given("path"), copy);
    this.set("_pending", Tuple { items }).await?;
    let does_run = match this.child("_thread").await? {
        Some(thread) => is_true(&thread.call("is_alive", ()).await?),
        None => false,
    };
    if !does_run {
        let class = this.other("gateway.status:threading.Thread");
        let about = json!({
            "target": this.part("_run").await?, "daemon": true, "name": "gateway-runtime-status-writer",
        });
        let thread = class.part_of_named("", (), about).await?;
        this.set("_thread", &thread).await?;
        thread.call::<IgnoredAny>("start", ()).await?;
    }
    this.call::<IgnoredAny>("_condition.notify_all", ()).await?;
    Ok(number)
}

/// Waits until this state or a newer one is on the disk. Without a limit of time, an error of the disk goes on.
async fn wait(this: &Live<'_>, number: i64, most: Option<f64>) -> Step<bool> {
    let clock = this.other(CLOCK);
    let end = match most {
        Some(most) => Some(clock.call::<f64>("", ()).await? + most.max(0.0)),
        None => None,
    };
    let is_saved = loop {
        if let Some(is_saved) = this.call::<Option<bool>>("settled", [number]).await? {
            break is_saved;
        }
        let mut about = json!({});
        if let Some(end) = end {
            let rest = end - clock.call::<f64>("", ()).await?;
            if rest <= 0.0 {
                return Ok(false);
            }
            about["timeout"] = rest.into();
        }
        this.call_named::<IgnoredAny>("_condition.wait", (), about)
            .await?;
    };
    if !is_saved
        && most.is_none()
        && let Some(error) = this.child("_last_error").await?
    {
        return Err(HermesError::made("builtins:Exception", &error));
    }
    Ok(is_saved)
}

async fn write_forever(this: &Live<'_>) -> Step<()> {
    loop {
        write_next(this).await?;
    }
}

/// Waits for a state and writes it.
async fn write_next(this: &Live<'_>) -> Step<()> {
    let take = async {
        let state = loop {
            if let Some(state) = this.child("_pending").await? {
                break state;
            }
            this.call::<IgnoredAny>("_condition.wait", ()).await?;
        };
        this.set("_pending", ()).await?;
        let number: i64 = state.value(0).await?;
        this.set("_writing_generation", number).await?;
        Ok((number, state))
    };
    let (number, state) = this.hold("_condition", take).await?;
    let done = save(this, &state).await;
    let note = async {
        this.set("_writing_generation", 0).await?;
        let last: i64 = this.field("_completed_generation").await?;
        this.set("_completed_generation", last.max(number)).await?;
        if let Err(error) = &done {
            this.set("_last_error", error).await?;
        } else {
            let last: i64 = this.field("_successful_generation").await?;
            this.set("_successful_generation", last.max(number)).await?;
            this.set("_last_error", ()).await?;
        }
        this.call::<IgnoredAny>("_condition.notify_all", ())
            .await
            .map(drop)
    };
    this.hold("_condition", note).await?;
    let has_failed = is_true(&this.field("_failure_logged").await?);
    match done {
        Ok(()) if has_failed => {
            tracing::info!("Gateway runtime-status persistence recovered");
            this.set("_failure_logged", false).await
        }
        Ok(()) => Ok(()),
        Err(error) if has_failed => {
            tracing::debug!("Failed to persist gateway runtime status: {}", error.text());
            Ok(())
        }
        Err(error) => {
            let text = error.text();
            tracing::warn!(
                "Failed to persist gateway runtime status; later updates will retry: {text}"
            );
            this.set("_failure_logged", true).await
        }
    }
}

/// Other programs write this file too, so the new state goes over the state that is on the disk now.
async fn save(this: &Live<'_>, state: &Live<'_>) -> Step<()> {
    let (path, new) = (state.item(1).await?, state.item(2).await?);
    let merge = this.other("gateway.status:_merge_over_on_disk");
    let write = match this.child("_write_fn").await? {
        Some(write) => write,
        None => this.other("gateway.status:_write_json_file"),
    };
    let whole = merge.part_of("", (&path, new)).await?;
    write.call::<IgnoredAny>("", (path, whole)).await.map(drop)
}

/// The number of the gateway that runs. The answer stays valid for a moment while its files do not change, because a
/// client asks for it again and again.
async fn running(find: &Live<'_>, does_clean: &Value, most: f64) -> Step<Value> {
    let ask = async || {
        let about = json!({"cleanup_stale": does_clean});
        find.call_named::<Value>("", [find.given("pid_path")], about)
            .await
    };
    if most <= 0.0 {
        return ask().await;
    }
    let given: Option<HermesPath> = find.given("pid_path").field("").await?;
    let is_own = given.is_none();
    let path = match given {
        Some(path) => path,
        None => find.function("gateway.status:_get_pid_path", ()).await?,
    };
    let lock = "gateway.status:_get_gateway_lock_path";
    let mut files = vec![path.clone(), find.function(lock, [&path]).await?];
    if is_own {
        files.push(
            find.function("gateway.status:_get_runtime_status_path", ())
                .await?,
        );
    }
    let look = async || {
        let mut items = Vec::new();
        for file in &files {
            let look = "gateway.status:_file_cache_signature";
            items.push(find.function::<Value>(look, [file]).await?);
        }
        Ok::<_, HermesError>(json!(Tuple { items }))
    };
    let seen = look().await?;
    let key = Tuple {
        items: (path.path.display().to_string(), is_true(does_clean), is_own),
    };
    let (known, clock) = (find.other(KNOWN), find.other(CLOCK));
    let now: f64 = clock.call("", ()).await?;
    let old = async {
        let Some(old) = known.make("get", [&key]).await? else {
            return Ok(None);
        };
        let is_new = now - old.value::<f64>(0).await? <= most;
        Ok(if is_new && old.value::<Value>(1).await? == seen {
            Some(old.value(2).await?)
        } else {
            None
        })
    };
    let guard = find.other(KNOWN_LOCK);
    if let Some(pid) = guard.hold("", old).await? {
        return Ok(pid);
    }
    let pid = ask().await?;
    let seen = look().await?;
    let note = async {
        let items = (clock.call::<f64>("", ()).await?, seen, &pid);
        known.put("", &key, Tuple { items }).await
    };
    guard.hold("", note).await?;
    Ok(pid)
}
