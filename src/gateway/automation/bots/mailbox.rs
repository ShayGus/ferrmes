//! The folder with the receipts of a profile. Only one task of the gateway works in it at a time.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{KEPT, kept};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
    },
    automation::tools::refusal,
    busy::{NONE, made},
    python::equal,
    rules::{
        HermesError, Rule,
        live::{Live, Scope},
        macros::{flow, inner},
        values::{HermesPath, Object, Tuple, is_true},
    },
    turn::tools::{CANCELLED, attributes, each_of, spawn, tell},
};

const READ: &str = "gateway.session_bot_mailbox:_read_receipt";
const WRITE: &str = "gateway.session_bot_mailbox:_write_receipt";
const SCAN: &str = "gateway.session_bot_mailbox:_scan_receipts";
const WITHDRAW: &str = "gateway.session_bot_mailbox:_withdraw_pin";
const REQUEUE: &str = "gateway.session_bot_mailbox:_requeue_pin";
const REFUSE: &str = "gateway.session_bot_mailbox:_refuse_pin";
const TRACK: &str = "gateway.session_bot_mailbox:track_receipt_task";
const TRACKED: &str = "gateway.session_bot_mailbox:track_receipt_task.<locals>.done";
const WAKE: &str = "gateway.session_bot_mailbox:wake_bot_receipts";
const START: &str = "gateway.session_bot_mailbox:_start_refresh";
const REFRESH: &str = "gateway.session_bot_mailbox:_start_refresh.<locals>.refresh_until_current";
const CURRENT: &str = "gateway.session_bot_mailbox:_start_refresh.<locals>.is_current";
const REFRESHED: &str = "gateway.session_bot_mailbox:_start_refresh.<locals>.done";
/// What the door writes over an old ticket when it pins it.
const PIN_FIELDS: [&str; 4] = ["profile_home", "session_id", "principal_id", "operator"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!("gateway.session_bot_mailbox:_mailbox_io", |call| async {
        let args = each_of(&Live::argument(call, "args")).await?;
        in_thread::<Value>(&Live::argument(call, "operation"), args).await
    })
    .keeps(&["args", "operation"]),
    flow!(READ, |call, home: Value, key: String| async {
        let near = Live::name(call, READ);
        let (scope, root) = open(&near, &home).await?;
        let record = read(&near, &file(&root, &key)).await;
        let record = scope.leave(record).await?;
        Ok(Tuple {
            items: (root, record),
        })
    }),
    flow!(
        "gateway.session_bot_mailbox:read_receipt",
        |call, home: Value, key: Value| async {
            in_thread::<Value>(&Live::name(call, READ), vec![home, key]).await
        }
    ),
    flow!(WRITE, |call,
                  home: Value,
                  record: Dictionary,
                  expect: Value| async {
        let near = Live::name(call, WRITE);
        let (scope, root) = open(&near, &home).await?;
        let done = write(&near, &root, record, &expect).await;
        scope.leave(done).await
    }),
    flow!(
        "gateway.session_bot_mailbox:write_receipt",
        |call, home: Value, record: Value| async {
            let expect = json!(Live::argument(call, "expect"));
            in_thread::<Value>(&Live::name(call, WRITE), vec![home, record, expect]).await
        }
    ),
    flow!(SCAN, |call, home: Value| async {
        let near = Live::name(call, SCAN);
        let (scope, root) = open(&near, &home).await?;
        let args = json!([root, Live::optional(call, "pins")]);
        let records = made("gateway.session_bot:_scan_records", &args);
        let records = near.function::<Value>("builtins:list", [records]).await;
        let records = scope.leave(records).await?;
        Ok(Tuple {
            items: (root, records),
        })
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot_mailbox:scan_receipts",
        |call, home: Value| async {
            let pins = json!(Live::optional(call, "pins"));
            in_thread::<Value>(&Live::name(call, SCAN), vec![home, pins]).await
        }
    )
    .keeps(KEPT),
    flow!(WITHDRAW, |call, home: Value, key: String| async {
        let near = Live::name(call, WITHDRAW);
        let (scope, root) = open(&near, &home).await?;
        let done = async {
            let path = file(&root, &key);
            let is_pin = read(&near, &path).await?.is_some_and(|old| is_pin(&old));
            if is_pin {
                std::fs::remove_file(&path.path).map_err(|error| HermesError::os(&error))?;
            }
            Ok(is_pin)
        };
        scope.leave(done.await).await
    }),
    flow!(
        "gateway.session_bot_mailbox:withdraw_pin",
        |call, home: Value, key: Value| async {
            in_thread::<Value>(&Live::name(call, WITHDRAW), vec![home, key]).await
        }
    ),
    flow!(REQUEUE, |call, home: Value, key: String| async {
        let near = Live::name(call, REQUEUE);
        let (scope, root) = open(&near, &home).await?;
        let done = async {
            let path = file(&root, &key);
            let old = read(&near, &path).await?;
            let Some(mut ticket) = old.filter(|old| is_pin(old) && old.has("owner")) else {
                return Ok(None);
            };
            for key in PIN_FIELDS {
                ticket.take(key);
            }
            ticket.put("status", "queued");
            save(&near, &path, &ticket).await?;
            Ok(Some(ticket))
        };
        scope.leave(done.await).await
    }),
    flow!(
        "gateway.session_bot_mailbox:requeue_pin",
        |call, home: Value, key: Value| async {
            in_thread::<Value>(&Live::name(call, REQUEUE), vec![home, key]).await
        }
    ),
    flow!(REFUSE, |call, home: Value, key: String| async {
        let near = Live::name(call, REFUSE);
        let (scope, root) = open(&near, &home).await?;
        let done = async {
            let path = file(&root, &key);
            let Some(mut record) = read(&near, &path).await?.filter(is_pin) else {
                return Ok(());
            };
            record.put("status", "failed");
            record.put("refused", true);
            record.put("reply", "");
            record.put("error", "Bot Chat delivery was refused");
            record.put("reason", "agent_blocked");
            save(&near, &path, &record).await
        };
        scope.leave(done.await).await
    }),
    flow!(
        "gateway.session_bot_mailbox:refuse_pin",
        |call, home: Value, key: Value| async {
            in_thread::<Value>(&Live::name(call, REFUSE), vec![home, key]).await
        }
    ),
    flow!(
        "gateway.session_bot_mailbox:remember_receipt",
        |call, home: Value, record: Dictionary| async {
            remember(&Live::argument(call, "authority"), &home, &record).await
        }
    )
    .keeps(KEPT),
    flow!(TRACK, |call| async {
        track(
            &Live::argument(call, "authority"),
            &Live::argument(call, "task"),
        )
        .await
    })
    .keeps(KEPT),
    inner!(TRACKED, |call| async {
        let finished = Live::argument(call, "finished");
        let tasks = Live::argument(call, "tasks");
        tell(&tasks, "discard", [&finished]).await?;
        if finished.says("cancelled", ()).await? {
            return Ok(());
        }
        let error: Option<HermesError> = finished.call("exception", ()).await?;
        if let Some(error) = error {
            let class = error.class_name();
            tracing::warn!("Bot receipt projection failed: {class}");
        }
        Ok(())
    })
    .keeps(&["finished", "tasks"]),
    flow!(WAKE, |call, session_id: Value| async {
        wake(&Live::argument(call, "authority"), &session_id).await
    })
    .keeps(KEPT),
    flow!(START, |call, home: Value, key: Value| async {
        start(&Live::argument(call, "authority"), &home, &key).await
    })
    .keeps(KEPT),
    flow!(REFRESH, |call, home: Value, key: Value| async {
        let owner = Live::argument(call, "authority");
        let is_current = Live::argument(call, "is_current");
        let dirty = owner.part("_bot_receipt_dirty").await?;
        loop {
            tell(&dirty, "discard", [&key]).await?;
            let refresh = owner.other("gateway.session_bot:refresh_receipt");
            refresh.make("", (&owner, &home, &key)).await?;
            if is_current.says("", ()).await? {
                return Ok(());
            }
        }
    })
    .keeps(&["authority", "is_current"]),
    inner!(CURRENT, |call, key: Value| async {
        // After this step a new wish starts a new task, because this one does not look again.
        let owner = Live::argument(call, "authority");
        let dirty = owner.part("_bot_receipt_dirty").await?;
        let index = owner.part("_bot_receipt_index").await?;
        if dirty.says("__contains__", [&key]).await? && index.says("__contains__", [&key]).await? {
            return Ok(false);
        }
        let tasks = owner.part("_bot_receipt_refreshes").await?;
        tasks.later("pop", (&key, Value::Null)).await?;
        tell(&dirty, "discard", [&key]).await?;
        Ok(true)
    })
    .keeps(&["authority"]),
    inner!(REFRESHED, |call, key: Value| async {
        let owner = Live::argument(call, "authority");
        let finished = Live::argument(call, "finished");
        let tasks = owner.part("_bot_receipt_refreshes").await?;
        if let Some(task) = tasks.later("get", [&key]).await?
            && task.same(&finished).await?
        {
            tasks.later("pop", (&key, Value::Null)).await?;
            let dirty = owner.part("_bot_receipt_dirty").await?;
            tell(&dirty, "discard", [&key]).await?;
        }
        Ok(())
    })
    .keeps(&["authority", "finished"]),
];

/// Runs a step with the files in another thread. A cancel waits until the step ended, so the next task never meets a
/// half of it.
async fn in_thread<T: DeserializeOwned>(step: &Live<'_>, args: Vec<Value>) -> Done<T> {
    let args: Vec<_> = [json!(step)].into_iter().chain(args).collect();
    let work = made("asyncio:to_thread", &args);
    let create = step.other("asyncio:create_task");
    let task = must(create.later("", [work]).await?)?;
    let mut cancelled = None;
    loop {
        match task.function::<T>("asyncio:shield", [&task]).await {
            Err(error) if error.is(CANCELLED) => {
                if task.says("cancelled", ()).await? {
                    return Err(error);
                }
                cancelled = Some(error);
            }
            done => return cancelled.map_or(done, Err),
        }
    }
}

/// Locks the folder for this program and for others. A folder that is not there yet is made.
async fn open<'a>(near: &Live<'a>, home: &Value) -> Done<(Scope<'a>, HermesPath)> {
    let lock = near.other("bots.live_delivery:_locked");
    let scope = lock.open("", [home], json!({})).await?;
    let root = near.function("pathlib:Path", [scope.object()?]).await?;
    Ok((scope, root))
}

