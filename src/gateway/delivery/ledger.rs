//! The list of the answers that a chat did not get yet. It is all of `gateway/delivery_ledger.py` of Hermes, with
//! `failures.rs`.
//!
//! An answer is in the list before the gateway sends it. When the gateway stops in the middle, or when the app refuses
//! the message, Hermes sends it again later. The list is in the database of the home that the gateway started with.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    Result,
    failures::{MOST_TRIES, Waits, next_try, waits_for_connection},
    python_text::strip,
    values::{Text, is_true},
};
use crate::gateway::{
    python::{json_dumps, parse},
    rules::{
        Call, HermesError, Rule,
        live::{Live, Scope},
        values::{Dict, Record, Set, Tuple},
    },
};

/// An answer that is older than a day does not go out any more.
const OLDEST: f64 = 24.0 * 60.0 * 60.0;
const BACKOFF: &str = ":_RETRY_BACKOFF_SECONDS";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.delivery_ledger:_scope", &[], |call| async {
        // Each profile of the gateway uses the same list, so it is in the home of the program and not in the home of
        // the profile.
        let home = Live::name(call, "gateway.delivery_ledger:get_process_hermes_home");
        let home = home.make("", json!([])).await?;
        let scope = Live::name(call, "persistence_assembly:profile_scope");
        scope.make_named("", json!([]), json!({"home": home})).await
    }),
    flow!("gateway.delivery_ledger:_store", &[], |call| async {
        let scope = Live::name(call, "gateway.delivery_ledger:_scope");
        let scope = scope.make("", json!([])).await?;
        let open = Live::name(call, "persistence_assembly:open_persistence");
        open.make("", json!([scope])).await
    }),
    flow!(
        "gateway.delivery_ledger:_start_time",
        &[],
        |call, pid: i64| async { Ok(start_time(call, pid).await) }
    ),
    flow!("gateway.delivery_ledger:_owner_stamp", &[], |call| async {
        let pid: i64 = Live::name(call, "os:getpid").call("", json!([])).await?;
        let started = Live::name(call, "gateway.delivery_ledger:_start_time");
        let started: Option<Value> = started.call("", json!([pid])).await?;
        Ok(Tuple {
            items: (pid, started),
        })
    }),
    flow!(
        "gateway.delivery_ledger:_owner_alive",
        &[],
        |call, pid: Value, started_at: Value| is_running(call, &pid, &started_at)
    ),
    plain!(
        "gateway.delivery_ledger:compute_obligation_id",
        &[],
        |_call, session_key: Text, message_ref: Text, content: String| {
            id(&session_key.0, &message_ref.0, &content)
        }
    ),
    flow!(
        "gateway.delivery_ledger:record_obligation",
        &[],
        |call,
         obligation_id: Value,
         session_key: Value,
         platform: Value,
         chat_id: Value,
         thread_id: Value,
         content: Value,
         adapter_profile: Value,
         routing_metadata: Option<Dict>| async {
            let owner = Owner::this(call).await?;
            let address = address(&routing_metadata.unwrap_or_default().0);
            let address = json_dumps(&address).unwrap_or_default();
            let answer = json!({
                "obligation_id": obligation_id,
                "session_key": session_key,
                "platform": platform,
                "chat_id": chat_id,
                "thread_id": thread_id,
                "content": content,
                "adapter_profile": adapter_profile,
                "owner": owner.record(),
                "routing_metadata": address,
            });
            in_list::<Value>(call, "record_delivery_obligation", json!([]), answer).await
        }
    ),
    flow!(
        "gateway.delivery_ledger:record_crash_left_reply",
        &[],
        |call,
         obligation_id: Value,
         session_key: Value,
         platform: Value,
         chat_id: Value,
         thread_id: Value,
         content: Value,
         since: Value,
         adapter_profile: Value| async {
            let answer = json!({
                "obligation_id": obligation_id,
                "session_key": session_key,
                "platform": platform,
                "chat_id": chat_id,
                "thread_id": thread_id,
                "content": content,
                "since": since,
                "adapter_profile": adapter_profile,
            });
            in_list::<Value>(call, "record_crash_left_reply", json!([]), answer).await
        }
    ),
    flow!(
        "gateway.delivery_ledger:mark_attempting",
        &[],
        |call, obligation_id: Value| {
            let answer = json!({"obligation_id": obligation_id});
            in_list::<Value>(call, "mark_obligation_attempting", json!([]), answer)
        }
    ),
    flow!(
        "gateway.delivery_ledger:mark_delivered",
        &[],
        |call, obligation_id: Value| {
            let answer = json!({"obligation_id": obligation_id});
            in_list::<Value>(call, "mark_obligation_delivered", json!([]), answer)
        }
    ),
    flow!(
        "gateway.delivery_ledger:mark_failed",
        &[],
        |call, obligation_id: Value, error: Value| {
            let answer = json!({"obligation_id": obligation_id, "error": error});
            in_list::<Value>(call, "mark_obligation_failed", json!([]), answer)
        }
    ),
    flow!(
        "gateway.delivery_ledger:release_runtime_claim",
        &[],
        |call, obligation_id: Value, error: Value| async {
            let owner = Owner::this(call).await?;
            if owner.started_at.is_null() {
                return Ok(false);
            }
            let answer = json!({
                "obligation_id": obligation_id,
                "error": error,
                "owner": owner.record(),
            });
            in_list(call, "release_runtime_obligation_claim", json!([]), answer).await
        }
    ),
    plain!(
        "gateway.delivery_ledger:_routing_snapshot",
        &[],
        |_call, metadata: Option<Dict>| address(&metadata.unwrap_or_default().0)
    ),
    plain!(
        "gateway.delivery_ledger:_decode_routing_snapshot",
        &[],
        |_call, raw: Option<String>| saved_address(raw.as_deref())
    ),
    plain!(
        "gateway.delivery_ledger:_claimed_dict",
        &[],
        |_call, row: Record<Owed>| row.fields.for_python()
    ),
    flow!(
        "gateway.delivery_ledger:sweep_recoverable",
        &[],
        |call,
         now: Option<f64>,
         deliverable_platforms: Option<Set<Value>>,
         deliverable_targets: Option<Set<Value>>| async {
            let now = now_or(call, now).await?;
            let owner = Owner::this(call).await?;
            let frozen = |set: Option<Set<Value>>| {
                set.map(|set| Set {
                    is_frozen: true,
                    ..set
                })
            };
            let (platforms, targets) = (frozen(deliverable_platforms), frozen(deliverable_targets));
            let list = List::open(call).await?;
            let taken = async {
                let owners: Set<Record<Owner>> = list
                    .answers
                    .call("list_obligation_owners", json!([]))
                    .await?;
                let mut dead = Vec::new();
                for owner in owners.items {
                    let is_alive = Live::name(call, "gateway.delivery_ledger:_owner_alive");
                    let args = json!([owner.fields.pid, owner.fields.started_at]);
                    if !is_true(&is_alive.call("", args).await?) {
                        dead.push(owner);
                    }
                }
                let dead = Set {
                    items: dead,
                    is_frozen: true,
                };
                let which = json!({
                    "now": now,
                    "deliverable_platforms": platforms,
                    "deliverable_targets": targets,
                    "owner": owner.record(),
                    "dead_owners": dead,
                });
                take(
                    &list.answers,
                    "sweep_recoverable_obligations",
                    json!([]),
                    which,
                )
                .await
            };
            let taken = taken.await;
            list.close(taken).await
        }
    ),
    flow!(
        "gateway.delivery_ledger:sweep_failed_for_runtime",
        &[BACKOFF],
        |call, platform: Value, now: Option<f64>, profile: Value, relay_reconnected: bool| async {
            let waits: Waits = call.need(BACKOFF).ok_or_else(no_waits)?;
            let now = now_or(call, now).await?;
            let owner = Owner::this(call).await?;
            // Another program can have the same number later, so the number alone does not show who owns an answer.
            if owner.started_at.is_null() {
                return Ok(Vec::new());
            }
            let list = List::open(call).await?;
            let taken = async {
                let which = json!({"profile": profile, "owner": owner.record()});
                let failed: Tuple<Vec<Record<Failed>>> = list
                    .answers
                    .call_named("list_runtime_retry_candidates", json!([platform]), which)
                    .await?;
                let failed = failed.items.into_iter().map(|answer| answer.fields);
                let due: Vec<_> = failed
                    .filter_map(|answer| answer.next(&waits, relay_reconnected.then_some(now)))
                    .collect();
                let which = json!({
                    "now": now,
                    "profile": profile,
                    "owner": owner.record(),
                    "due": due,
                });
                let name = "sweep_failed_obligations_for_runtime";
                take(&list.answers, name, json!([platform]), which).await
            };
            let taken = taken.await;
            list.close(taken).await
        }
    ),
    flow!(
        "gateway.delivery_ledger:pending_resume_sessions",
        &[],
        |call| async {
            let scope = Live::name(call, "gateway.delivery_ledger:_scope");
            let scope = scope.part_of("", json!([])).await?;
            let exists = Live::name(call, "persistence_assembly:store_exists");
            if !is_true(&exists.call("", json!([scope])).await?) {
                return Ok(Set {
                    items: Vec::new(),
                    is_frozen: false,
                });
            }
            let folder: Value = scope.field("profile_dir").await?;
            let open = Live::name(call, "persistence_assembly:open_persistence_reader");
            let named = json!({"patience_s": 0.0});
            let reader = open.open("", [folder], named).await?;
            let list = "coordination.list_pending_obligation_sessions";
            let sessions = reader.object()?.call::<Set<Value>>(list, ()).await;
            let items = reader.leave(sessions).await?.items;
            Ok(Set {
                items,
                is_frozen: false,
            })
        }
    ),
    flow!(
        "gateway.delivery_ledger:pending_retries",
        &[BACKOFF],
        |call, now: Option<f64>| async {
            let waits: Waits = call.need(BACKOFF).ok_or_else(no_waits)?;
            let now = now_or(call, now).await?;
            let owner = Owner::this(call).await?;
            if owner.started_at.is_null() {
                return Ok(Vec::new());
            }
            let which = json!({"owner": owner.record()});
            let failed: Tuple<Vec<Record<Failed>>> =
                in_list(call, "list_owned_failed_obligations", json!([]), which).await?;
            Ok(timers(failed.items, now, &waits))
        }
    ),
    flow!(
        "gateway.delivery_ledger:ledger_enabled",
        &[],
        |call, config: Value| async { Ok(is_on(call, config).await.unwrap_or(true)) }
    ),
];

