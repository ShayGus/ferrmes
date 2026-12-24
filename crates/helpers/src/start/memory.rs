//! Gives memory that nobody uses back to the computer. It is `hermes_cli.mem_trim`.
//!
//! No crate calls `malloc_trim` of the C library, and `unsafe` is forbidden here. So the call itself stays a name of
//! Python.

use std::fs;

use serde_json::{Map, Value, json};

use super::{is_exception, section};
use crate::{
    python::{number, strip, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
    },
    step::Step,
};
use ferrmes_commands::commands::loose::split_lines;

macro_rules! trim {
    ($name:literal) => {
        concat!("hermes_cli.mem_trim:", $name)
    };
}

const HERE: &str = trim!("__dict__");
const LOG: &str = trim!("logger");

pub(super) const RULES: &[Rule] = &[
    flow!(trim!("_config_settings"), |call| async {
        let wishes = Wishes::read(&Live::name(call, HERE)).await?;
        Ok::<_, HermesError>(json!({"$tuple": [
            wishes.is_on, wishes.pause, wishes.each, wishes.least,
        ]}))
    })
    .alone(),
    plain!(trim!("_cooldown_seconds"), &[], |call, value: Value| {
        seconds(&value)
    })
    .alone(),
    flow!(trim!("_read_proc_status"), |call| async {
        let platform: String = Live::name(call, "sys:platform").field("").await?;
        let status = (platform == "linux").then(|| fs::read_to_string("/proc/self/status").ok());
        Ok::<_, HermesError>(status.flatten())
    })
    .alone(),
    flow!(
        trim!("collect_memory_snapshot"),
        |call, history_bytes: Value| async move {
            let mut now = snapshot(&Live::name(call, HERE)).await?;
            if whole_number(&history_bytes).is_some_and(|bytes| bytes >= 0)
                && (history_bytes.is_i64() || history_bytes.is_u64() || history_bytes.is_boolean())
            {
                now.insert("history_bytes".to_owned(), history_bytes);
            }
            Ok::<_, HermesError>(now)
        }
    )
    .alone(),
    flow!(trim!("_probe_glibc_malloc_trim"), |call| async {
        probe(&Live::name(call, HERE)).await
    }),
    flow!(
        trim!("trim_memory"),
        |call, force: bool, reason: String, cooldown_seconds: Value, collect: bool| async move {
            let ask = Ask {
                force,
                reason: &reason,
                cooldown_seconds,
                collect,
            };
            trim(&Live::name(call, HERE), ask).await
        }
    )
    .alone(),
    flow!(
        trim!("freeze_boot_heap"),
        |call, reason: String| async move {
            let near = Live::name(call, HERE);
            if !Wishes::read(&near).await?.is_on {
                return Ok(0);
            }
            let started = clock(&near).await?;
            near.other("gc:collect").call::<Value>("", ()).await?;
            near.other("gc:freeze").call::<Value>("", ()).await?;
            let frozen: i64 = near.other("gc:get_freeze_count").call("", ()).await?;
            let text = "boot heap frozen: reason=%s objects=%d duration_ms=%.1f";
            let took = (clock(&near).await? - started) * 1000.0;
            near.other(LOG)
                .call::<Value>("info", (text, reason, frozen, took))
                .await?;
            Ok::<_, HermesError>(frozen)
        }
    )
    .alone(),
    flow!(trim!("note_agent_closed"), |call| async {
        Live::name(call, HERE)
            .put("", "_agent_closed_since_idle_collect", true)
            .await
    }),
    flow!(
        trim!("trim_memory_when_idle"),
        |call, reason: String| async move { when_idle(&Live::name(call, HERE), &reason).await }
    )
    .alone(),
];

/// What the settings say about it: `context.memory_trim`.
struct Wishes {
    is_on: bool,
    pause: f64,
    /// Each how many calls the log has a line.
    each: i64,
    /// How many MB a call has to win for a line in the log.
    least: f64,
}

impl Wishes {
    async fn read(near: &Live<'_>) -> Step<Self> {
        let wishes = match section(near, "context").await {
            Err(error) if is_exception(near, &error).await? => Value::Null,
            context => context?.map_or(Value::Null, |context| context.value("memory_trim")),
        };
        let wishes = ferrmes_access::access::dictionary::Dictionary::or_empty(Some(&wishes));
        let each = wishes.value("log_every_n");
        let least = wishes.value("info_log_min_delta_mb");
        Ok(Self {
            is_on: wishes.value("enabled").as_bool().unwrap_or(true),
            pause: seconds(&wishes.value("cooldown_seconds")),
            each: whole_number(&each)
                .filter(|_| !each.is_boolean())
                .unwrap_or(1)
                .max(1),
            least: at_least_zero(&least).unwrap_or(0.0),
        })
    }
}

