//! What goes when chats are deleted, and the work that archives and deletes old chats by itself: `session_retention`.

use std::{
    fs, io,
    path::{Path, PathBuf, absolute},
};

use indexmap::IndexMap;
use serde_json::{Value, json};

use crate::{
    files::resolve,
    loose::Items,
    python::{number, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::inner,
        values::{AnyPath, HermesPath, Tuple},
    },
    step::{Step, except},
};

macro_rules! here {
    ($name:literal) => {
        concat!("session_retention:", $name)
    };
}

const DAY: f64 = 86400.0;

pub const RULES: &[Rule] = &[
    inner!(
        here!("emit_session_deleted"),
        |call, store_home: AnyPath| async {
            let ids: Option<Items<Value>> = call.get("deleted_ids").flatten();
            let ids = ids.map_or_default(Items::into_vec);
            let told = Told {
                reason: call.get("reason").unwrap_or_default(),
                primary: call.get("primary").flatten(),
                folder: call.get::<Option<AnyPath>>("sessions_dir").flatten(),
            };
            tell(&near(call), &store_home.0, ids, told).await
        }
    ),
    inner!(
        here!("collect_retired_media"),
        |call, store_home: AnyPath| async {
            collect(&Live::argument(call, "store"), &store_home.0).await
        }
    ),
    inner!(
        here!("collect_retired_spillover"),
        |call, store_home: AnyPath| async {
            collect_archives(&Live::argument(call, "store"), &store_home.0).await
        }
    ),
    inner!(
        here!("after_sessions_removed"),
        |call, store_home: AnyPath| async {
            let ids: Items<Value> = call.get("removed_ids").unwrap_or(Items::List(Vec::new()));
            let told = Told {
                reason: call.get("reason").unwrap_or_default(),
                primary: call.get("primary").flatten(),
                folder: call.get::<Option<AnyPath>>("sessions_dir").flatten(),
            };
            after(
                &Live::argument(call, "store"),
                &store_home.0,
                ids.into_vec(),
                told,
            )
            .await
        }
    ),
    inner!(here!("run_auto_archive"), |call| async {
        let days: Value = call.get("idle_days").unwrap_or_else(|| 3.into());
        let hours: f64 = call.get("min_interval_hours").unwrap_or(24.0);
        let keep: bool = call.get("exclude_pinned").unwrap_or(true);
        let store = Live::argument(call, "store");
        let mut result = json!({"skipped": false, "archived": 0});
        let done = archive(&store, &days, hours, keep, &mut result).await;
        if let Err(error) = except(done)? {
            log(
                &store,
                "warning",
                ("state.db auto-archive failed: %s", &error),
            )
            .await?;
            result["error"] = error.text().into();
        }
        Ok(result)
    }),
    inner!(
        here!("run_auto_prune_and_vacuum"),
        |call, store_home: AnyPath, media_root: Value| async {
            let store = Live::argument(call, "store");
            let mut result = json!({"skipped": false, "pruned": 0, "reaped_open_empty": 0, "closed": 0, "vacuumed": false});
            let days: Value = call.get("retention_days").unwrap_or_else(|| 90.into());
            let Some(keep) = number(&days).filter(|days| *days >= 0.0) else {
                // Such a number would mean each chat that ended.
                let text = "state.db auto-maintenance skipped: sessions.retention_days=%r is outside the allowed range (a \
                        whole number of days >= 0); set sessions.auto_prune: false to disable pruning";
                log(&store, "warning", (text, &days)).await?;
                result["skipped"] = true.into();
                return Ok(result);
            };
            let admin = match Live::optional(call, "admin") {
                Some(admin)
                    if !admin
                        .is_one_of(&["persistence.core.admin:AdminUnsupported"])
                        .await? =>
                {
                    Some(admin)
                }
                _ => None,
            };
            // Another program that has the lock does this work now.
            let lock = match &admin {
                Some(admin) => match admin.make("try_acquire_auto_maintenance_lock", ()).await? {
                    Some(lock) => Some((admin, lock)),
                    None => {
                        result["skipped"] = true.into();
                        return Ok(result);
                    }
                },
                None => None,
            };
            let work = Prune {
                store: &store,
                admin: admin.as_ref(),
                home: &store_home.0,
                folder: call.get::<Option<AnyPath>>("sessions_dir").flatten(),
                media: media_root,
                days,
                keep,
                hours: call.get("min_interval_hours").unwrap_or(24.0),
                is_vacuum: call.get("vacuum").unwrap_or(true),
                vacuum_days: call.get("min_vacuum_interval_days").unwrap_or(30.0),
                free: call.get("min_vacuum_freelist_ratio"),
            };
            let done = work.run(&mut result).await;
            let done = match done {
                Err(error) if !error.is_cancel() => {
                    // Hermes starts also when this work fails.
                    let told = log(
                        &store,
                        "warning",
                        ("state.db auto-maintenance failed: %s", &error),
                    )
                    .await;
                    result["error"] = error.text().into();
                    told
                }
                done => done,
            };
            if let Some((admin, lock)) = lock {
                admin
                    .call::<Value>("release_auto_maintenance_lock", [&lock])
                    .await?;
            }
            done.map(|()| result)
        }
    ),
];

