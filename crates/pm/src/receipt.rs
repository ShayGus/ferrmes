//! The receipts of the package tool: what it did, step by step. It is `pm/receipt.py`.
//!
//! The open receipt is in a variable of the task (a `ContextVar`), because two installations can run at the same time.
//! A finished one is a file in `logs/update_receipts`, and `latest.json` is a copy of the newest one.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process,
};

use chrono::Utc;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    Step,
    locks::hold,
    near::{Fields, failed, hermes_home, read_json, sent, text, value_error},
    python::{is_true, json_dumps_pretty},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Bytes, HermesPath, Items, Object, Plain, Tuple},
    },
    time::{changed_at, now},
};

const MODULE: &str = "pm.receipt";
const KEPT: i64 = 20;
const LATEST: &str = "latest.json";
const PATTERN: &str = "pm_*.json";

const OPEN: &str = "pm.receipt:_current";
const WORKER: &str = "pm.receipt:_worker_update";
const LAST: &str = "pm.receipt:_last_completed";
const OF_UPDATES: &str = "pm.receipt:_completed_by_update";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.receipt:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(named!("_utc_now_iso"), &[], || now()),
    flow!(named!("_receipt_dir"), |call| async {
        folder(&Live::name(call, MODULE)).await.map(sent)
    })
    .alone(),
    flow!(named!("_ambient_update_id"), |call| async {
        update_id(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!(named!("begin"), |call, kind: String| async {
        begin(&Live::name(call, MODULE), &kind).await
    })
    .alone(),
    flow!(
        named!("record_step"),
        |call, name: String, ok: bool, detail: String| async {
            record_step(&Live::name(call, MODULE), &name, ok, &detail).await
        }
    )
    .alone(),
    flow!(
        named!("record_refusal"),
        |call, code: String, detail: String| async {
            record_refusal(&Live::name(call, MODULE), &code, &detail).await
        }
    )
    .alone(),
    flow!(
        named!("record_venv_rebuild"),
        |call, ok: bool, reason: String| async {
            let row = json!({"ok": ok, "reason": reason});
            put(&Live::name(call, MODULE), "venv_rebuild", row).await
        }
    )
    .alone(),
    flow!(named!("record_feature_list"), |call, extras: Plain| async {
        put(&Live::name(call, MODULE), "feature_list", extras.0).await
    })
    .alone(),
    flow!(
        named!("record_platform"),
        |call, platform_id: String| async {
            let platform = platform_id.into();
            put(&Live::name(call, MODULE), "platform", platform).await
        }
    )
    .alone(),
    flow!(named!("record_plugin_checks"), |call| async {
        let near = Live::name(call, MODULE);
        let results = near.given("results");
        let mut checks = Vec::new();
        for index in 0..results.length().await? {
            let Some(result) = results.item(index).await? else {
                checks.push(Value::Null);
                continue;
            };
            let has_json: bool = near
                .function("builtins:hasattr", (&result, "to_json"))
                .await?;
            let Plain(check) = if has_json {
                result.call("to_json", ()).await?
            } else {
                result.field("").await?
            };
            checks.push(check);
        }
        put(&near, "plugin_checks", checks.into()).await
    })
    .keeps(&["results"])
    .alone(),
    flow!(named!("record_warning"), |call, message: String| async {
        let warning = json!({"message": message, "at": now()});
        let near = Live::name(call, MODULE);
        record(&near, |receipt| {
            let warnings = receipt.entry("warnings").or_insert_with(|| json!([]));
            if let Value::Array(warnings) = warnings {
                warnings.push(warning);
            }
        })
        .await
    })
    .alone(),
    flow!(named!("_record"), |call| async {
        let near = Live::name(call, MODULE);
        if let Some(open) = snapshot(&near).await? {
            let copy = near.made_by("builtins:dict", [Plain(open.into())]).await?;
            let mutate = near.given("mutate");
            mutate.make("", [&copy]).await?;
            near.other(OPEN).make("set", [&copy]).await?;
        }
        Ok::<_, HermesError>(())
    })
    .keeps(&["mutate"])
    .alone(),
    flow!(
        named!("worker_context"),
        |call, update_id: Option<String>| async {
            let near = Live::name(call, MODULE);
            let (worker, last) = (near.other(WORKER), near.other(LAST));
            let id = Tuple {
                items: (update_id,),
            };
            let of_worker = worker.make("set", [id]).await?;
            let of_last = last.make("set", [()]).await?;
            let done = near.give(()).await;
            last.make("reset", [of_last]).await?;
            worker.make("reset", [of_worker]).await?;
            done.map(drop)
        }
    )
    .alone(),
    flow!(named!("last_completed"), |call| async {
        let last: Option<Plain> = Live::name(call, LAST).call("get", ()).await?;
        Ok::<_, HermesError>(last)
    })
    .alone(),
    flow!(
        named!("last_for_update"),
        |call, update_id: Option<String>, consume: bool| async {
            let near = Live::name(call, MODULE);
            let Some(id) = update_id.filter(|id| !id.is_empty()) else {
                return Ok(None);
            };
            let mut known = of_updates(&near).await?;
            let receipt = known.shift_remove(&id);
            if consume {
                set(&near, OF_UPDATES, known).await?;
            }
            Ok::<_, HermesError>(receipt.map(Plain))
        }
    )
    .alone(),
    flow!(
        named!("read_receipt_file"),
        |call, path: HermesPath| async { Ok::<_, HermesError>(read(&path.path)) }
    )
    .alone(),
    flow!(named!("latest"), |call| async {
        let folder = folder(&Live::name(call, MODULE)).await?;
        Ok::<_, HermesError>(read(&folder.join(LATEST)))
    })
    .alone(),
    flow!(named!("_rotate"), |call, d: HermesPath| async {
        rotate(&d.path, PATTERN, KEPT, false)
    })
    .alone(),
    flow!(
        named!("publish_pointers"),
        |call, directories: Items<HermesPath>, payload: Bytes, pointers: Items<String>| async {
            let near = Live::name(call, MODULE);
            for folder in directories.0 {
                let work = async {
                    for name in &pointers.0 {
                        let path = folder.path.join(name);
                        write(&path, &payload.0).map_err(|error| failed(&error, &path))?;
                    }
                    Ok(())
                };
                let lock = near.other("pm.receipt:receipt_lock");
                lock.within("", [&folder], work).await?;
            }
            Ok::<_, HermesError>(())
        }
    )
    .alone(),
    flow!(named!("snapshot"), |call| async {
        snapshot(&Live::name(call, MODULE)).await.map(as_plain)
    })
    .alone(),
    flow!(
        named!("finalize"),
        |call, outcome: String, exit_code: i64| async {
            let near = Live::name(call, MODULE);
            let token = near.given_or_none("token");
            let path = finalize(&near, &outcome, exit_code, token).await?;
            Ok::<_, HermesError>(path.map(sent))
        }
    )
    .alone(),
    flow!(named!("accept_worker_receipt"), |call,
                                            data: Option<Plain>,
                                            update_id: Option<
        String,
    >| async {
        let near = Live::name(call, MODULE);
        match data {
            Some(Plain(Value::Object(receipt))) => accept(&near, receipt, update_id).await,
            Some(_) => Err(for_python()),
            None => Ok(()),
        }
    })
    .alone(),
    flow!(named!("encode_receipt"), |call, data: Plain| async {
        encode(&data.0).map(Bytes)
    }),
    flow!(
        named!("write_receipt_bytes"),
        |call, path: HermesPath, payload: Bytes| async {
            write(&path.path, &payload.0).map_err(|error| failed(&error, &path.path))
        }
    )
    .alone(),
    flow!(
        named!("receipt_lock"),
        |call, directory: HermesPath| async {
            let near = Live::name(call, MODULE);
            let path =
                lock_path(&directory.path).map_err(|error| failed(&error, &directory.path))?;
            let key = text(&path);
            let held = held_locks(&near).await?;
            let count: Option<u32> = held.call("get", [&key]).await?;
            let count = count.unwrap_or(0);
            let lock = match count {
                0 => Some(lock(&path).await.map_err(|error| failed(&error, &path))?),
                _ => None,
            };
            held.put("", &key, count + 1).await?;
            let done = near.give(()).await;
            if count == 0 {
                held.call::<Option<u32>>("pop", (&key, ())).await?;
            } else {
                held.put("", &key, count).await?;
            }
            drop(lock);
            done.map(drop)
        }
    ),
    flow!(
        named!("publish_receipt"),
        |call,
         directory: HermesPath,
         data: Plain,
         archive_path: HermesPath,
         pointers: Items<String>,
         rotate_pattern: Option<String>,
         keep: i64| async {
            let payload = encode(&data.0)?;
            let near = Live::name(call, MODULE);
            let place = Object::argument("directory");
            let work = async {
                let write =
                    |path: &Path| write(path, &payload).map_err(|error| failed(&error, path));
                write(&archive_path.path)?;
                for name in &pointers.0 {
                    write(&directory.path.join(name))?;
                }
                if let Some(pattern) = rotate_pattern.filter(|pattern| !pattern.is_empty()) {
                    rotate(&directory.path, &pattern, keep, false)?;
                }
                Ok(())
            };
            // The caller can hold the lock already, and only Python knows its thread.
            let lock = near.other("pm.receipt:receipt_lock");
            lock.within("", [place], work).await?;
            Ok::<_, HermesError>(archive_path)
        }
    )
    .alone(),
    plain!(named!("_receipt_name"), &[], |call, data: Plain| {
        name_of(&data.0)
    }),
    flow!(named!("_write_rotated"), |call, data: Plain| async {
        let folder = folder(&Live::name(call, MODULE)).await?;
        publish(&folder, &data.0)
            .await
            .map(sent)
            .map_err(|error| failed(&error, &folder))
    })
    .alone(),
    plain!(named!("safe_mtime"), &[], |call, path: HermesPath| {
        changed(&path.path)
    }),
    flow!(
        named!("rotate_receipts"),
        |call, directory: HermesPath, pattern: String, keep: i64, by_mtime: bool| async {
            rotate(&directory.path, &pattern, keep, by_mtime)
        }
    )
    .alone(),
];

fn as_plain(receipt: Option<Fields>) -> Option<Plain> {
    receipt.map(|receipt| Plain(receipt.into()))
}

async fn folder(near: &Live<'_>) -> Step<PathBuf> {
    Ok(hermes_home(near).await?.join("logs/update_receipts"))
}

/// The name of the update that this work belongs to.
pub(crate) async fn update_id(near: &Live<'_>) -> Step<Option<String>> {
    let worker = near.other(WORKER);
    let worker: Option<Tuple<(Option<String>,)>> = worker.call("get", ()).await?;
    if let Some(Tuple { items: (id,) }) = worker {
        return Ok(id);
    }
    let current = "hermes_cli.update_receipt:current_correlation_id";
    match near.function(current, ()).await {
        Err(error) if error.is_cancel() => Err(error),
        id => Ok(id.unwrap_or_default()),
    }
}

pub(crate) async fn snapshot(near: &Live<'_>) -> Step<Option<Fields>> {
    let open: Option<Plain> = near.other(OPEN).call("get", ()).await?;
    match open {
        None => Ok(None),
        Some(Plain(Value::Object(receipt))) => Ok(Some(receipt)),
        Some(_) => Err(for_python()),
    }
}

/// Opens a receipt. The answer brings the one back that was open before.
pub(crate) async fn begin<'a>(near: &Live<'a>, kind: &str) -> Step<Option<Live<'a>>> {
    let receipt = json!({
        "schema": 1,
        "kind": kind,
        "update_id": update_id(near).await?,
        "started_at": now(),
        "steps": [],
        "venv_rebuild": null,
        "feature_list": null,
        "platform": null,
        "outcome": null,
        "warnings": [],
        "refusal": null,
    });
    near.other(OPEN).make("set", [Plain(receipt)]).await
}

