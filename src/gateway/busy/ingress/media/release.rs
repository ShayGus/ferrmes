//! Deletes the kept files that no message of the queue and no line of a conversation uses any more.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{
    admit::all_files,
    file_error, files,
    lease::{is_in_use, most_age, new_set, now, reference},
    object, own, path_of, payload_of, root_of, text_of, with_files,
};
use crate::gateway::{
    busy::Step,
    commands::step::is_a,
    delivery::{objects::shown, owner::is_store_failure},
    files::resolve,
    python::pattern,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, HermesPath, Items, Set, Tuple, is_true, is_word},
    },
};

const HOUR: f64 = 3600.0;
const DOCUMENT_LINE: &str = r"\n\[Shared attachment\] file: ([^\n]+)\n";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ingress_media:hosted_document_references",
        |call, request_id: Value, payload: Dict| async {
            let id = request_id.as_str().unwrap_or_default();
            let text = payload
                .0
                .get("text")
                .and_then(Value::as_str)
                .filter(|_| id.starts_with("hosted:"));
            let Some(text) = text else {
                return Ok(Vec::new());
            };
            let root = root_of(&Live::argument(call, "payload")).await?;
            Ok(documents(text, &root))
        }
    ),
    plain!(
        "gateway.session_ingress_media:admission_media_references",
        &[],
        |call, payload: Dict| { all_files(&payload.0) }
    ),
    flow!(
        "gateway.session_ingress_media:_file_identity",
        |call, path: HermesPath| async {
            let known = with_files(move || files::identity(&path.path)).await?;
            known
                .map(|items| Tuple { items })
                .map_err(|error| file_error(&error))
        }
    ),
    flow!(
        "gateway.session_ingress_media:_held_file_identities",
        |call, root: HermesPath| async {
            let paths = Live::argument(call, "paths");
            let paths: Vec<String> = paths.function("builtins:list", [&paths]).await?;
            let known = with_files(move || identities(&paths, &root.path)).await?;
            let set = |known: HashSet<_>| Set {
                items: known
                    .into_iter()
                    .map(|items| Tuple { items })
                    .collect::<Vec<_>>(),
                is_frozen: false,
            };
            Ok(known.map(set))
        }
    )
    .keeps(&["paths"]),
    flow!(
        "gateway.session_ingress_media:release_admission_media",
        |call| async {
            let store = Live::argument(call, "store");
            let named = json!({"admission_id": store.given("admission_id")});
            let Some(row) = store.make_named("admissions.get", (), named).await? else {
                return Ok(0);
            };
            if !is_word(&row.field("status").await?, "terminal") {
                return Ok(0);
            }
            let payload = payload_of(&row).await?;
            let is_api = object(&payload, "api_turn_v1").filter(|turn| !turn.is_empty());
            if let Some(turn) = is_api {
                let is_large = turn.get("media").is_some_and(is_true)
                    || turn.get("history").is_some_and(Value::is_array)
                    || own(&store, "carries_audio")
                        .call("", [row.part("payload").await?])
                        .await?;
                if is_large {
                    let compact = "gateway.session_api_media:compact_settled_api_payloads";
                    let known = (&store, store.given("admission_id"));
                    store.function::<Value>(compact, known).await?;
                }
            }
            let release = own(&store, "release_unheld_media");
            let mut count: i64 = release.call("", (&store, all_files(&payload))).await?;
            let id: Value = row.field("request_id").await?;
            let named = own(&store, "hosted_document_references");
            let named: Vec<Value> = named.call("", (id, row.part("payload").await?)).await?;
            count += release.call::<i64>("", (&store, named)).await?;
            Ok(count
                + own(&store, "sweep_settled_media")
                    .call::<i64>("", [&store])
                    .await?)
        }
    ),
    flow!(
        "gateway.session_ingress_media:sweep_settled_media",
        |call| async {
            let store = Live::argument(call, "store");
            let now = now(&store, call.get("now").flatten()).await?;
            let key: Value = store.field("scope.hermes_home_key").await?;
            let last = own(&store, "_last_sweep");
            if now - last.call::<f64>("get", (&key, 0)).await? < HOUR {
                return Ok(0);
            }
            last.put("", key, now).await?;
            let end = now - most_age(&store).await?;
            let rows = store.part_of("admissions.settled_media", ()).await?;
            let rows: Vec<Items<Value>> = store.function("builtins:list", [rows]).await?;
            let stale = with_files(move || {
                let mut stale = Map::new();
                for file in rows.into_iter().flat_map(|row| row.0) {
                    if let Some(path) = text_of(&file, "path").map(ToOwned::to_owned)
                        && files::changed_at(Path::new(&path)).is_ok_and(|time| time < end)
                    {
                        stale.insert(path, file);
                    }
                }
                stale
            });
            let stale = stale.await?;
            let mut count = 0;
            if !stale.is_empty() {
                let list: Vec<_> = stale.values().collect();
                let named = json!({"retain_history": false});
                let release = own(&store, "release_unheld_media");
                count = release.call_named("", (&store, list), named).await?;
            }
            let names: Vec<_> = stale.keys().collect();
            let named = json!({"settled": names});
            let rest = own(&store, "_sweep_unadmitted_media");
            Ok(count + rest.call_named::<i64>("", (&store, end), named).await?)
        }
    ),
    flow!(
        "gateway.session_ingress_media:_sweep_unadmitted_media",
        |call, cutoff: f64| async {
            let store = Live::argument(call, "store");
            if !is_own_profile(&store).await? {
                return Ok(0);
            }
            let settled = store.given("settled");
            let settled: HashSet<String> = store
                .function("builtins:set", [settled])
                .await
                .map(|set: Set<String>| set.items.into_iter().collect())?;
            let HermesPath { path: root } = own(&store, "native_inputs_store").call("", ()).await?;
            let orphans = with_files(move || {
                // Without links, or this could be the folder of another profile.
                if resolve(&root) != root {
                    return Vec::new();
                }
                let is_lost = |path: &PathBuf| {
                    !settled.contains(&*path.to_string_lossy())
                        && is_sum(folder_name(path))
                        && !is_api_image(name(path))
                        && files::changed_at(path).is_ok_and(|time| time < cutoff)
                };
                files::two_levels(&root)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(is_lost)
                    .collect()
            });
            let orphans: Vec<_> = orphans
                .await?
                .iter()
                .map(|path| reference(&path.to_string_lossy()))
                .collect();
            if orphans.is_empty() {
                return Ok(0);
            }
            own(&store, "release_unheld_media")
                .call("", (&store, orphans))
                .await
        }
    )
    .keeps(&["settled"]),
    flow!(
        "gateway.session_ingress_media:collect_unheld_api_images",
        |call| async {
            let store = Live::argument(call, "store");
            if !is_own_profile(&store).await? {
                let place = store.part("scope").await?;
                let place: Value = store
                    .function("persistence_assembly:store_location", [place])
                    .await?;
                let place = shown(&place);
                tracing::warn!(
                    "Skipped retained API image collection: {place} is not the active profile store"
                );
                return Ok(0);
            }
            let root = root_of(&store).await?;
            let images = with_files(move || {
                let is_image = |path: &PathBuf| {
                    // The name that Hermes gave to the picture: a part of its check sum.
                    let (name, sum) = (name(path), folder_name(path));
                    is_api_image(name) && name.get(4..36).is_some_and(|part| sum.starts_with(part))
                };
                files::two_levels(&root)
                    .map(|all| all.into_iter().filter(is_image).collect::<Vec<_>>())
            });
            let images = images.await?.map_err(|error| file_error(&error))?;
            let images: Vec<_> = images
                .iter()
                .map(|path| reference(&path.to_string_lossy()))
                .collect();
            match own(&store, "release_unheld_media")
                .call("", (&store, images))
                .await
            {
                Err(error)
                    if is_store_failure(&error)
                        || is_a(&store, &error, &["sqlite3:DatabaseError"]).await? =>
                {
                    // The caller finished its own work already, so this must not stop it.
                    tracing::error!(
                        "API image collection failed; files stay for the next sweep: {}",
                        error.text()
                    );
                    Ok(0)
                }
                done => done,
            }
        }
    ),
    flow!(
        "gateway.session_ingress_media:_collectable",
        |call, references: Items<Value>, root: HermesPath| async {
            with_files(move || collectable(references.0, &root.path)).await
        }
    ),
    flow!(
        "gateway.session_ingress_media:_unlink_unheld",
        |call, references: Items<Value>, identities: Set<Tuple<(u64, u64)>>| async {
            let near = Live::argument(call, "touched");
            let held = near.given("held");
            let held: Vec<String> = near.function("builtins:list", [held]).await?;
            let known = identities
                .items
                .into_iter()
                .map(|file| file.items)
                .collect();
            delete(&near, references.0, &held, &known).await
        }
    )
    .keeps(&["held", "touched"]),
    flow!(
        "gateway.session_ingress_media:release_unheld_media",
        |call| async {
            let store = Live::argument(call, "store");
            let list = match Live::optional(call, "references") {
                Some(list) => store.function("builtins:list", [list]).await?,
                None => Vec::new(),
            };
            let with_history = call.get("retain_history").unwrap_or(true);
            release(&store, list, with_history).await
        }
    ),
];