fn near(call: &crate::rules::Call) -> Live<'_> {
    Live::name(call, here!("logger"))
}

async fn log(near: &Live<'_>, level: &str, args: impl serde::Serialize) -> Step<()> {
    near.other(here!("logger"))
        .call::<Value>(level, args)
        .await
        .map(drop)
}

/// What the plug-ins learn about a delete.
struct Told {
    reason: String,
    primary: Option<Value>,
    /// The folder with the files of the chats.
    folder: Option<AnyPath>,
}

/// Tells the plug-ins of the profile that has the store. A plug-in that fails never stops the delete.
async fn tell(near: &Live<'_>, home: &Path, ids: Vec<Value>, told: Told) -> Step<()> {
    let mut ids: Vec<String> = ids
        .into_iter()
        .filter_map(|id| id.as_str().map(str::to_owned))
        .filter(|id| !id.is_empty())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(());
    }
    let done = tell_plugins(near, home, &ids, told).await;
    if let Err(error) = except(done)? {
        let named = json!({"exc_info": error});
        let text = "on_session_delete dispatch failed";
        near.other(here!("logger"))
            .call_named::<Value>("warning", [text], named)
            .await?;
    }
    Ok(())
}

async fn tell_plugins(near: &Live<'_>, home: &Path, ids: &[String], told: Told) -> Step<()> {
    let home = absolute(home).unwrap_or_else(|_| home.to_owned());
    let text = home.to_string_lossy();
    let profile: Value = near
        .function("hermes_constants:profile_name_for_home", [&text])
        .await?;
    let primary = told
        .primary
        .filter(|id| ids.iter().any(|known| id == known));
    let mut named = json!({
        "session_id": primary.unwrap_or_else(|| ids[0].as_str().into()), "reason": told.reason, "profile": profile,
    });
    if ids.len() > 1 {
        named["deleted_ids"] = json!(ids);
    }
    if let Some(folder) = told.folder {
        named["sessions_dir"] = folder.0.to_string_lossy().into();
    }
    let now: AnyPath = near
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    let change = if !profile.is_null() && resolve(&home) != resolve(&now.0) {
        near.other("hermes_constants:set_hermes_home_override")
            .make("", [&text])
            .await?
    } else {
        None
    };
    let hook = near.other("hermes_cli.lifecycle:invoke_hook");
    let done = hook
        .call_named::<Value>("", ["on_session_delete"], named)
        .await;
    if let Some(change) = change {
        near.function::<Value>("hermes_constants:reset_hermes_home_override", [change])
            .await?;
    }
    done.map(drop)
}

/// What a delete does after it is stored: the plug-ins, the pictures and the long results that no chat has now, and
/// the files of the chats. The files go in each case, because they can have secrets in them.
async fn after(store: &Live<'_>, home: &Path, ids: Vec<Value>, told: Told) -> Step<()> {
    let folder = told.folder.as_ref().map(|folder| HermesPath {
        path: folder.0.clone(),
    });
    let work = async {
        tell(store, home, ids.clone(), told).await?;
        store
            .function::<Value>(
                here!("collect_retired_media"),
                (store, HermesPath { path: home.into() }),
            )
            .await
    };
    let done = work.await;
    if !ids.is_empty() {
        store
            .function::<Value>(here!("remove_session_files"), (folder, ids))
            .await?;
    }
    done.map(drop)
}