/// Changes a copy of the open receipt. A task that began with the same receipt does not see it.
async fn record(near: &Live<'_>, change: impl FnOnce(&mut Fields)) -> Step<()> {
    let Some(mut receipt) = snapshot(near).await? else {
        return Ok(());
    };
    change(&mut receipt);
    set(near, OPEN, receipt).await
}

async fn put(near: &Live<'_>, name: &str, value: Value) -> Step<()> {
    record(near, |receipt| {
        receipt.insert(name.to_owned(), value);
    })
    .await
}

async fn set(near: &Live<'_>, name: &str, value: Fields) -> Step<()> {
    let value = Plain(value.into());
    near.other(name).make("set", [value]).await.map(drop)
}

pub(crate) async fn record_step(near: &Live<'_>, name: &str, ok: bool, detail: &str) -> Step<()> {
    let step = json!({"name": name, "ok": ok, "detail": detail, "at": now()});
    record(near, |receipt| {
        if let Some(Value::Array(steps)) = receipt.get_mut("steps") {
            steps.push(step);
        }
    })
    .await
}

/// Why the package tool did nothing.
pub(crate) async fn record_refusal(near: &Live<'_>, code: &str, detail: &str) -> Step<()> {
    let refusal = json!({"code": code, "detail": detail, "at": now()});
    record(near, |receipt| {
        receipt.insert("refusal".into(), refusal);
    })
    .await
}