fn no_waits() -> HermesError {
    HermesError::new("builtins:TypeError", "the waits are not numbers")
}

/// The program that owns an answer.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Owner {
    pid: Value,
    /// When it started. A number of a program comes again after some time.
    started_at: Value,
}

impl Owner {
    async fn this(call: &Call) -> Result<Self> {
        let stamp = Live::name(call, "gateway.delivery_ledger:_owner_stamp");
        let Tuple {
            items: (pid, started_at),
        } = stamp.call("", json!([])).await?;
        Ok(Self { pid, started_at })
    }

    fn record(&self) -> Record<&Self> {
        Record {
            class: "persistence.authority.coordination:OwnerStamp".to_owned(),
            fields: self,
        }
    }
}

/// `None` when the system does not say it.
async fn start_time(call: &Call, pid: i64) -> Option<Value> {
    let time = Live::name(call, "gateway.status:get_process_start_time");
    time.call("", json!([pid])).await.ok()
}

/// Whether the program that owns an answer still runs.
async fn is_running(call: &Call, pid: &Value, started: &Value) -> Result<bool> {
    let pid = match pid {
        Value::Number(pid) => pid.as_i64(),
        Value::String(pid) => strip(pid).parse().ok(),
        _ => None,
    };
    let Some(pid) = pid.filter(|pid| *pid != 0) else {
        return Ok(false);
    };
    let now = Live::name(call, "gateway.delivery_ledger:_start_time");
    let now: Value = now.call("", json!([pid])).await?;
    if now.is_null() {
        let mut exists = Live::name(call, "gateway.status:_pid_exists");
        let load = exists.other("builtins:__import__");
        if load.run("", ["gateway.status"]).await.is_err() {
            exists = Live::name(call, "hermes_cli._subprocess_compat:pid_exists_stdlib");
        }
        let exists = exists.call("", json!([pid])).await;
        return Ok(exists.is_ok_and(|exists: Value| is_true(&exists)));
    }
    if started.is_null() {
        return Ok(true);
    }
    let same = Live::name(call, "gateway.status:start_time_fingerprints_match");
    match same.call::<Value>("", json!([started, now])).await {
        Err(error) if error.is("builtins:TypeError") || error.is("builtins:ValueError") => Ok(true),
        same => Ok(is_true(&same?)),
    }
}