/// Deletes the long results that no message names now.
async fn collect_archives(store: &Live<'_>, home: &Path) -> Step<()> {
    let store = store.part("admissions").await?;
    let rows: Items<Items<String>> = store.call("retired_candidates", ["spillover"]).await?;
    let mut folders: IndexMap<&str, Vec<(String, String)>> = IndexMap::new();
    for row in rows.into_vec() {
        let Ok([key, name]) = <[String; 2]>::try_from(row.into_vec()) else {
            continue;
        };
        // The originals of the results that a chat has in a short form are in a folder of their own.
        let (folder, name) = match name.strip_prefix("cache/pruned/") {
            Some(name) => ("cache/pruned", name.to_owned()),
            None => ("cache/spillover", name),
        };
        folders.entry(folder).or_default().push((key, name));
    }
    let mut done = Vec::new();
    for (folder, rows) in folders {
        let folder = home.join(folder);
        let path = HermesPath {
            path: folder.clone(),
        };
        let named: Option<Items<String>> = store
            .function("tools.results:referenced_spillover_names", [path])
            .await?;
        // Nobody knows which files a message names, so all of them stay.
        let Some(named) = named else { continue };
        let named = named.into_vec();
        for (key, name) in rows {
            // A file that cannot go now is a candidate again the next time.
            if named.contains(&name) || is_gone(fs::remove_file(folder.join(&name))) {
                done.push(key);
            }
        }
    }
    if !done.is_empty() {
        store
            .call::<Value>("drop_retired_candidates", [done])
            .await?;
    }
    Ok(())
}

fn is_gone(done: io::Result<()>) -> bool {
    done.or_else(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(error)
        }
    })
    .is_ok()
}

/// Lets the pictures and the files go that no chat has now.
async fn collect(store: &Live<'_>, home: &Path) -> Step<()> {
    let home = HermesPath { path: home.into() };
    store
        .function::<Value>(here!("collect_retired_spillover"), (store, home))
        .await?;
    let list = store.part("admissions").await?;
    let rows: Items<Items<Value>> = list.call("retired_candidates", ["media"]).await?;
    let rows: Vec<_> = rows.into_vec().into_iter().map(Items::into_vec).collect();
    if rows.is_empty() {
        return Ok(());
    }
    let files: Vec<_> = rows.iter().filter_map(|row| row.get(1)).collect();
    let release = "gateway.session_ingress_media:release_unheld_media";
    store.function::<Value>(release, (store, files)).await?;
    let is_there = |row: &&Vec<Value>| {
        let path = row.get(1).and_then(|file| file["path"].as_str());
        path.is_some_and(|path| PathBuf::from(path).exists())
    };
    let gone: Vec<_> = rows
        .iter()
        .filter(|row| !is_there(row))
        .filter_map(|row| row.first())
        .collect();
    if !gone.is_empty() {
        list.call::<Value>("drop_retired_candidates", [gone])
            .await?;
    }
    Ok(())
}

async fn now(near: &Live<'_>) -> Step<f64> {
    near.function(here!("time.time"), ()).await
}

/// Tells the guard of the start that long work with the disk begins. Without this it takes the work for a standstill.
async fn progress(near: &Live<'_>, phase: &str) -> Step<()> {
    let report = near.other(here!("report_startup_progress"));
    report
        .call_named::<Value>("", [900.0], json!({"phase": phase}))
        .await
        .map(drop)
}

/// How many seconds ago a stored time was. A damaged time is as no time.
async fn since(state: &Live<'_>, name: &str, now: f64) -> Step<Option<f64>> {
    let time: Value = state.call("get", [name]).await?;
    Ok(number(&time)
        .filter(|_| crate::python::is_true(&time))
        .map(|time| now - time))
}

/// Hides the chats that nobody used for some days. A new message shows such a chat again.
async fn archive(
    store: &Live<'_>,
    days: &Value,
    hours: f64,
    keep: bool,
    result: &mut Value,
) -> Step<()> {
    let now = now(store).await?;
    let state = store.part("state_meta").await?;
    let last = since(&state, "last_auto_archive", now).await?;
    #[expect(clippy::float_cmp, reason = "A stored zero is no time")]
    let last = last.filter(|last| *last != now);
    if last.is_some_and(|last| last < hours * 3600.0) {
        result["skipped"] = true.into();
        return Ok(());
    }
    progress(store, "state_db_auto_archive").await?;
    let work = store.part("maintenance").await?;
    let ids: Vec<Value> = if days.is_null() {
        Vec::new()
    } else {
        let named = json!({"exclude_pinned": keep});
        let ids: Items<Value> = work
            .call_named("list_idle_archive_candidates", [days], named)
            .await?;
        ids.into_vec()
    };
    for id in &ids {
        work.call::<Value>("auto_archive_lineage", [id]).await?;
    }
    result["archived"] = ids.len().into();
    state
        .call::<Value>("set", ("last_auto_archive", str_of(&now.into())))
        .await?;
    if !ids.is_empty() {
        let text = "state.db auto-archive: archived %d session(s) idle >= %s days";
        log(store, "info", (text, ids.len(), days)).await?;
    }
    Ok(())
}

