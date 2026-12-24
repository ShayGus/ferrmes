//! The start of the routes: from the database, and from the old file for the chats that the database does not have. When
//! the database was away at the start, its rows come later, and the changes of the time between them stay.

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{Rows, changes::Change, entry_of, store_of, stores};
use crate::gateway::{
    busy::Step,
    commands::step::{except, is_a},
    delivery::owner::is_store_failure,
    python::{class_name, equal, is_true, parse, quoted},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Plain, Tuple},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_persistence:_with_platform",
        &[],
        |call, data: Rows, name: Value| { with_app(data, &name)? }
    ),
    flow!(
        "gateway.session_persistence:_fails_only_on_platform",
        |call, data: Plain| async { waits_for_app(&Live::argument(call, "data"), &data.0).await }
    ),
    flow!(
        "gateway.session_persistence:_held_row_entry",
        |call, data: Rows| async { held_entry(&Live::argument(call, "data"), data).await }
    ),
    flow!(
        "gateway.session_persistence:_apply_to_held_row",
        |call, data: Rows| async {
            let change = Live::argument(call, "mutate");
            let change = Change::PythonIfTrue(change);
            let near = Live::name(call, "gateway.session:SessionEntry");
            let new = change_held(&near, Value::Object(data), &change).await?;
            Ok(new.map(|(row, _)| row))
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._ensure_loaded",
        |call| async { ensure(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._retry_routing_db_sync_unlocked",
        |call| async {
            let this = Live::argument(call, "self");
            if this.child("_routing_persistence").await?.is_some()
                && let Err(error) = except(this.call::<Value>("_save_entries", ()).await)?
            {
                retry_failed(&error);
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._cold_load_unlocked",
        |call| async { first_load(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._reopen_handed_back_owners_unlocked",
        |call, reopens: Vec<Tuple<(String, String)>>| async {
            let this = Live::argument(call, "self");
            let mut given = Vec::new();
            for Tuple {
                items: (key, owner),
            } in reopens
            {
                let handed = this
                    .given("handed_back")
                    .part_of("__getitem__", [&key])
                    .await?;
                let (entry, fields) = (handed.item(0).await?, handed.value(1).await?);
                let before = this
                    .given("delegate_entries")
                    .part_of("__getitem__", [&key])
                    .await?;
                if let Some(entry) = entry {
                    given.push(GivenBack {
                        key,
                        owner,
                        entry,
                        fields,
                        before,
                    });
                }
            }
            reopen(&this, &given).await
        }
    )
    .keeps(&["handed_back", "delegate_entries"]),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._reconcile_recovered_routing_unlocked",
        |call| async {
            let this = Live::argument(call, "self");
            let Some(store) = this.child("_routing_persistence").await? else {
                return Ok(());
            };
            this.hold("_lock", this.set("_state.reconcile_in_progress", true))
                .await?;
            let done = this
                .call::<Value>("_reconcile_durable_rows_unlocked", [store])
                .await;
            let end = async {
                this.set("_state.reconcile_in_progress", false).await?;
                this.call::<()>("_state.retired_during_load.clear", ())
                    .await
            };
            this.hold("_lock", end).await?;
            done.map(drop)
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._reconcile_durable_rows_unlocked",
        |call| async {
            let this = Live::argument(call, "self");
            merge_later(&this, &this.given("store")).await
        }
    ),
    plain!(
        "gateway.session_persistence:SessionPersistenceMixin._parsed_routing_rows",
        &[],
        |call, rows: Map<String, Value>| parsed(&rows)
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._merge_recovered_routing_locked",
        |call| async {
            let this = Live::argument(call, "self");
            let mut rows = Vec::new();
            for row in this.given("parsed").items().await? {
                let (key, entry) = (row.value(0).await?, row.item(1).await?);
                rows.push(Row {
                    key,
                    entry,
                    text: row.value(2).await?,
                });
            }
            merge(&this, &rows).await
        }
    )
    .keeps(&["parsed"]),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._load_routing_rows_into",
        |call| async {
            let this = Live::argument(call, "self");
            let Some(store) = this.child("_routing_persistence").await? else {
                return Ok(false);
            };
            let (entries, held) = (this.given("entries"), this.given("held"));
            let work = async {
                for row in rows_of(&this, &store).await? {
                    match row.entry {
                        Some(entry) => entries.put("", row.key, entry).await?,
                        None => keep(&this, &row.key, &row.text, &held).await?,
                    }
                }
                Ok(())
            };
            match except(work.await)? {
                Ok(()) => Ok(true),
                Err(error) => {
                    tracing::warn!(
                        "gateway.session: state.db routing load failed: {}",
                        error.text()
                    );
                    Ok(false)
                }
            }
        }
    )
    .keeps(&["entries", "held"]),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._keep_unparsed_route",
        |call, key: String, entry_json: String| async {
            let this = Live::argument(call, "self");
            let Ok(Value::Object(row)) = parse(&entry_json) else {
                return Ok(());
            };
            let row = Value::Object(row);
            if row.get("session_id").is_some_and(is_true) && waits_for_app(&this, &row).await? {
                match this.given_or_none("held") {
                    Some(held) => held.put("", key, row).await?,
                    None => this.put("_unparsed_routes", key, row).await?,
                }
            }
            Ok(())
        }
    )
    .keeps(&["held"]),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._promote_held_routes_locked",
        |call| async { promote(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._routing_entry_from_json",
        |call, key: String, entry_json: String| async {
            let near = Live::name(call, "gateway.session:SessionEntry");
            let work = async {
                let row = near.other("json:loads").part_of("", [entry_json]).await?;
                if !row.is_one_of(&["builtins:dict"]).await? {
                    return Ok(None);
                }
                near.make("from_dict", [row]).await
            };
            match work.await {
                Err(error) if is_bad_row(&near, &error).await? => {
                    let error: String = near.function("builtins:str", [&error]).await?;
                    tracing::warn!("Skipping invalid routing entry {}: {error}", quoted(&key));
                    Ok(None)
                }
                entry => entry,
            }
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._ensure_loaded_locked",
        |call| async { ensure_locked(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._heal_missing_origins",
        |call| async {
            let this = Live::argument(call, "self");
            for entry in this.given("entries").items().await? {
                if entry.child("origin").await?.is_none() {
                    let origin = this.make("_stored_origin", [&entry]).await?;
                    entry.set("origin", origin).await?;
                }
            }
            Ok(())
        }
    )
    .keeps(&["entries"]),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._stored_origin",
        |call| async {
            let this = Live::argument(call, "self");
            stored_origin(&this, &this.given("entry")).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._import_legacy_sessions_json_into",
        |call, db_had_entries: bool| async {
            import(&Live::argument(call, "self"), db_had_entries).await
        }
    )
    .keeps(&["entries", "held"]),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._reconcile_recovered_routing_locked",
        |call| async {
            let this = Live::argument(call, "self");
            if !this.field::<bool>("_state.awaits_db_reconcile").await? {
                return Ok(false);
            }
            let Some(store) = this.child("_routing_persistence").await? else {
                return Ok(false);
            };
            let rows = match except(rows_of(&this, &store).await)? {
                Ok(rows) => rows,
                Err(error) => {
                    load_failed(&error);
                    return Ok(false);
                }
            };
            if !merge(&this, &rows).await? {
                return Ok(false);
            }
            let entries = this.part_of("_entries.values", ()).await?;
            this.call::<Value>("_heal_missing_origins", [entries])
                .await?;
            has_changes(&this, &texts(&rows)).await
        }
    ),
];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_persistence:{name}"))
}

fn retry_failed(error: &HermesError) {
    tracing::warn!(
        "gateway.session: routing retry to state.db failed: {}",
        error.text()
    );
}

fn load_failed(error: &HermesError) {
    let error = error.text();
    tracing::warn!("gateway.session: recovered state.db routing load failed: {error}");
}

fn strip_failed(error: &HermesError) {
    let error = error.text();
    tracing::warn!("gateway.session: could not strip retired routes from sessions.json: {error}");
}

/// The errors of a row that is not a route.
async fn is_bad_row(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    is_a(
        any,
        error,
        &[
            "builtins:ValueError",
            "builtins:KeyError",
            "builtins:TypeError",
        ],
    )
    .await
}

/// The same row with another app. `None` is a row without a chat.
fn with_app(mut row: Rows, app: &Value) -> Option<Rows> {
    row.insert("platform".to_owned(), app.clone());
    let origin = row.get_mut("origin")?.as_object_mut()?;
    origin.insert("platform".to_owned(), app.clone());
    Some(row)
}

/// A row of an app that is not there yet, as a route. The app of a terminal stands in for it.
async fn held_entry<'a>(any: &Live<'a>, row: Rows) -> Step<Live<'a>> {
    let row = with_app(row, &json!("local"));
    let row =
        row.ok_or_else(|| HermesError::new("builtins:TypeError", "a route without a chat"))?;
    any.other("gateway.session:SessionEntry")
        .part_of("from_dict", [row])
        .await
}

/// Whether a row is good, but its app is a plugin that is not there yet.
async fn waits_for_app(any: &Live<'_>, row: &Value) -> Step<bool> {
    let Some(origin) = row.get("origin").and_then(Value::as_object) else {
        return Ok(false);
    };
    let app = origin.get("platform");
    match any.made_by("gateway.config:Platform", [app]).await {
        Ok(_) => return Ok(false),
        Err(error) if is_a(any, &error, &["builtins:ValueError", "builtins:TypeError"]).await? => {}
        Err(error) => return Err(error),
    }
    let row = row.as_object().cloned().unwrap_or_default();
    match held_entry(any, row).await {
        Ok(_) => Ok(true),
        Err(error) if is_bad_row(any, &error).await? => Ok(false),
        Err(error) => Err(error),
    }
}

/// Changes a row of an app that is not there yet, and says whether the change counts. `None` means that nothing changed.
pub(super) async fn change_held<'a>(
    any: &Live<'a>,
    row: Value,
    change: &Change<'a>,
) -> Step<Option<(Rows, bool)>> {
    let Value::Object(mut row) = row else {
        return Ok(None);
    };
    let app = row
        .get("origin")
        .and_then(|origin| origin.get("platform"))
        .cloned()
        .unwrap_or_default();
    let entry = held_entry(any, row.clone()).await?;
    let Some(is_counted) = change.apply(&entry).await? else {
        return Ok(None);
    };
    let new: Rows = entry.call("to_dict", ()).await?;
    row.extend(new);
    Ok(with_app(row, &app).map(|row| (row, is_counted)))
}

/// Takes the rows whose app came. The answer is whether the database waits for a new try.
async fn is_due(this: &Live<'_>) -> Step<bool> {
    this.call::<Value>("_promote_held_routes_locked", ())
        .await?;
    this.call("_state.db_retry_due", ()).await
}

/// Loads the routes, when that did not happen yet. No reader waits for the disk.
async fn ensure(this: &Live<'_>) -> Step<()> {
    let is_ready = async || {
        let is_loaded: bool = this.is_on("_loaded").await?;
        let is_settled = is_loaded && !this.field::<bool>("_state.awaits_db_reconcile").await?;
        let is_done = is_settled && !is_due(this).await?;
        Ok::<_, HermesError>((is_loaded, is_settled, is_done))
    };
    let (.., is_done) = this.hold("_lock", is_ready()).await?;
    if is_done {
        return Ok(());
    }
    let work = async {
        let next = match this.hold("_lock", is_ready()).await? {
            (.., true) => return Ok(()),
            (false, ..) => "_cold_load_unlocked",
            (_, false, _) => "_reconcile_recovered_routing_unlocked",
            _ => "_retry_routing_db_sync_unlocked",
        };
        this.call::<Value>(next, ()).await.map(drop)
    };
    this.hold("_state.load_lock", work).await
}

/// A route that a helper agent took, and that goes back to its chat.
struct GivenBack<'a> {
    key: String,
    owner: String,
    /// The route as it is in memory.
    entry: Live<'a>,
    /// What the way back changed in it.
    fields: Map<String, Value>,
    /// The route of the helper.
    before: Live<'a>,
}

async fn make_folder(this: &Live<'_>) -> Step<()> {
    let named = json!({"parents": true, "exist_ok": true});
    this.call_named::<Value>("sessions_dir.mkdir", (), named)
        .await
        .map(drop)
}

/// The rows of a dictionary of routes, as a full write has them.
async fn all_rows(entries: &Live<'_>) -> Step<Rows> {
    let mut rows = Rows::new();
    let keys: Vec<String> = entries.function("builtins:list", [entries]).await?;
    for key in keys {
        let entry = entries.part_of("__getitem__", [&key]).await?;
        let Plain(row) = entry.call("to_dict", ()).await?;
        rows.insert(key, row);
    }
    Ok(rows)
}

/// The first load after the start.
async fn first_load(this: &Live<'_>) -> Step<()> {
    make_folder(this).await?;
    let new = async || this.other("builtins:dict").part_of("", ()).await;
    let (entries, held) = (new().await?, new().await?);
    let is_from_database: bool = this
        .call("_load_routing_rows_into", (&entries, &held))
        .await?;
    let had_rows = is_from_database && entries.length().await? > 0;
    let known = (&entries, &held, had_rows);
    let retired: usize = this
        .call("_import_legacy_sessions_json_into", known)
        .await?;
    this.call::<Value>(
        "_heal_missing_origins",
        [entries.part_of("values", ()).await?],
    )
    .await?;
    // This is before the old routes go. So a route that goes now still counts as a change when the database comes back.
    let baseline = if is_from_database {
        None
    } else {
        let mut rows: Rows = held.field("").await?;
        rows.extend(all_rows(&entries).await?);
        Some(rows)
    };
    let is_loaded = async {
        let is_loaded = this.is_on("_loaded").await?;
        if is_loaded {
            this.call::<Value>("_promote_held_routes_locked", ())
                .await?;
        }
        Ok(is_loaded)
    };
    if this.hold("_lock", is_loaded).await? {
        return Ok(());
    }
    let reopens = this.other("builtins:list").part_of("", ()).await?;
    let before = this.other("builtins:dict").part_of("", [&entries]).await?;
    let named = json!({"defer_reopens": reopens});
    let (stale, count): (Vec<String>, usize) = this
        .call_named::<Tuple<_>>("_prune_stale_entries_dict", (&entries, &held), named)
        .await?
        .items;
    let needs_save = (retired > 0 && is_from_database) || !stale.is_empty() || count > 0;
    let loaded = Loaded {
        entries,
        held,
        before,
        reopens,
        is_from_database,
        needs_save,
    };
    let work = async { loaded.publish(this, baseline).await };
    let Some((given, mut save)) = this.hold("_lock", work).await? else {
        return Ok(());
    };
    if reopen(this, &given).await? && save.is_some() {
        save = Some(
            this.hold("_lock", this.part_of("_routing_save_locked", ()))
                .await?,
        );
    }
    if let Some(save) = save {
        super::persist(this, &save).await?;
    }
    if retired > 0 && is_from_database {
        strip_file(this).await?;
    }
    Ok(())
}

/// Takes the deleted routes out of a file that the gateway does not write any more.
async fn strip_file(this: &Live<'_>) -> Step<()> {
    let writes: Option<Value> = this.known_field("_write_sessions_json").await?;
    if writes.is_some_and(|writes| !is_true(&writes))
        && let Err(error) = except(this.call::<Value>("strip_retired_mirror_routes", ()).await)?
    {
        strip_failed(&error);
    }
    Ok(())
}

/// What the first load read.
struct Loaded<'a> {
    entries: Live<'a>,
    held: Live<'a>,
    before: Live<'a>,
    reopens: Live<'a>,
    is_from_database: bool,
    needs_save: bool,
}

impl<'a> Loaded<'a> {
    /// Puts all that was read into memory, in one step. `None` means that another load was faster.
    async fn publish(
        &self,
        this: &Live<'a>,
        baseline: Option<Rows>,
    ) -> Step<Option<(Vec<GivenBack<'a>>, Option<Live<'a>>)>> {
        if this.is_on("_loaded").await? {
            this.call::<Value>("_promote_held_routes_locked", ())
                .await?;
            return Ok(None);
        }
        let retired = this.part("_state.retired_during_load").await?;
        let is_retired = async |id: &Value| retired.call::<bool>("__contains__", [id]).await;
        let keys: Vec<String> = this.function("builtins:list", [&self.entries]).await?;
        for key in keys {
            let entry = self.entries.part_of("__getitem__", [&key]).await?;
            if !is_retired(&entry.field("session_id").await?).await? {
                this.make("_entries.setdefault", (key, entry)).await?;
            }
        }
        let held: Rows = self.held.field("").await?;
        for (key, row) in held {
            let id = row.get("session_id").unwrap_or(&Value::Null);
            if !is_retired(id).await? && !this.call::<bool>("_entries.__contains__", [&key]).await?
            {
                this.call::<Value>("_unparsed_routes.setdefault", (key, row))
                    .await?;
            }
        }
        let mut given = Vec::new();
        let reopens: Vec<Tuple<(String, String)>> = self.reopens.field("").await?;
        for Tuple {
            items: (key, owner),
        } in reopens
        {
            let entry = self.entries.part_of("__getitem__", [&key]).await?;
            let is_same = match entry_of(this, &key).await? {
                Some(known) => known.same(&entry).await?,
                None => false,
            };
            if is_retired(&json!(owner)).await? || !is_same {
                continue;
            }
            // The row of the chat still counts as ended until the database opens it again.
            this.call::<Value>("_rows_pending.add", [&owner]).await?;
            let mut fields = Map::new();
            let names: Vec<String> = this
                .function("builtins:list", [own(this, "_HAND_BACK_FIELDS")])
                .await?;
            for name in names {
                fields.insert(name.clone(), entry.field(&name).await?);
            }
            let before = self.before.part_of("__getitem__", [&key]).await?;
            given.push(GivenBack {
                key,
                owner,
                entry,
                fields,
                before,
            });
        }
        retired.call::<()>("clear", ()).await?;
        this.set("_loaded", true).await?;
        this.set("_routing_db_loaded", self.is_from_database)
            .await?;
        this.set("_state.routing_fallback_baseline", baseline)
            .await?;
        this.call::<Value>("_promote_held_routes_locked", ())
            .await?;
        let save = if self.needs_save {
            Some(this.part_of("_routing_save_locked", ()).await?)
        } else {
            None
        };
        Ok(Some((given, save)))
    }
}

/// Opens the conversations of the chats that got their route back. When that fails, the helper keeps the route, and the
/// next message tries again. The answer is whether one failed.
async fn reopen(this: &Live<'_>, given: &[GivenBack<'_>]) -> Step<bool> {
    let mut failed = Vec::new();
    for back in given {
        let work = async {
            match store_of(this, &back.key).await? {
                Some(store) => store
                    .call::<Value>("sessions.reopen", [&back.owner])
                    .await
                    .map(drop),
                None => Ok(()),
            }
        };
        if let Err(error) = except(work.await)? {
            tracing::warn!(
                "gateway.session: could not reopen {} to hand route {} back; keeping its delegate route for a retry: {}",
                back.owner,
                quoted(&back.key),
                error.text(),
            );
            failed.push(back);
        }
    }
    if given.is_empty() {
        return Ok(false);
    }
    let work = async {
        for back in &failed {
            match entry_of(this, &back.key).await? {
                Some(known) if known.same(&back.entry).await? => {}
                _ => continue,
            }
            for (name, value) in &back.fields {
                // A change that came in between, such as another model, stays.
                if back.entry.field::<Value>(name).await? == *value {
                    back.entry.set(name, back.before.child(name).await?).await?;
                }
            }
        }
        for back in given {
            this.call::<Value>("_rows_pending.discard", [&back.owner])
                .await?;
        }
        Ok(())
    };
    this.hold("_lock", work).await?;
    Ok(!failed.is_empty())
}

