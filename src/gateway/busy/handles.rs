//! The open databases of the profiles. A database that does not open gets a new try after a time, and the time grows.

use serde_json::{Value, json};

use super::{Step, fields};
use crate::gateway::{
    commands::step::except,
    files::resolve,
    rules::{HermesError, Rule, live::Live, macros::flow, values::HermesPath},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_db_recovery:_publish_health",
        |call, state: String| async {
            let source = Live::argument(call, "source");
            let path = source.given("path");
            publish(&source, path, &state).await
        }
    ),
    flow!(
        "gateway.session_db_recovery:_registry_owned",
        |call| async { is_owned(&Live::argument(call, "handle")).await }
    ),
    flow!(
        "gateway.session_db_recovery:RecoverableHandleCache.__init__",
        |call, initial_retry_delay: f64, max_retry_delay: f64| async {
            let this = Live::argument(call, "self");
            let new = async |name: &str| own(&this, name).part_of("", ()).await;
            let handles =
                Live::optional(call, "handles").map_or_else(|| json!({}), |known| json!(known));
            this.set("handles", handles).await?;
            let lock = match Live::optional(call, "lock") {
                Some(lock) => lock,
                None => new("threading.Lock").await?,
            };
            this.set("lock", lock).await?;
            this.set("_clock", this.given("clock")).await?;
            let first = initial_retry_delay.max(0.0);
            this.set("_initial_retry_delay", first).await?;
            this.set("_max_retry_delay", max_retry_delay.max(first))
                .await?;
            this.set("_unavailable", json!({})).await?;
            this.set(
                "_registry_backed",
                this.other("builtins:set").part_of("", ()).await?,
            )
            .await?;
            this.set("_health_source", new("_HealthSource").await?)
                .await?;
            this.set("_generation", 0).await?;
            this.set("_close_rejected", Value::Null).await
        }
    ),
    flow!(
        "gateway.session_db_recovery:RecoverableHandleCache._is_stale",
        |call, path: HermesPath, generation: i64| async {
            let this = Live::argument(call, "self");
            is_old(&this, &path, &this.given("unavailable"), generation).await
        }
    ),
    flow!(
        "gateway.session_db_recovery:RecoverableHandleCache.get",
        |call| async {
            let this = Live::argument(call, "self");
            let path: HermesPath = this.function("pathlib:Path", [this.given("path")]).await?;
            let options = Options {
                raises: call.get("raise_on_error").unwrap_or_default(),
                on_recovered: Live::optional(call, "on_recovered"),
                non_cacheable: Live::optional(call, "non_cacheable"),
            };
            get(&this, &path, &this.given("opener"), options).await
        }
    ),
    flow!(
        "gateway.session_db_recovery:RecoverableHandleCache.last_error",
        |call| async {
            let this = Live::argument(call, "self");
            let path: HermesPath = this.function("pathlib:Path", [this.given("path")]).await?;
            let wanted = resolve(&path.path);
            let work = async {
                for path in paths(&this, "_unavailable").await? {
                    if resolve(&path.path) == wanted {
                        let slot = this.part_of("_unavailable.__getitem__", [path]).await?;
                        return slot.field("error").await;
                    }
                }
                Ok(String::new())
            };
            this.hold("lock", work).await
        }
    ),
    flow!(
        "gateway.session_db_recovery:RecoverableHandleCache.close_all",
        |call| async {
            let this = Live::argument(call, "self");
            let close = this.given("close");
            let work = async {
                let generation: i64 = this.field("_generation").await?;
                this.set("_generation", generation + 1).await?;
                this.set("_close_rejected", &close).await?;
                let handles = this.part_of("handles.values", ()).await?;
                let handles = this
                    .other("builtins:list")
                    .part_of("", [handles])
                    .await?
                    .items()
                    .await?;
                let mut known = paths(&this, "handles").await?;
                known.extend(paths(&this, "_unavailable").await?);
                for name in ["handles", "_registry_backed", "_unavailable"] {
                    this.call::<()>(&format!("{name}.clear"), ()).await?;
                }
                Ok((handles, known))
            };
            let (handles, known) = this.hold("lock", work).await?;
            for handle in handles {
                // One database that does not close must not keep the others open.
                except(close.call::<Value>("", [handle]).await)?.ok();
            }
            let work = async {
                let source = this.child("_health_source").await?;
                let states = own(&this, "_health_states");
                if let Some(states) = states.make("get", [source]).await? {
                    for path in known {
                        states.make("pop", (path, Value::Null)).await?;
                    }
                }
                Ok(())
            };
            own(&this, "_health_lock").hold("", work).await
        }
    ),
];