/// The work that deletes old chats at the start of Hermes.
struct Prune<'w, 'a> {
    store: &'w Live<'a>,
    /// The database file itself. Some stores have none.
    admin: Option<&'w Live<'a>>,
    home: &'w Path,
    folder: Option<AnyPath>,
    media: Value,
    days: Value,
    keep: f64,
    hours: f64,
    is_vacuum: bool,
    vacuum_days: f64,
    /// The part of the file that must be free before Hermes writes it again.
    free: Option<f64>,
}

impl Prune<'_, '_> {
    async fn run(&self, result: &mut Value) -> Step<()> {
        let store = self.store;
        let now = now(store).await?;
        let state = store.part("state_meta").await?;
        let last = since(&state, "last_auto_prune", now).await?;
        if last.is_some_and(|last| last < self.hours * 3600.0) {
            result["skipped"] = true.into();
            return Ok(());
        }
        let work = store.part("maintenance").await?;
        // First the old chats. The chats that get their end below stay for the whole time after it.
        progress(store, "state_db_auto_prune").await?;
        let (pruned, is_whole) = match self.prune(&work).await {
            Ok(done) => done,
            Err(error) => {
                if !error.is_cancel() {
                    result["pruned"] = stored(&error).len().into();
                }
                return Err(error);
            }
        };
        result["pruned"] = pruned.into();
        progress(store, "state_db_auto_open_empty_reap").await?;
        let empty = self.reap(&work).await?;
        result["reaped_open_empty"] = empty.into();
        progress(store, "state_db_auto_sweep").await?;
        // Chats of programs that ended without a word. These are no chats of a running gateway.
        let sources = store.other(here!("AUTO_PRUNE_STALE_OPEN_SOURCES"));
        let named = json!({
            "max_idle_seconds": self.keep * DAY, "sources": sources, "exclude_pinned": true,
            "respect_gateway_heartbeats": false,
        });
        let closed: Items<Value> = work
            .call_named("sweep_orphaned_sessions", (), named)
            .await?;
        let closed = closed.into_vec().len();
        result["closed"] = closed.into();
        let last = since(&state, "last_vacuum", now).await?;
        let is_due = last.is_none_or(|last| last >= self.vacuum_days * DAY);
        if let Some(admin) = self
            .admin
            .filter(|_| self.is_vacuum && pruned + empty > 0 && is_due)
        {
            self.vacuum(admin, &state, now, result).await?;
        }
        if is_whole {
            state
                .call::<Value>("set", ("last_auto_prune", str_of(&now.into())))
                .await?;
        }
        if closed > 0 || pruned > 0 || empty > 0 {
            let text = "state.db auto-maintenance: closed %d stale open session(s), pruned %d session(s) inactive for \
                        %d days%s";
            let end = if result["vacuumed"] == true {
                " + VACUUM"
            } else {
                ""
            };
            log(store, "info", (text, closed, pruned, &self.days, end)).await?;
        }
        Ok(())
    }

    /// `_finish_prune`. An error tells which chats are gone.
    async fn finish(&self, ids: &[Value]) -> Step<()> {
        let home = HermesPath {
            path: self.home.into(),
        };
        let folder = self.folder.as_ref().map(|folder| HermesPath {
            path: folder.0.clone(),
        });
        let named = json!({"reason": "prune", "sessions_dir": folder});
        let after = self.store.other(here!("after_sessions_removed"));
        let done = after
            .call_named::<Value>("", (self.store, home, ids), named)
            .await;
        done.map(drop).map_err(|error| {
            if error.is_cancel() {
                error
            } else {
                error.with("committed_ids", json!(Tuple { items: ids }))
            }
        })
    }