fn name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

/// The name of the folder of a file. In the store it is the check sum of the bytes.
fn folder_name(path: &Path) -> &str {
    path.parent().map_or("", name)
}

fn is_sum(text: &str) -> bool {
    text.len() == 64 && is_hex(text)
}

fn is_hex(text: &str) -> bool {
    text.bytes()
        .all(|letter| matches!(letter, b'0'..=b'9' | b'a'..=b'f'))
}

/// A picture of the HTTP API, such as `api_0a….png`.
fn is_api_image(name: &str) -> bool {
    let parts = name
        .strip_prefix("api_")
        .and_then(|name| name.split_once('.'));
    parts.is_some_and(|(sum, kind)| {
        sum.len() == 32 && is_hex(sum) && ["png", "jpg", "gif", "webp"].contains(&kind)
    })
}

/// The documents that the text of a shared room names.
fn documents(text: &str, root: &Path) -> Vec<Value> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| pattern(DOCUMENT_LINE));
    let named = LINE.captures_iter(text).filter_map(|found| found.get(1));
    named
        .filter(|found| {
            let path = path_of(found.as_str());
            path.is_absolute()
                && path.parent().and_then(Path::parent) == Some(root)
                && is_sum(folder_name(&path))
                && !is_api_image(name(&path))
        })
        .map(|found| reference(found.as_str()))
        .collect()
}