/// A row of the database. A row that is not a route has no entry.
struct Row<'a> {
    key: String,
    entry: Option<Live<'a>>,
    text: String,
}

async fn rows_of<'a>(this: &Live<'a>, store: &Live<'_>) -> Step<Vec<Row<'a>>> {
    let scope: Value = this.call("_routing_scope", ()).await?;
    let named = json!({"routing_scope": scope});
    let known: Map<String, Value> = store
        .call_named("routing.load_routing_entries", (), named)
        .await?;
    let mut rows = Vec::new();
    for (key, text) in known {
        let entry = this.make("_routing_entry_from_json", (&key, &text)).await?;
        let text = text.as_str().unwrap_or_default().to_owned();
        rows.push(Row { key, entry, text });
    }
    Ok(rows)
}

fn texts(rows: &[Row<'_>]) -> Map<String, Value> {
    rows.iter()
        .map(|row| (row.key.clone(), json!(row.text)))
        .collect()
}

/// The rows of the database as values. A row that is not JSON is a null.
fn parsed(rows: &Map<String, Value>) -> Map<String, Value> {
    let read = |text: &Value| {
        text.as_str()
            .and_then(|text| parse(text).ok())
            .unwrap_or_default()
    };
    rows.iter()
        .map(|(key, text)| (key.clone(), read(text)))
        .collect()
}

/// Whether the memory has something else than these rows of the database.
async fn has_changes(this: &Live<'_>, rows: &Map<String, Value>) -> Step<bool> {
    let Plain(now) = this.call("_routing_data_locked", ()).await?;
    Ok(!equal(&now, &Value::Object(parsed(rows))))
}

/// Holds a row whose app is not there yet.
async fn keep(this: &Live<'_>, key: &str, text: &str, held: &impl Serialize) -> Step<()> {
    let named = json!({"held": held});
    this.call_named::<Value>("_keep_unparsed_route", (key, text), named)
        .await
        .map(drop)
}

/// Puts the rows of the database over the routes of the file. A chat that changed since the start keeps its change. The
/// caller holds the lock of the routes.
async fn merge(this: &Live<'_>, rows: &[Row<'_>]) -> Step<bool> {
    let state = this.part("_state").await?;
    if state.is_on("routing_db_loaded").await? {
        return Ok(false);
    }
    let Some(baseline) = state
        .field::<Option<Rows>>("routing_fallback_baseline")
        .await?
    else {
        return Ok(false);
    };
    let retired: Vec<Value> = {
        let retired = state.part("retired_during_load").await?;
        this.function("builtins:list", [retired]).await?
    };
    let current: Rows = this.call("_routing_data_locked", ()).await?;
    let held = state.part("unparsed_routes").await?;
    let same = |a: Option<&Value>, b: Option<&Value>| a.zip(b).is_some_and(|(a, b)| equal(a, b));
    for row in rows {
        let old = baseline.get(&row.key);
        let Some(entry) = &row.entry else {
            let id = parse(&row.text)
                .ok()
                .and_then(|row| row.get("session_id").cloned());
            if id.is_some_and(|id| retired.contains(&id)) {
                continue;
            }
            let kept: Option<Value> = held.call("get", [&row.key]).await?;
            if !this
                .call::<bool>("_entries.__contains__", [&row.key])
                .await?
                && (old.is_none() || same(kept.as_ref(), old))
            {
                keep(this, &row.key, &row.text, &held).await?;
            }
            continue;
        };
        if retired.contains(&entry.field("session_id").await?) {
            continue;
        }
        if old.is_none() {
            this.make("_entries.setdefault", (&row.key, entry)).await?;
        } else if same(current.get(&row.key), old) {
            this.put("_entries", &row.key, entry).await?;
            held.call::<Value>("pop", (&row.key, Value::Null)).await?;
        }
    }
    state.call::<()>("retired_during_load.clear", ()).await?;
    state.set("routing_db_loaded", true).await?;
    state.set("routing_fallback_baseline", Value::Null).await?;
    // Every snapshot up to this number does not have these rows.
    state
        .set(
            "db_replace_floor",
            state.field::<i64>("routing_generation").await?,
        )
        .await?;
    Ok(true)
}