    /// Deletes the chats that are too old. Gives their number, and whether no chat is left for the next time.
    async fn prune(&self, work: &Live<'_>) -> Step<(usize, bool)> {
        let named = json!({
            "older_than_days": self.days, "exclude_active_write_guards": true, "media_root": self.media,
        });
        let done = match work.part_of_named("prune_sessions", (), named).await {
            Ok(done) => done,
            Err(error) => {
                // The store deleted some of them before the error. Nobody can find these again later.
                let ids = stored(&error);
                if !ids.is_empty()
                    && let Err(error) = except(self.finish(&ids).await)?
                {
                    let text = "Cleanup after partial session prune failed: %s";
                    log(self.store, "warning", (text, &error)).await?;
                }
                return Err(error);
            }
        };
        let ids: Items<Value> = done.field("deleted_ids").await?;
        self.finish(&ids.into_vec()).await?;
        let (count, is_open): (usize, bool) =
            (done.field("count").await?, done.field("incomplete").await?);
        Ok((count, !is_open))
    }

    /// Deletes the open chats without a message, which nobody can go on with. An error stops only this step.
    async fn reap(&self, work: &Live<'_>) -> Step<usize> {
        let failed = "state.db stale open-empty reap failed: %s";
        let named = json!({"media_root": self.media});
        let ids: Step<Items<Value>> = work
            .call_named("prune_stale_open_empty_sessions", (), named)
            .await;
        let ids = match except(ids)? {
            Ok(ids) => ids.into_vec(),
            Err(error) => {
                log(self.store, "warning", (failed, &error)).await?;
                stored(&error)
            }
        };
        if !ids.is_empty() {
            let text = "state.db auto-maintenance: deleted %d stale open empty session(s)";
            log(self.store, "info", (text, ids.len())).await?;
            if let Err(error) = except(self.finish(&ids).await)? {
                log(self.store, "warning", (failed, &error)).await?;
            }
        }
        Ok(ids.len())
    }

    /// Writes the database file again without its free pages. Another program that has the file open would lose it, so
    /// then this waits for the next time.
    async fn vacuum(
        &self,
        admin: &Live<'_>,
        state: &Live<'_>,
        now: f64,
        result: &mut Value,
    ) -> Step<()> {
        let ratio: Option<f64> = admin.call("freelist_ratio", ()).await?;
        result["freelist_ratio"] = json!(ratio);
        let holders: Items<Items<Value>> = admin.call("vacuum_blockers", ()).await?;
        let holders = holders.into_vec();
        let most = match self.free {
            Some(most) => most,
            None => {
                admin
                    .other(here!("AUTO_VACUUM_MIN_FREELIST_RATIO"))
                    .field("")
                    .await?
            }
        };
        if !holders.is_empty() {
            result["vacuum_skipped_holders"] = holders.len().into();
            let count = holders.len();
            let first = holders.into_iter().take(3).map(|holder| {
                let parts: Vec<_> = holder.into_vec().iter().map(str_of).collect();
                parts.join(":")
            });
            let text = "state.db auto-maintenance: skipping VACUUM, %d other process(es) hold the store or a WAL \
                        sidecar (%s)";
            return log(
                admin,
                "debug",
                (text, count, first.collect::<Vec<_>>().join(", ")),
            )
            .await;
        }
        if let Some(ratio) = ratio.filter(|ratio| *ratio <= most) {
            let text = "state.db auto-maintenance: skipping VACUUM, only %.1f%% of pages reclaimable (threshold \
                        %.0f%%)";
            return log(admin, "debug", (text, ratio * 100.0, most * 100.0)).await;
        }
        let work = async {
            progress(admin, "state_db_auto_vacuum").await?;
            admin.call::<Value>("vacuum", ()).await?;
            result["vacuumed"] = true.into();
            state
                .call::<Value>("set", ("last_vacuum", str_of(&now.into())))
                .await
        };
        if let Err(error) = except(work.await)? {
            log(admin, "warning", ("state.db VACUUM failed: %s", &error)).await?;
        }
        Ok(())
    }
}

/// The chats that the store deleted before this error.
fn stored(error: &HermesError) -> Vec<Value> {
    let ids: Option<Items<Value>> =
        serde_json::from_value(error.field("committed_ids").clone()).ok();
    ids.map_or_default(Items::into_vec)
}