/// The same answer to the same message always has the same name.
pub(super) fn id(session: &str, message: &str, answer: &str) -> String {
    let digest = Sha256::digest(format!("{session}|{message}|{answer}"));
    base16ct::lower::encode_string(&digest[..12])
}

/// The part of the address that the list keeps, for a chat that comes over the relay.
fn address(metadata: &Map<String, Value>) -> Map<String, Value> {
    let is_kept = |name: &&str| {
        let value = metadata.get(*name).and_then(Value::as_str);
        value.is_some_and(|value| !strip(value).is_empty())
    };
    let kept = ["scope_id", "user_id", "profile"]
        .into_iter()
        .filter(is_kept);
    kept.map(|name| (name.to_owned(), metadata[name].clone()))
        .collect()
}

fn saved_address(text: Option<&str>) -> Map<String, Value> {
    match text.map(parse) {
        Some(Ok(Value::Object(metadata))) => address(&metadata),
        _ => Map::new(),
    }
}

/// An answer that this gateway sends now.
#[derive(Debug, Deserialize)]
struct Owed {
    obligation_id: String,
    session_key: String,
    platform: String,
    chat_id: String,
    thread_id: Option<String>,
    content: String,
    profile: String,
    attempts: i64,
    needs_marker: bool,
    marker: Option<String>,
    runtime_recovery: bool,
    last_error: Option<String>,
    /// The app asked to wait. The answer belongs to this gateway now, but it goes out later.
    adopted: bool,
    not_before: Option<f64>,
    routing_metadata: Option<String>,
}