/// The database is back: its rows come into memory. The caller holds the lock of the load.
async fn merge_later(this: &Live<'_>, store: &Live<'_>) -> Step<()> {
    let rows = match except(rows_of(this, store).await)? {
        Ok(rows) => rows,
        Err(error) => {
            load_failed(&error);
            return Ok(());
        }
    };
    let entries: Vec<_> = rows.iter().filter_map(|row| row.entry.as_ref()).collect();
    this.call::<Value>("_heal_missing_origins", [entries])
        .await?;
    let without = async {
        let mut without = Vec::new();
        for entry in this.part_of("_entries.values", ()).await?.items().await? {
            if entry.child("origin").await?.is_none() {
                without.push(entry);
            }
        }
        Ok(without)
    };
    let mut healed = Vec::new();
    for entry in this.hold("_lock", without).await? {
        let id: Value = entry.field("session_id").await?;
        if let Some(origin) = this.make("_stored_origin", [&entry]).await? {
            healed.push((entry.field::<String>("session_key").await?, id, origin));
        }
    }
    let texts = texts(&rows);
    let work = async {
        let is_merged = merge(this, &rows).await?;
        if is_merged {
            for (key, id, origin) in &healed {
                if let Some(entry) = entry_of(this, key).await?
                    && entry.field::<Value>("session_id").await? == *id
                    && entry.child("origin").await?.is_none()
                {
                    entry.set("origin", origin).await?;
                }
            }
        }
        this.call::<Value>("_promote_held_routes_locked", ())
            .await?;
        if is_merged && has_changes(this, &texts).await? {
            return this.part_of("_routing_save_locked", ()).await.map(Some);
        }
        Ok(None)
    };
    let Some(save) = this.hold("_lock", work).await? else {
        return Ok(());
    };
    // A change such as a stop reached only the file while the database was away.
    let is_saved = match except(super::persist(this, &save).await)? {
        Ok(is_saved) => is_true(&is_saved),
        Err(error) => {
            let error = error.text();
            tracing::warn!(
                "gateway.session: could not persist routing reconciled after state.db recovery: {error}"
            );
            false
        }
    };
    if !is_saved {
        let named = json!({"failed": true});
        let mark = async {
            this.call_named::<Value>("_state.mark_db_sync", (), named)
                .await
        };
        this.hold("_state.save_lock", mark).await?;
    }
    Ok(())
}