/// The number of a setting. It is `hermes_cli.mem_trim:_coerce` of Hermes.
fn at_least_zero(value: &Value) -> Option<f64> {
    let number = number(value).filter(|_| !value.is_boolean())?;
    // `max(0.0, nan)` of Python is `0.0`.
    Some(if number > 0.0 { number } else { 0.0 })
}

fn seconds(value: &Value) -> f64 {
    at_least_zero(value).unwrap_or(60.0)
}

async fn clock(near: &Live<'_>) -> Step<f64> {
    near.other("time:perf_counter").call("", ()).await
}

async fn snapshot(near: &Live<'_>) -> Step<Map<String, Value>> {
    let threads: i64 = near.other("threading:active_count").call("", ()).await?;
    let status: Option<String> = near.other(trim!("_read_proc_status")).call("", ()).await?;
    let mut now = Map::new();
    now.insert("rss_kib".to_owned(), Value::Null);
    now.insert("rss_anon_kib".to_owned(), Value::Null);
    now.insert("thread_count".to_owned(), threads.into());
    for line in split_lines(status.as_deref().unwrap_or_default()) {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let name = match key {
            "VmRSS" => "rss_kib",
            "RssAnon" => "rss_anon_kib",
            _ => continue,
        };
        let size = strip(value).split_whitespace().next();
        if let Some(size) = size.and_then(|size| size.parse::<u64>().ok()) {
            now.insert(name.to_owned(), size.into());
        }
    }
    Ok(now)
}

/// The function of the C library that gives memory back. `None` on a computer without it.
async fn probe<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    if !near.other(trim!("_probe_done")).field::<bool>("").await? {
        near.put("", "_probe_done", true).await?;
        let platform: String = near.other("sys:platform").field("").await?;
        if platform != "linux" {
            return Ok(None);
        }
        match load(near).await {
            Err(error) if is_exception(near, &error).await? => {
                let args = ("malloc_trim unavailable: %s", error);
                near.other(LOG).call::<Value>("debug", args).await?;
            }
            Ok(None) => return Ok(None),
            Ok(Some(trim)) => near.put("", "_malloc_trim", trim).await?,
            Err(error) => return Err(error),
        }
    }
    near.make("get", ["_malloc_trim"]).await
}

async fn load<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    let version = near.other("platform:libc_ver").part_of("", ()).await?;
    if version.value::<String>(0).await?.to_lowercase() != "glibc" {
        return Ok(None);
    }
    let library = near.other("ctypes:CDLL").part_of("", [Value::Null]).await?;
    let trim = library.part("malloc_trim").await?;
    trim.set("argtypes", [near.other("ctypes:c_size_t")])
        .await?;
    trim.set("restype", near.other("ctypes:c_int")).await?;
    Ok(Some(trim))
}

struct Ask<'t> {
    force: bool,
    reason: &'t str,
    cooldown_seconds: Value,
    collect: bool,
}

async fn trim(near: &Live<'_>, ask: Ask<'_>) -> Step<bool> {
    let wishes = Wishes::read(near).await?;
    if !wishes.is_on {
        return Ok(false);
    }
    let work = async {
        let trim = probe(near).await?;
        let now: f64 = near.other("time:monotonic").call("", ()).await?;
        let pause = match &ask.cooldown_seconds {
            Value::Null => wishes.pause,
            given => seconds(given),
        };
        let mut last: f64 = near.other(trim!("_last_trim_monotonic")).field("").await?;
        if !ask.collect {
            let other: f64 = near
                .other(trim!("_last_alloc_trim_monotonic"))
                .field("")
                .await?;
            last = last.max(other);
        }
        if last != 0.0 && now - last < if ask.force { 5.0 } else { pause } {
            return Ok(false);
        }
        near.put("", "_last_alloc_trim_monotonic", now).await?;
        if ask.collect {
            near.put("", "_last_trim_monotonic", now).await?;
        }
        match give_back(near, &ask, &wishes, trim).await {
            Err(error) if is_exception(near, &error).await? => {
                let text = "memory trim failed after %s: %s: %s";
                let args = (text, or_cleanup(ask.reason), error.class_name(), &error);
                near.other(LOG).call::<Value>("warning", args).await?;
                Ok(false)
            }
            done => done,
        }
    };
    near.other(trim!("_trim_lock")).hold("", work).await
}