/// Ends the open receipt and writes it. `token` brings the receipt back that was open before.
pub(crate) async fn finalize(
    near: &Live<'_>,
    outcome: &str,
    exit_code: i64,
    token: Option<Live<'_>>,
) -> Step<Option<PathBuf>> {
    let Some(mut receipt) = snapshot(near).await? else {
        return Ok(None);
    };
    let open = near.other(OPEN);
    match token {
        Some(token) => open.make("reset", [token]).await?,
        None => open.make("set", [()]).await?,
    };
    receipt.insert("outcome".into(), outcome.into());
    receipt.insert("exit_code".into(), exit_code.into());
    receipt.insert("finished_at".into(), now().into());
    set(near, LAST, receipt.clone()).await?;
    let id = receipt.get("update_id").and_then(Value::as_str);
    if let Some(id) = id.filter(|id| !id.is_empty()).map(str::to_owned) {
        keep_for_update(near, &id, receipt.clone()).await?;
    }
    let folder = folder(near).await?;
    // The receipt is a report. The work itself is done, also when nobody can write the report.
    Ok(publish(&folder, &receipt.into()).await.ok())
}

/// The last finished receipt of each update that this task knows.
async fn of_updates(near: &Live<'_>) -> Step<Fields> {
    let known: Option<Plain> = near.other(OF_UPDATES).call("get", ()).await?;
    Ok(match known {
        Some(Plain(Value::Object(known))) => known,
        _ => Fields::new(),
    })
}