/// Takes the rows whose app is there now into the routes. The caller holds the lock of the routes.
async fn promote(this: &Live<'_>) -> Step<()> {
    let held: Rows = this.field("_unparsed_routes").await?;
    for (key, row) in held {
        if entry_of(this, &key).await?.is_none() {
            let app = row["origin"].get("platform").unwrap_or(&Value::Null);
            let apps = this.other("gateway.config:Platform");
            if !apps
                .call::<bool>("_value2member_map_.__contains__", [app])
                .await?
            {
                continue;
            }
            let text: String = this.function("json:dumps", [&row]).await?;
            let Some(entry) = this.make("_routing_entry_from_json", (&key, text)).await? else {
                continue;
            };
            this.put("_entries", &key, entry).await?;
        }
        this.call::<Value>("_unparsed_routes.pop", (key, Value::Null))
            .await?;
    }
    Ok(())
}

/// The load of a caller that holds the lock of the routes already.
async fn ensure_locked(this: &Live<'_>) -> Step<()> {
    if this.is_on("_loaded").await? {
        let owes: bool = this.call("_reconcile_recovered_routing_locked", ()).await?;
        this.call::<Value>("_promote_held_routes_locked", ())
            .await?;
        if owes {
            return this.call::<Value>("_save", ()).await.map(drop);
        }
        if this.call::<bool>("_state.db_retry_due", ()).await?
            && this.child("_routing_persistence").await?.is_some()
            && let Err(error) = except(this.call::<Value>("_save", ()).await)?
        {
            retry_failed(&error);
        }
        return Ok(());
    }
    make_folder(this).await?;
    let (entries, held) = (
        this.part("_entries").await?,
        this.part("_unparsed_routes").await?,
    );
    let is_from_database: bool = this
        .call("_load_routing_rows_into", (&entries, &held))
        .await?;
    let had_rows = is_from_database && entries.length().await? > 0;
    let known = (&entries, &held, had_rows);
    let retired: usize = this
        .call("_import_legacy_sessions_json_into", known)
        .await?;
    this.set("_loaded", true).await?;
    this.set("_routing_db_loaded", is_from_database).await?;
    // A route that gets its chat back later would look like a change.
    this.call::<Value>(
        "_heal_missing_origins",
        [entries.part_of("values", ()).await?],
    )
    .await?;
    let baseline = if is_from_database {
        None
    } else {
        this.make("_routing_data_locked", ()).await?
    };
    this.set("_state.routing_fallback_baseline", baseline)
        .await?;
    if retired > 0 && is_from_database {
        this.call::<Value>("_save", ()).await?;
        strip_file(this).await?;
    }
    this.call::<Value>("_prune_stale_sessions_locked", ())
        .await
        .map(drop)
}