fn or_cleanup(reason: &str) -> &str {
    if reason.is_empty() { "cleanup" } else { reason }
}

async fn give_back(
    near: &Live<'_>,
    ask: &Ask<'_>,
    wishes: &Wishes,
    trim: Option<Live<'_>>,
) -> Step<bool> {
    let measure = near.other(trim!("collect_memory_snapshot"));
    let before: Map<String, Value> = measure.call("", ()).await?;
    let started = clock(near).await?;
    if ask.collect {
        near.other("gc:collect").call::<Value>("", ()).await?;
    }
    let result: Value = match trim {
        Some(trim) => trim.call("", [0]).await?,
        None => 0.into(),
    };
    let after: Map<String, Value> = measure.call("", ()).await?;
    let took = (clock(near).await? - started) * 1000.0;
    let count: i64 = near.other(trim!("_trim_call_count")).field("").await?;
    let count = count + 1;
    near.put("", "_trim_call_count", count).await?;
    let is_released = crate::python::is_true(&result);
    if is_released && is_worth_a_line(ask.force, wishes, count, &before, &after) {
        let text = "memory trim: reason=%s malloc_trim=%s collected=%s rss_kib=%s->%s rss_anon_kib=%s->%s threads=%s duration_ms=%.1f";
        let args = json!([
            text,
            or_cleanup(ask.reason),
            result,
            ask.collect,
            before.get("rss_kib"),
            after.get("rss_kib"),
            before.get("rss_anon_kib"),
            after.get("rss_anon_kib"),
            after.get("thread_count"),
            took,
        ]);
        near.other(LOG).call::<Value>("info", args).await?;
    }
    Ok(is_released)
}

/// It is `hermes_cli.mem_trim:_should_log_trim` of Hermes.
fn is_worth_a_line(
    force: bool,
    wishes: &Wishes,
    count: i64,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> bool {
    if force {
        return true;
    }
    if count % wishes.each != 0 {
        return false;
    }
    let size = |snapshot: &Map<String, Value>| snapshot.get("rss_kib").and_then(Value::as_f64);
    let sizes = size(before).zip(size(after));
    sizes.is_none_or(|(before, after)| (after - before).abs() >= wishes.least * 1024.0)
}

async fn when_idle(near: &Live<'_>, reason: &str) -> Step<bool> {
    let ask = |force, reason| Ask {
        force,
        reason,
        cooldown_seconds: Value::Null,
        collect: false,
    };
    let quiet = near
        .other("agent.review_idle_queue:QUEUE")
        .part_of("quiet_period", ())
        .await?;
    let (quiet_for, since): (f64, Value) = (quiet.value(0).await?, quiet.value(1).await?);
    let work = async {
        let least: f64 = near
            .other(trim!("IDLE_COLLECT_AFTER_SECONDS"))
            .field("")
            .await?;
        if since.is_null() || quiet_for < least {
            return Ok(false);
        }
        let last: Value = near.call("get", ["_idle_collected_for"]).await?;
        let closed: bool = near
            .call("get", ["_agent_closed_since_idle_collect"])
            .await?;
        let is_due = last != since || closed;
        if is_due {
            near.put("", "_idle_collected_for", &since).await?;
            near.put("", "_agent_closed_since_idle_collect", false)
                .await?;
        }
        Ok(is_due)
    };
    let is_due = near
        .other(trim!("_idle_collect_lock"))
        .hold("", work)
        .await?;
    if !is_due || !Wishes::read(near).await?.is_on {
        return trim(near, ask(false, reason)).await;
    }
    let started = clock(near).await?;
    let freed: i64 = near.other("gc:collect").call("", ()).await?;
    let text = "idle full collection: reason=%s quiet_s=%d unreachable=%d duration_ms=%.1f";
    let took = (clock(near).await? - started) * 1000.0;
    let args = (text, reason, quiet_for, freed, took);
    near.other(LOG).call::<Value>("info", args).await?;
    trim(near, ask(true, &format!("{reason} after idle collection"))).await
}