fn file(root: &HermesPath, key: &str) -> HermesPath {
    let path = Path::new(&root.path).join(format!("{key}.json"));
    HermesPath { path }
}

async fn read(near: &Live<'_>, path: &HermesPath) -> Done<Option<Dictionary>> {
    near.function("bots.live_delivery:_read", [path]).await
}

async fn save(near: &Live<'_>, path: &HermesPath, record: &Dictionary) -> Done<()> {
    near.function("bots.live_delivery:_write", (path, record))
        .await
}

/// Whether the door wrote this and the queue did not answer.
fn is_pin(record: &Dictionary) -> bool {
    record.value("status") == "ambiguous" && !is_true(&record.value("admission_id"))
}

/// Writes what is new in a receipt. `expect` is a status that the file must have now. An object in its place, as
/// Hermes has by default, asks for nothing.
async fn write(
    near: &Live<'_>,
    root: &HermesPath,
    record: Dictionary,
    expect: &Value,
) -> Done<bool> {
    let key = record.value("delivery_id");
    let path = file(root, key.as_str().unwrap_or_default());
    let old = read(near, &path).await?;
    let status = old.as_ref().map_or(Value::Null, |old| old.value("status"));
    if (expect.is_null() || expect.is_string()) && status != *expect {
        return Ok(false);
    }
    if let Some(old) = &old
        && is_true(&old.value("principal_id"))
        && !is_same_delivery(old, &record)
    {
        return Err(refusal("admission_conflict"));
    }
    let mut merged = old.clone().unwrap_or_default();
    merged.update(record);
    if old.as_ref() != Some(&merged) {
        save(near, &path, &merged).await?;
    }
    Ok(true)
}