struct Options<'a> {
    raises: bool,
    on_recovered: Option<Live<'a>>,
    non_cacheable: Option<Live<'a>>,
}

/// One try to open a database.
struct Try<'a> {
    slot: Live<'a>,
    failed_before: bool,
    generation: i64,
}

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_db_recovery:{name}"))
}

/// The names in a table whose names are paths.
async fn paths(this: &Live<'_>, table: &str) -> Step<Vec<HermesPath>> {
    let table = this.part(table).await?;
    this.function("builtins:list", [table]).await
}

/// Whether the shared list of open databases still has this one.
async fn is_owned(handle: &Live<'_>) -> Step<bool> {
    let near = match handle.child("_db").await? {
        Some(near) => near,
        None => handle.clone(),
    };
    let mark: Option<Value> = near.known_field("_shared_registry_owned").await?;
    Ok(mark.is_some_and(|mark| mark == true))
}

/// Whether the cache closed, or another try took the place, while this one ran. The caller holds the lock.
async fn is_old(
    this: &Live<'_>,
    path: &HermesPath,
    slot: &Live<'_>,
    generation: i64,
) -> Step<bool> {
    if this.field::<i64>("_generation").await? != generation {
        return Ok(true);
    }
    match this.make("_unavailable.get", [path]).await? {
        Some(now) => Ok(!now.same(slot).await?),
        None => Ok(true),
    }
}

/// Writes to the status file if the databases work, without a path and without an error.
async fn publish(source: &Live<'_>, path: impl serde::Serialize, state: &str) -> Step<()> {
    let work = async {
        let states = own(source, "_health_states");
        let own_states = states.part_of("setdefault", (source, json!({}))).await?;
        own_states.put("", path, state).await?;
        let mut all: Vec<String> = Vec::new();
        for item in states.part_of("values", ()).await?.items().await? {
            let values = item.part_of("values", ()).await?;
            all.extend(
                source
                    .function::<Vec<String>>("builtins:list", [values])
                    .await?,
            );
        }
        let worst = ["retrying", "unavailable"]
            .into_iter()
            .find(|worst| all.iter().any(|state| state == worst));
        Ok(worst.unwrap_or("ok"))
    };
    let state = own(source, "_health_lock").hold("", work).await?;
    let write = source.other("gateway.status:publish_runtime_status");
    let named = json!({"session_store": {"status": state}});
    // The status is only for a look at the gateway. The databases work without it.
    except(write.call_named::<Value>("", (), named).await)?.ok();
    Ok(())
}

