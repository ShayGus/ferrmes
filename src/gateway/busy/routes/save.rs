//! The writes of the routes: all of them at once, or one chat after a turn. The numbers of the writes keep an old write
//! from going over a new one.

use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

use super::{
    Numbered, NumberedRows, Rows,
    changes::{Candidate, Plan},
    entry_of,
};
use crate::gateway::{
    busy::{Step, made},
    commands::step::except,
    python::{is_true, json_dumps, parse, quoted},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Plain, Tuple},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._save",
        |call| async {
            let this = Live::argument(call, "self");
            let save = this.part_of("_snapshot_routing_locked", ()).await?;
            super::persist(&this, &save).await.map(drop)
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._snapshot_routing_locked",
        |call| async {
            let this = Live::argument(call, "self");
            this.call::<Value>("_reconcile_recovered_routing_locked", ())
                .await?;
            this.part_of("_routing_save_locked", ()).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._routing_save_locked",
        |call, replaced: Tuple<Vec<String>>| async {
            let this = Live::argument(call, "self");
            for key in replaced.items {
                this.call::<Value>("_state.bump_key_revision_locked", [key])
                    .await?;
            }
            let rows = this.part_of("_routing_data_locked", ()).await?;
            let number: i64 = this
                .call("_state.next_full_snapshot_generation_locked", ())
                .await?;
            Ok(Tuple {
                items: (rows, number),
            })
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._routing_data_locked",
        |call| async { rows(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._persist_routing_data",
        |call, data: Plain, generation: i64| async {
            let this = Live::argument(call, "self");
            let Value::Object(rows) = data.0 else {
                return Err(HermesError::new(
                    "builtins:TypeError",
                    "the routes are not a dictionary",
                ));
            };
            let state = this.part("_state").await?;
            state
                .hold("save_lock", write_all(&this, &state, rows, generation))
                .await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._write_routing_mirror",
        |call, data: Value, db_saved: bool| async {
            let saved = Live::argument(call, "self")
                .call::<Value>("_save_sessions_json", [data])
                .await;
            match except(saved)? {
                Err(error) if !db_saved => Err(error),
                Err(error) => {
                    // The database has all routes already.
                    let error = error.text();
                    tracing::warn!(
                        "gateway.session: sessions.json mirror save failed after state.db commit: {error}"
                    );
                    Ok(())
                }
                Ok(_) => Ok(()),
            }
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._save_sessions_json",
        |call, data: Rows| async {
            let this = Live::argument(call, "self");
            let mut file = Rows::new();
            let text: Value = own(&this, "_SESSIONS_JSON_README").field("").await?;
            file.insert("_README".to_owned(), text);
            file.extend(data);
            write_file(&this, &file).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._save_entries",
        |call| async {
            let this = Live::argument(call, "self");
            let save = this
                .hold("_lock", this.part_of("_snapshot_routing_locked", ()))
                .await?;
            super::persist(&this, &save).await.map(drop)
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._save_entry",
        |call,
         session_key: String,
         entry_data: Option<Plain>,
         lock_held: bool,
         revision: Option<i64>| async {
            let one = One {
                key: session_key,
                row: entry_data.map(|row| row.0),
                is_locked: lock_held,
            };
            write_one(&Live::argument(call, "self"), &one, revision).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._publish_route_locked",
        |call, entry_json: String| async {
            let this = Live::argument(call, "self");
            publish(&this, &this.given("entry"), &entry_json).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin.publish_external_route",
        |call| async {
            let this = Live::argument(call, "self");
            let entry = this.given("entry");
            let text = text_of(&row_of(&entry).await?)?;
            let work = async {
                let known = (&entry, &text);
                this.call::<Value>("_publish_route_locked", known)
                    .await
                    .map(drop)
            };
            this.hold("_lock", work).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._persist_entry_candidate",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            let (prepare, publish) = (this.given("prepare_locked"), this.given("publish_locked"));
            candidate(&this, &session_key, &Candidate::Python { prepare, publish }).await
        }
    ),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_persistence:{name}"))
}

fn text_of(row: &Value) -> Step<String> {
    json_dumps(row).map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))
}

async fn row_of(entry: &Live<'_>) -> Step<Value> {
    let Plain(row) = entry.call("to_dict", ()).await?;
    Ok(row)
}

/// All rows that a full write has: first those of apps that are not there yet, then the routes in memory.
async fn rows(this: &Live<'_>) -> Step<Rows> {
    let mut rows: Rows = this.field("_unparsed_routes").await?;
    let entries = this.part("_entries").await?;
    let list = made("builtins:list", &[entries.part_of("values", ()).await?]);
    let to_dict = made("operator:methodcaller", &["to_dict"]);
    let list = made("builtins:map", &(to_dict, list));
    let pairs = made("builtins:zip", &(&entries, list));
    let live: Rows = this.function("builtins:dict", [pairs]).await?;
    rows.extend(live);
    Ok(rows)
}

/// Writes the file with the routes, all or nothing. Only the person can read it.
pub(super) async fn write_file(this: &Live<'_>, rows: &Rows) -> Step<()> {
    let folder = this.part("sessions_dir").await?;
    let path = this
        .other("operator:truediv")
        .part_of("", (folder, "sessions.json"))
        .await?;
    let write = own(this, "atomic_json_write");
    write
        .call_named::<Value>("", (path, rows), json!({"mode": 0o600}))
        .await
        .map(drop)
}

async fn numbered(state: &Live<'_>, name: &str) -> Step<BTreeMap<String, (i64, String)>> {
    let rows: NumberedRows = state.field(name).await?;
    Ok(rows
        .0
        .into_iter()
        .map(|(key, row)| (key, row.items))
        .collect())
}

fn read(text: &str) -> Step<Value> {
    parse(text)
        .map_err(|_| HermesError::new("builtins:ValueError", "a route in memory is not JSON"))
}

/// A full write, while it runs.
struct Write<'w, 'a> {
    this: &'w Live<'a>,
    state: &'w Live<'a>,
    rows: Rows,
    number: i64,
    /// The numbers of the newer rows that the database and the file have already.
    in_database: BTreeMap<String, i64>,
    in_file: BTreeMap<String, i64>,
    store: Option<Live<'a>>,
    is_saved: bool,
    has_failed: bool,
    has_file: bool,
}

/// Writes all routes. The answer is `false` when the database did not take all of it, so that a later call tries again.
/// The caller holds the lock of the writes.
async fn write_all(this: &Live<'_>, state: &Live<'_>, rows: Rows, number: i64) -> Step<bool> {
    if number <= state.field("persisted_routing_generation").await? {
        return Ok(true);
    }
    let mut write = Write {
        this,
        state,
        rows,
        number,
        in_database: BTreeMap::new(),
        in_file: BTreeMap::new(),
        store: None,
        is_saved: false,
        has_failed: false,
        has_file: false,
    };
    write.take_newer().await?;
    let is_due: bool = state.call("db_index_replace_allowed", [number]).await?;
    if is_due {
        write.store = this.child("_routing_persistence").await?;
        write.replace().await?;
    }
    write.has_failed = is_due && !write.is_saved;
    write.finish().await?;
    let has_failed = write.has_failed;
    if is_due {
        state
            .call_named::<Value>("mark_db_sync", (), json!({"failed": has_failed}))
            .await?;
    }
    state.set("persisted_routing_generation", number).await?;
    for (key, (known, _)) in numbered(state, "fast_persisted_entries").await? {
        if known <= number {
            state
                .make("fast_persisted_entries.pop", (key, Value::Null))
                .await?;
        }
    }
    Ok(!has_failed)
}

impl Write<'_, '_> {
    /// Takes the rows that came after the snapshot. They have a higher number, so this write must not go over them.
    async fn take_newer(&mut self) -> Step<()> {
        let mut newer: BTreeMap<String, (i64, String)> = BTreeMap::new();
        for source in ["fast_persisted_entries", "key_persistence_fences"] {
            for (key, (number, text)) in numbered(self.state, source).await? {
                let known = newer.get(&key).map_or(0, |(known, _)| *known);
                if number > self.number && number > known {
                    newer.insert(key, (number, text));
                }
            }
        }
        for (key, (number, text)) in newer {
            self.rows.insert(key.clone(), read(&text)?);
            self.in_database.insert(key, number);
        }
        Ok(())
    }

    /// Puts all rows into the database, in one step.
    async fn replace(&mut self) -> Step<()> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        let mut texts = Rows::new();
        for (key, row) in &self.rows {
            texts.insert(key.clone(), json!(text_of(row)?));
        }
        let work = async {
            let scope: String = self.this.call("_routing_scope", ()).await?;
            let named = json!({"routing_scope": scope});
            let gone = store
                .make_named("routing.replace_routing_entries", [texts], named)
                .await?;
            match gone {
                Some(gone) => {
                    store
                        .function::<HashSet<String>>("builtins:list", [gone])
                        .await
                }
                None => Ok(HashSet::new()),
            }
        };
        match except(work.await)? {
            Ok(gone) => {
                self.is_saved = true;
                // A route that the person deleted must not come back from the file at a later start.
                self.rows.retain(|key, _| !gone.contains(key));
            }
            Err(error) => {
                tracing::warn!(
                    "gateway.session: state.db routing save failed: {}",
                    error.text()
                );
            }
        }
        Ok(())
    }

    /// The routes that changed while this write ran.
    async fn late(&self) -> Step<Vec<(String, i64, String)>> {
        let known =
            |list: &BTreeMap<String, i64>, key: &str| list.get(key).copied().unwrap_or(self.number);
        let fences = numbered(self.state, "key_persistence_fences").await?;
        let late = fences.into_iter().filter_map(|(key, (number, text))| {
            let last = known(&self.in_database, &key).max(known(&self.in_file, &key));
            (number > last).then_some((key, number, text))
        });
        Ok(late.collect())
    }

    /// Writes the late routes and the file, until nothing new comes.
    async fn finish(&mut self) -> Step<()> {
        loop {
            let wants_file: Option<Value> = self.this.known_field("_write_sessions_json").await?;
            let wants_file = !self.is_saved || wants_file.is_none_or(|wants| is_true(&wants));
            let late = self.late().await?;
            if late.is_empty() && (self.has_file || !wants_file) {
                return Ok(());
            }
            for (key, number, text) in late {
                self.write_late(&key, number, &text).await?;
                self.rows.insert(key.clone(), read(&text)?);
                self.in_file.insert(key, number);
                self.has_file = false;
            }
            if wants_file && !self.has_file {
                if self.has_failed {
                    // The write of the file can fail too.
                    self.state
                        .call_named::<Value>("mark_db_sync", (), json!({"failed": true}))
                        .await?;
                }
                let known = (&self.rows, self.is_saved);
                self.this
                    .call::<Value>("_write_routing_mirror", known)
                    .await?;
                self.has_file = true;
            }
        }
    }

    async fn write_late(&mut self, key: &str, number: i64, text: &str) -> Step<()> {
        let Some(store) = self.store.as_ref().filter(|_| self.is_saved) else {
            return Ok(());
        };
        let work = async {
            upsert(self.this, store, key, text).await?;
            let row = Tuple {
                items: (number, text),
            };
            self.state.put("fast_persisted_entries", key, row).await
        };
        match except(work.await)? {
            Ok(()) => {
                self.in_database.insert(key.to_owned(), number);
            }
            Err(error) => {
                let error = error.text();
                let name = quoted(key);
                tracing::warn!("gateway.session: routing write-back of {name} failed: {error}");
                self.is_saved = false;
                self.has_failed = true;
                self.has_file = false;
            }
        }
        Ok(())
    }
}

/// Writes one row to the database.
async fn upsert(this: &Live<'_>, store: &Live<'_>, key: &str, text: &str) -> Step<()> {
    let scope: String = this.call("_routing_scope", ()).await?;
    let named = json!({"routing_scope": scope});
    store
        .call_named::<Value>("routing.upsert_routing_entry", (key, text), named)
        .await
        .map(drop)
}

/// The write of one route.
struct One {
    key: String,
    /// A row that is not in memory yet.
    row: Option<Value>,
    is_locked: bool,
}

impl One {
    /// Does the work with the lock of the routes. The caller can hold it already.
    async fn guarded<T>(&self, this: &Live<'_>, work: impl Future<Output = Step<T>>) -> Step<T> {
        if self.is_locked {
            work.await
        } else {
            this.hold("_lock", work).await
        }
    }

    async fn number(&self, state: &Live<'_>) -> Step<Option<i64>> {
        state.call("key_revisions.get", [&self.key]).await
    }
}

/// Writes one route. A newer write of the same chat, or a full write after it, wins.
async fn write_one(this: &Live<'_>, one: &One, number: Option<i64>) -> Step<bool> {
    let known = if let (Some(number), Some(row)) = (number, &one.row) {
        Some((text_of(row)?, number))
    } else {
        let work = async {
            let Some(entry) = entry_of(this, &one.key).await? else {
                return Ok(None);
            };
            let text = match &one.row {
                Some(row) => text_of(row)?,
                None => text_of(&row_of(&entry).await?)?,
            };
            let number: i64 = this
                .call("_state.bump_key_revision_locked", [&one.key])
                .await?;
            Ok(Some((text, number)))
        };
        one.guarded(this, work).await?
    };
    let Some((text, number)) = known else {
        return Ok(false);
    };
    let state = this.part("_state").await?;
    if let Some(store) = this.child("_routing_persistence").await? {
        if one.guarded(this, one.number(&state)).await? != Some(number) {
            return Ok(false);
        }
        let work = one_to_database(this, &state, &store, &one.key, &text, number);
        match except(state.hold("save_lock", work).await)? {
            Ok(is_saved) => return Ok(is_saved),
            Err(error) => {
                let error = error.text();
                tracing::warn!(
                    "gateway.session: single-entry routing save failed for {} ({error}); falling back to full \
                     index rewrite",
                    quoted(&one.key)
                );
            }
        }
    }
    let Some(row) = &one.row else {
        this.call::<Value>("_save_entries", ()).await?;
        return Ok(true);
    };
    let work = async {
        if one
            .number(&state)
            .await?
            .is_some_and(|known| known != number)
        {
            return Ok(None);
        }
        let Plain(rows) = this.call("_routing_data_locked", ()).await?;
        let last: i64 = state.field("last_full_snapshot_generation").await?;
        state
            .set("last_full_snapshot_generation", last.max(number))
            .await?;
        Ok(Some(rows))
    };
    let Some(mut rows) = one.guarded(this, work).await? else {
        return Ok(false);
    };
    rows[&one.key] = row.clone();
    this.call::<Value>("_persist_routing_data", (rows, number))
        .await?;
    Ok(true)
}

/// Puts one route into the database. The caller holds the lock of the writes.
async fn one_to_database(
    this: &Live<'_>,
    state: &Live<'_>,
    store: &Live<'_>,
    key: &str,
    text: &str,
    number: i64,
) -> Step<bool> {
    if state.field::<i64>("persisted_routing_generation").await? >= number {
        return Ok(false);
    }
    let of = async |table: &str| {
        state
            .call::<Option<Numbered>>(&format!("{table}.get"), [key])
            .await
    };
    if of("fast_persisted_entries")
        .await?
        .is_some_and(|known| known.items.0 >= number)
    {
        return Ok(false);
    }
    if of("key_persistence_fences")
        .await?
        .is_some_and(|known| known.items.0 > number)
    {
        return Ok(false);
    }
    upsert(this, store, key, text).await?;
    let row = Tuple {
        items: (number, text),
    };
    state.put("fast_persisted_entries", key, row).await?;
    let mut last = number;
    // Another part of Hermes can change the route in the database at the same time. Its row must win.
    while let Some(newer) = of("key_persistence_fences")
        .await?
        .filter(|newer| newer.items.0 > last)
    {
        upsert(this, store, key, &newer.items.1).await?;
        state.put("fast_persisted_entries", key, &newer).await?;
        last = newer.items.0;
    }
    Ok(last == number)
}

/// Puts a route into memory, with a number that no older write can go over.
async fn publish(this: &Live<'_>, entry: &Live<'_>, text: &str) -> Step<i64> {
    let key: String = entry.field("session_key").await?;
    this.put("_entries", &key, entry).await?;
    this.call("_state.fence_route_locked", (key, text)).await
}

/// Writes a changed route to the database first, and changes it in memory only after that. Another write of the same
/// chat in between starts it again.
pub(super) async fn candidate<'a>(
    this: &Live<'a>,
    key: &str,
    change: &Candidate<'a>,
) -> Step<bool> {
    let lock = this.part_of("_state.key_write_lock", [key]).await?;
    let work = async {
        this.call::<Value>("_ensure_loaded", ()).await?;
        loop {
            let first = async {
                let Some(entry) = entry_of(this, key).await? else {
                    return Ok(Err(false));
                };
                Ok(match change.prepare(&entry).await? {
                    Plan::Stop => Err(false),
                    Plan::Same => Err(true),
                    Plan::Write(row, state) => {
                        let number: i64 =
                            this.call("_state.bump_key_revision_locked", [key]).await?;
                        Ok((entry, row, state, number))
                    }
                })
            };
            let (entry, row, state, number) = match this.hold("_lock", first).await? {
                Ok(plan) => plan,
                Err(answer) => return Ok(answer),
            };
            let named = json!({"entry_data": row, "revision": number});
            let is_saved: Value = this.call_named("_save_entry", [key], named).await?;
            let second = async {
                let Some(now) = entry_of(this, key).await? else {
                    return Ok(Some(false));
                };
                if !now.same(&entry).await? {
                    return Ok(Some(false));
                }
                let index = this.part("_state").await?;
                let last: Option<i64> = index.call("key_revisions.get", [key]).await?;
                if is_saved == json!(false)
                    || last != Some(number)
                    || index.field::<i64>("last_full_snapshot_generation").await? > number
                    || index.field::<i64>("persisted_routing_generation").await? > number
                {
                    return Ok(None);
                }
                change.publish(&now, state).await.map(Some)
            };
            if let Some(answer) = this.hold("_lock", second).await? {
                return Ok(answer);
            }
        }
    };
    lock.hold("", work).await
}