fn is_same_delivery(old: &Dictionary, new: &Dictionary) -> bool {
    let fields = [
        "profile_home",
        "session_id",
        "principal_id",
        "message",
        "author",
    ];
    let category = |record: &Dictionary| {
        let category = record.named("notification_category").cloned();
        category.unwrap_or_else(|| "result".into())
    };
    let admission = old.value("admission_id");
    fields
        .iter()
        .all(|key| equal(&old.value(key), &new.value(key)))
        && category(old) == category(new)
        && (!is_true(&admission) || admission == new.value("admission_id"))
}

/// Keeps a list of the receipts that have no last answer yet.
pub(super) async fn remember(owner: &Live<'_>, home: &Value, record: &Dictionary) -> Done<()> {
    let index = kept(owner, "_bot_receipt_index", json!({})).await?;
    let key = record.value("delivery_id");
    let status = record.value("status");
    if ["settled", "failed", "cancelled"].contains(&status.as_str().unwrap_or_default()) {
        return index
            .call::<Value>("pop", (key, Value::Null))
            .await
            .map(drop);
    }
    let items = (home, record.value("session_id"));
    index.put("", key, Tuple { items }).await
}

/// Holds a task until it ends, and writes its error to the log.
async fn track(owner: &Live<'_>, task: &Live<'_>) -> Done<()> {
    let tasks = kept(owner, "_bot_receipt_tasks", made("builtins:set", &NONE)).await?;
    tell(&tasks, "add", [task]).await?;
    let known = json!({"tasks": tasks});
    let done = owner.callback(TRACKED, known, &["finished"]).await?;
    tell(task, "add_done_callback", [done]).await
}