/// The open database, or the start of a new try. `Ok(None)` means: not now.
async fn begin<'a>(this: &Live<'a>, path: &HermesPath) -> Step<Result<Option<Live<'a>>, Try<'a>>> {
    if this.call("handles.__contains__", [path]).await? {
        let handle = this.part_of("handles.__getitem__", [path]).await?;
        let is_shared: bool = this.call("_registry_backed.__contains__", [path]).await?;
        if !is_shared || is_owned(&handle).await? {
            return Ok(Ok(Some(handle)));
        }
        // The shared list closed this one. A second writer next to it would be wrong, so it opens again.
        this.call::<()>("handles.__delitem__", [path]).await?;
        this.call::<()>("_registry_backed.discard", [path]).await?;
    }
    let new = own(this, "_Unavailable").part_of("", ()).await?;
    let slot = this.part_of("_unavailable.setdefault", (path, new)).await?;
    let (is_running, next, count): (bool, f64, i64) =
        fields(&slot, &["in_flight", "next_retry_at", "failures"]).await?;
    if is_running || this.call::<f64>("_clock", ()).await? < next {
        return Ok(Ok(None));
    }
    slot.set("in_flight", true).await?;
    let generation = this.field("_generation").await?;
    Ok(Err(Try {
        slot,
        failed_before: count > 0,
        generation,
    }))
}

async fn get<'a>(
    this: &Live<'a>,
    path: &HermesPath,
    opener: &Live<'a>,
    options: Options<'a>,
) -> Step<Option<Live<'a>>> {
    let start = match this.hold("lock", begin(this, path)).await? {
        Ok(known) => return Ok(known),
        Err(start) => start,
    };
    let source = this.part("_health_source").await?;
    if start.failed_before {
        publish(&source, path, "retrying").await?;
    }
    let handle = match except(opener.later("", ()).await)? {
        Ok(handle) => handle,
        Err(error) => return failed(this, path, &start, &options, error).await,
    };
    let work = async {
        if is_old(this, path, &start.slot, start.generation).await? {
            return Ok((true, this.child("_close_rejected").await?));
        }
        this.put("handles", path, &handle).await?;
        let is_shared = match &handle {
            Some(handle) => is_owned(handle).await?,
            None => false,
        };
        let mark = if is_shared { "add" } else { "discard" };
        this.call::<()>(&format!("_registry_backed.{mark}"), [path])
            .await?;
        this.make("_unavailable.pop", (path, Value::Null)).await?;
        Ok((false, None))
    };
    let (is_late, close) = this.hold("lock", work).await?;
    if is_late {
        if let Some(close) = close {
            except(close.call::<Value>("", [handle]).await)?.ok();
        }
        return Ok(None);
    }
    publish(&source, path, "ok").await?;
    if let Some(tell) = options.on_recovered.filter(|_| start.failed_before) {
        tell.call::<Value>("", ()).await?;
    }
    Ok(handle)
}

/// Writes down the time of the next try.
async fn failed<'a>(
    this: &Live<'a>,
    path: &HermesPath,
    start: &Try<'a>,
    options: &Options<'a>,
    error: HermesError,
) -> Step<Option<Live<'a>>> {
    let is_no_failure = match &options.non_cacheable {
        Some(check) => check.says("", [&error]).await?,
        None => false,
    };
    let work = async {
        let is_late = is_old(this, path, &start.slot, start.generation).await?;
        if is_no_failure {
            if !is_late {
                this.make("_unavailable.pop", (path, Value::Null)).await?;
            }
        } else if !is_late {
            let count: i64 = start.slot.field("failures").await?;
            start.slot.set("failures", count + 1).await?;
            let text: String = this.function("builtins:str", [&error]).await?;
            start
                .slot
                .set("error", format!("{}: {text}", error.class_name()))
                .await?;
            let limits = ["_initial_retry_delay", "_max_retry_delay"];
            let (first, most): (f64, f64) = fields(this, &limits).await?;
            let doublings = i32::try_from(count.min(30)).unwrap_or(30);
            let wait = (first * 2_f64.powi(doublings)).min(most);
            let now: f64 = this.call("_clock", ()).await?;
            start.slot.set("next_retry_at", now + wait).await?;
            start.slot.set("in_flight", false).await?;
        }
        Ok(is_late)
    };
    let is_late = this.hold("lock", work).await?;
    if is_no_failure {
        return Err(error);
    }
    if !is_late {
        publish(&this.part("_health_source").await?, path, "unavailable").await?;
    }
    if options.raises { Err(error) } else { Ok(None) }
}