/// The chat of a route that lost it, from the row of its conversation.
async fn stored_origin<'a>(this: &Live<'a>, entry: &Live<'_>) -> Step<Option<Live<'a>>> {
    let key: Value = entry.field("session_key").await?;
    let store = store_of(this, &key).await?;
    let row = match store {
        Some(store) => {
            store
                .make("sessions.get", [entry.field::<Value>("session_id").await?])
                .await
        }
        None => Ok(None),
    };
    let row = match row {
        Err(error)
            if is_store_failure(&error) || is_a(this, &error, &["sqlite3:Error"]).await? =>
        {
            return Ok(None);
        }
        row => row?,
    };
    let Some(row) = row else {
        return Ok(None);
    };
    let app: Value = match entry.child("platform").await? {
        Some(app) => app.field("value").await?,
        None => row.field("source").await?,
    };
    let of = |name: &str| this.other(&format!("gateway.session_route_recovery:{name}"));
    let Some(app) = of("_messaging_platform").make("", [app]).await? else {
        return Ok(None);
    };
    let profile: Value = this.call("_named_profile_for_key", [&key]).await?;
    let Some(source) = of("_row_source").make("", (row, &app, profile)).await? else {
        return Ok(None);
    };
    let is_same: bool = this
        .function("operator:eq", (source.child("platform").await?, app))
        .await?;
    if !is_same
        || this
            .call::<Value>("_generate_session_key", [&source])
            .await?
            != key
    {
        return Ok(None);
    }
    Ok(Some(source))
}