/// The home of a receipt and its chat.
type Place = Tuple<(Value, Value)>;

/// Reads the receipts of a chat again after the queue of the chat moved.
async fn wake(owner: &Live<'_>, chat: &Value) -> Done<()> {
    let no_loop = "builtins:RuntimeError";
    match owner.other("asyncio:get_running_loop").make("", ()).await {
        Ok(_) => {}
        // Another thread writes to the database, and the work belongs to the thread of the gateway.
        Err(error) if error.is(no_loop) => {
            let Some(main) = owner.child("_loop").await? else {
                return Ok(());
            };
            let [stops] = attributes(owner, ["_stopping"]).await?;
            if main.says("is_closed", ()).await? || is_true(&stops) {
                return Ok(());
            }
            let again = (Object::name(WAKE), owner, chat);
            return match main.make("call_soon_threadsafe", again).await {
                Err(error) if error.is(no_loop) => Ok(()),
                done => done.map(drop),
            };
        }
        Err(error) => return Err(error),
    }
    let [stops] = attributes(owner, ["_stopping"]).await?;
    if is_true(&stops) {
        return Ok(());
    }
    let Some(index) = owner.child("_bot_receipt_index").await? else {
        return Ok(());
    };
    let rows: Vec<Tuple<(Value, Place)>> = owner
        .function("builtins:list", [index.later("items", ()).await?])
        .await?;
    let tasks = kept(owner, "_bot_receipt_refreshes", json!({})).await?;
    let dirty = kept(owner, "_bot_receipt_dirty", made("builtins:set", &NONE)).await?;
    for row in rows {
        let (key, place) = row.items;
        let (home, id) = place.items;
        if id != *chat {
            continue;
        }
        let task = tasks.later("get", [&key]).await?;
        let runs = match &task {
            Some(task) => !task.says("done", ()).await?,
            None => false,
        };
        if runs {
            tell(&dirty, "add", [&key]).await?;
        } else {
            let start = owner.other(START);
            tell(&start, "", (owner, &home, &key)).await?;
        }
    }
    Ok(())
}

/// Starts the task that reads one receipt again.
async fn start(owner: &Live<'_>, home: &Value, key: &Value) -> Done<()> {
    let known = json!({"authority": owner, "key": key});
    let is_current = must(owner.callback(CURRENT, known.clone(), &[]).await?)?;
    let work = json!({
        "authority": owner, "home": home, "key": key, "is_current": is_current,
    });
    let work = must(owner.callback(REFRESH, work, &[]).await?)?;
    let task = spawn(&work, "", ()).await?;
    let tasks = owner.part("_bot_receipt_refreshes").await?;
    tasks.put("", key, &task).await?;
    let done = owner.callback(REFRESHED, known, &["finished"]).await?;
    tell(&task, "add_done_callback", [done]).await?;
    let track = owner.other(TRACK);
    tell(&track, "", (owner, &task)).await
}