/// Whether the store belongs to the profile of this process. The files of another profile have another owner.
async fn is_own_profile(store: &Live<'_>) -> Step<bool> {
    let own: HermesPath = store.field("scope.profile_dir").await?;
    let home: HermesPath = store
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    with_files(move || resolve(&home.path) == own.path).await
}

/// The files that are really in the store.
fn collectable(list: Vec<Value>, root: &Path) -> Vec<Value> {
    let is_there = |file: &Value| {
        let path = path_of(text_of(file, "path").unwrap_or_default());
        path.parent().and_then(Path::parent) == Some(root)
            && Some(folder_name(&path)) == text_of(file, "sha256")
            && path.exists()
    };
    list.into_iter().filter(is_there).collect()
}

/// The files on the disk that must stay. `None` is a file that cannot be checked, and then all must stay.
fn identities(paths: &[String], root: &Path) -> Option<HashSet<(u64, u64)>> {
    let known = |path: &String| {
        let path = path_of(path);
        let folder = path.parent()?;
        let is_own = folder.parent() == Some(root) && resolve(folder) == folder;
        is_own.then(|| files::identity(&path).ok())?
    };
    paths.iter().map(known).collect()
}

/// Deletes each file that nobody uses, and counts them.
async fn delete(
    near: &Live<'_>,
    list: Vec<Value>,
    held: &[String],
    known: &HashSet<(u64, u64)>,
) -> Step<usize> {
    let mut count = 0;
    for file in list {
        let name = text_of(&file, "path").unwrap_or_default().to_owned();
        if held.contains(&name) {
            continue;
        }
        let path = path_of(&name);
        let work = async {
            if is_in_use(near, near, &name).await? {
                return Ok(false);
            }
            let (path, known) = (path.clone(), known.clone());
            with_files(move || {
                let is_free = path
                    .parent()
                    .is_some_and(|folder| resolve(folder) == folder)
                    && files::identity(&path).is_ok_and(|file| !known.contains(&file));
                is_free && fs::remove_file(path).is_ok()
            })
            .await
        };
        if own(near, "_lease_lock").hold("", work).await? {
            count += 1;
            with_files(move || {
                // The folder can have another file with the same bytes. Then it stays.
                path.parent().map(fs::remove_dir)
            })
            .await?;
        }
    }
    Ok(count)
}

async fn release(store: &Live<'_>, list: Vec<Value>, with_history: bool) -> Step<usize> {
    let root = root_of(store).await?;
    let list = {
        let root = root.clone();
        with_files(move || collectable(list, &root)).await?
    };
    if list.is_empty() {
        return Ok(0);
    }
    // A message that comes in now writes its files into this set.
    let touched = new_set(store).await?;
    let id: Value = store.function("builtins:id", [&touched]).await?;
    let (lock, running) = (own(store, "_lease_lock"), own(store, "_releases"));
    lock.hold("", running.put("", &id, &touched)).await?;
    let done = release_marked(store, list, with_history, root, &touched).await;
    lock.hold("", running.call::<()>("__delitem__", [id]))
        .await?;
    done
}

async fn release_marked(
    store: &Live<'_>,
    mut list: Vec<Value>,
    with_history: bool,
    root: PathBuf,
    touched: &Live<'_>,
) -> Step<usize> {
    let mut newest = json!(0);
    if with_history {
        let known = store
            .part_of("admissions.history_mentions", [&list])
            .await?;
        newest = known.value(0).await?;
        let seen = known.item(1).await?;
        let seen: Vec<String> = store.function("builtins:list", [seen]).await?;
        list.retain(|file| {
            text_of(file, "path").is_none_or(|path| !seen.iter().any(|seen| seen == path))
        });
        if list.is_empty() {
            return Ok(0);
        }
    }
    let named = json!({
        "after_id": newest, "retain_history": with_history, "media_root": root.to_string_lossy(),
    });
    let found = store
        .part_of_named("admissions.unheld_media", [&list], named)
        .await?;
    let (free, held) = (found.child("candidates").await?, found.child("held").await?);
    let free: Vec<Value> = store.function("builtins:list", [free]).await?;
    let held: Vec<String> = store.function("builtins:list", [held]).await?;
    let paths = held.clone();
    match with_files(move || identities(&paths, &root)).await? {
        Some(known) => delete(touched, free, &held, &known).await,
        None => Ok(0),
    }
}