impl Owed {
    fn for_python(self) -> Map<String, Value> {
        let has = |text: &Option<String>| text.as_ref().is_some_and(|text| !text.is_empty());
        let mut fields = Map::new();
        let mut add = |name: &str, value: Value| fields.insert(name.to_owned(), value);
        add("obligation_id", self.obligation_id.into());
        add("session_key", self.session_key.into());
        add("platform", self.platform.into());
        add("chat_id", self.chat_id.into());
        add("thread_id", self.thread_id.into());
        add("content", self.content.into());
        add("profile", self.profile.into());
        add("attempts", self.attempts.into());
        if self.adopted {
            add("adopted", true.into());
            add("not_before", self.not_before.into());
            return fields;
        }
        add("needs_marker", self.needs_marker.into());
        if has(&self.marker) {
            add("marker", self.marker.into());
        }
        if self.runtime_recovery {
            add("runtime_recovery", true.into());
        }
        if has(&self.last_error) {
            add("last_error", self.last_error.into());
        }
        let address = saved_address(self.routing_metadata.as_deref());
        add("routing_metadata", address.into());
        fields
    }
}

/// An answer that an app refused.
#[derive(Debug, Deserialize)]
struct Failed {
    #[serde(default)]
    obligation_id: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    adapter_profile: Option<String>,
    last_error: Option<String>,
    attempts: i64,
    #[serde(default)]
    created_at: f64,
    updated_at: f64,
}

impl Failed {
    fn not_before(&self, waits: &Waits) -> Option<f64> {
        let error = self.last_error.as_deref().unwrap_or_default();
        next_try(self.updated_at, error, self.attempts, waits)
    }