/// Takes the routes of the old file that the database does not have. The answer is the number of deleted routes in it.
async fn import(this: &Live<'_>, had_rows: bool) -> Step<usize> {
    let HermesPath { path } = this.field("sessions_dir").await?;
    let path = path.join("sessions.json");
    let mut retired = 0;
    if !path.exists() {
        return Ok(retired);
    }
    let work = async {
        let rows = stores::read_file(this, &path).await?;
        let rows = rows.ok_or_else(|| {
            HermesError::new("builtins:AttributeError", "sessions.json has no dictionary")
        })?;
        let mut count = 0;
        for (key, row) in rows {
            let (entries, held) = (this.given("entries"), this.given("held"));
            if key.starts_with('_')
                || entries.call::<bool>("__contains__", [&key]).await?
                || held.call::<bool>("__contains__", [&key]).await?
            {
                continue;
            }
            if !row.is_object() {
                let class = class_name(&row);
                let key = quoted(&key);
                tracing::warn!("Skipping invalid session entry {key}: expected dict, got {class}");
                continue;
            }
            match import_one(this, &key, &row).await {
                Ok(Some(entry)) => {
                    entries.put("", &key, entry).await?;
                    count += 1;
                }
                Ok(None) => retired += 1,
                Err(error) if is_bad_row(this, &error).await? => {
                    let error: String = this.function("builtins:str", [&error]).await?;
                    tracing::warn!("Skipping invalid session entry {}: {error}", quoted(&key));
                    let text: String = this.function("json:dumps", [&row]).await?;
                    keep(this, &key, &text, &held).await?;
                }
                Err(error) => return Err(error),
            }
        }
        if count > 0 && had_rows {
            let end = if count == 1 { "y" } else { "ies" };
            tracing::info!(
                "gateway.session: imported {count} legacy sessions.json entr{end} missing from state.db routing table"
            );
        }
        Ok(())
    };
    if let Err(error) = except(work.await)? {
        let error = error.text();
        tracing::warn!("gateway.session: failed to load legacy sessions.json: {error}");
    }
    Ok(retired)
}

/// A route of the old file. `None` is a deleted one.
async fn import_one<'a>(this: &Live<'a>, key: &str, row: &Value) -> Step<Option<Live<'a>>> {
    if let Some(store) = this.child("_routing_persistence").await? {
        let id = row.get("session_id");
        let id = id.ok_or_else(|| HermesError::new("builtins:KeyError", "session_id"))?;
        if stores::is_retired(&store, key, id).await? {
            return Ok(None);
        }
    }
    this.other("gateway.session:SessionEntry")
        .part_of("from_dict", [row])
        .await
        .map(Some)
}