async fn keep_for_update(near: &Live<'_>, id: &str, receipt: Fields) -> Step<()> {
    let mut known = of_updates(near).await?;
    known.insert(id.to_owned(), receipt.into());
    set(near, OF_UPDATES, known).await
}

/// The receipt in a file. A file that nobody can read has none.
fn read(path: &Path) -> Option<Plain> {
    let receipt = read_json(path).ok();
    receipt.filter(Value::is_object).map(Plain)
}

/// Takes the receipt that the worker program made for this work.
pub(crate) async fn accept(
    near: &Live<'_>,
    receipt: Fields,
    update_id: Option<String>,
) -> Step<()> {
    let of = receipt.get("update_id").unwrap_or(&Value::Null);
    if *of != json!(update_id) {
        return Err(value_error("PM worker receipt correlation mismatch"));
    }
    match update_id.filter(|id| !id.is_empty()) {
        Some(id) => keep_for_update(near, &id, receipt).await,
        None => Ok(()),
    }
}

fn encode(receipt: &Value) -> Step<Vec<u8>> {
    let text = json_dumps_pretty(receipt).map_err(|error| value_error(error.to_string()))?;
    Ok((text + "\n").into_bytes())
}

/// Replaces a file in one step. After a power cut, the old content or the new one is there.
fn write(path: &Path, payload: &[u8]) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let mut file = tempfile::Builder::new()
        .prefix(".publish-")
        .tempfile_in(folder)?;
    file.write_all(payload)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    File::open(folder)?.sync_all()
}

/// The numbers of open uses of each lock in this thread.
async fn held_locks<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    let place = near.other("pm.receipt:_LOCK_HELD");
    let known = near
        .made_by("builtins:getattr", (&place, "keys", ()))
        .await?;
    if let Some(known) = known {
        return Ok(known);
    }
    place.set("keys", json!({})).await?;
    place.part("keys").await
}

/// The path of the lock of a folder with receipts. It makes the folder.
fn lock_path(folder: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let path = folder.join(".pm-write.lock");
    Ok(crate::near::real(&path))
}

/// Waits until no other program writes there. The lock ends with the file.
async fn lock(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(path)?;
    hold(file).await
}

fn name_of(receipt: &Value) -> String {
    let time = Utc::now().format("%Y%m%dT%H%M%SZ");
    let kind = receipt.get("kind").filter(|kind| is_true(kind));
    let kind = kind.map_or_else(|| "sync".to_owned(), crate::python::str_of);
    let (process, random) = (process::id(), Uuid::new_v4().simple());
    format!("pm_{time}-{kind}-{process}-{random}.json")
}

/// Writes the receipt and `latest.json`, and deletes old receipts.
async fn publish(folder: &Path, receipt: &Value) -> io::Result<PathBuf> {
    let _lock = lock(&lock_path(folder)?).await?;
    let payload = json_dumps_pretty(receipt)? + "\n";
    let path = folder.join(name_of(receipt));
    write(&path, payload.as_bytes())?;
    write(&folder.join(LATEST), payload.as_bytes())?;
    // An old receipt that stays does no harm.
    rotate(folder, PATTERN, KEPT, false).ok();
    Ok(path)
}

fn changed(path: &Path) -> f64 {
    fs::metadata(path).map_or(-1.0, |file| changed_at(&file))
}

/// Deletes all but the newest files with such a name. The name of a receipt begins with its time.
fn rotate(folder: &Path, pattern: &str, kept: i64, by_change: bool) -> Step<()> {
    // Hermes has one star in each pattern.
    let (start, end) = pattern.split_once('*').ok_or_else(for_python)?;
    if end.contains(['*', '?', '[', '/']) || start.contains(['?', '[', '/']) {
        return Err(for_python());
    }
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|file| {
            let name = file.file_name();
            let name = name.to_string_lossy();
            name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end)
        })
        .map(|file| file.path())
        .filter(|path| path.is_file())
        .collect();
    if by_change {
        files.sort_by(|a, b| changed(a).total_cmp(&changed(b)));
    } else {
        files.sort();
    }
    let kept = usize::try_from(kept).unwrap_or(0);
    for file in &files[..files.len().saturating_sub(kept)] {
        fs::remove_file(file).ok();
    }
    Ok(())
}