    /// The answer with its next time to go out. The relay is back at `relay_is_back`.
    fn next(self, waits: &Waits, relay_is_back: Option<f64>) -> Option<Record<Value>> {
        let is_from_relay = self.last_error.as_deref() == Some("relay transport not connected");
        let time = relay_is_back.filter(|_| is_from_relay);
        let time = time.or_else(|| self.not_before(waits))?;
        Some(Record {
            class: "persistence.authority.coordination:RetryDue".to_owned(),
            fields: json!({
                "obligation_id": self.obligation_id,
                "updated_at": self.updated_at,
                "last_error": self.last_error,
                "attempts": self.attempts,
                "not_before": time,
            }),
        })
    }
}

/// The first time to send again, for each bot.
fn timers(failed: Vec<Record<Failed>>, now: f64, waits: &Waits) -> Vec<Value> {
    let mut first = std::collections::BTreeMap::<(String, String), f64>::new();
    for Record { fields: answer, .. } in failed {
        let waits_for_connection =
            waits_for_connection(answer.last_error.as_deref().unwrap_or_default());
        let is_over = answer.attempts >= MOST_TRIES || now - answer.created_at > OLDEST;
        let Some(due) = answer.not_before(waits) else {
            continue;
        };
        if waits_for_connection || is_over {
            continue;
        }
        let profile = answer.adapter_profile.filter(|name| !name.is_empty());
        let bot = (answer.platform, profile.unwrap_or_else(|| "default".into()));
        let time = first.entry(bot).or_insert(due);
        *time = time.min(due);
    }
    let timer = |((platform, profile), due)| json!({"platform": platform, "profile": profile, "not_before": due});
    first.into_iter().map(timer).collect()
}

async fn now_or(call: &Call, now: Option<f64>) -> Result<f64> {
    if let Some(now) = now {
        return Ok(now);
    }
    let time = Live::name(call, "gateway.delivery_ledger:time");
    time.call("time", ()).await
}

/// The open list. Only one thread writes at a time.
struct List<'a> {
    answers: Live<'a>,
    store: Scope<'a>,
    lock: Live<'a>,
}

impl<'a> List<'a> {
    async fn open(call: &'a Call) -> Result<Self> {
        let lock = Live::name(call, "gateway.delivery_ledger:_DB_LOCK");
        lock.call::<Value>("acquire", ()).await?;
        let store = Live::name(call, "gateway.delivery_ledger:_store");
        let opened = async {
            let store = store.open("", (), json!({})).await?;
            let list = store.object()?.part("coordination").await?;
            Ok((list, store))
        };
        match opened.await {
            Ok((list, store)) => Ok(Self {
                answers: list,
                store,
                lock,
            }),
            Err(error) => {
                lock.call::<Value>("release", ()).await?;
                Err(error)
            }
        }
    }

    /// Closes the list after the work with it.
    async fn close<T>(self, done: Result<T>) -> Result<T> {
        let done = self.store.leave(done).await;
        self.lock.call::<Value>("release", ()).await?;
        done
    }
}

async fn in_list<T: serde::de::DeserializeOwned>(
    call: &Call,
    method: &str,
    args: Value,
    named: Value,
) -> Result<T> {
    let list = List::open(call).await?;
    let done = list.answers.call_named(method, args, named).await;
    list.close(done).await
}

/// Takes answers out of the list to send them.
async fn take(
    list: &Live<'_>,
    method: &str,
    args: Value,
    named: Value,
) -> Result<Vec<Map<String, Value>>> {
    let taken: Tuple<Vec<Record<Owed>>> = list.call_named(method, args, named).await?;
    let taken = taken.items.into_iter();
    Ok(taken.map(|answer| answer.fields.for_python()).collect())
}

/// Whether the settings let the gateway keep this list.
async fn is_on(call: &Call, config: Value) -> Result<bool> {
    let config = if config.is_null() {
        let load = Live::name(call, "hermes_cli.config:load_config");
        load.call("", json!([])).await?
    } else {
        config
    };
    let is_on = &config["gateway"]["delivery_ledger"];
    Ok(match is_on {
        Value::Null => config["gateway"].get("delivery_ledger").is_none(),
        Value::String(word) => !["false", "0", "no", "off"].contains(&&*strip(word).to_lowercase()),
        other => is_true(other),
    })
}
