//! The database of each chat. Every profile has its own one, and the key of a chat says which profile it is.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::store_of;
use crate::gateway::{
    busy::{Step, made},
    commands::step::except,
    files::resolve,
    python::is_true,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Plain, Set},
    },
};

const OPEN: &str = "gateway.session_persistence:SessionPersistenceMixin._open_persistence_for_active_scope.<locals>._open";
const CLOSE: &str =
    "gateway.session_persistence:SessionPersistenceMixin.close_all_db_handles.<locals>._close";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_persistence:authority_persistence",
        |call| async { Live::argument(call, "authority").child("persistence").await }
    ),
    flow!("gateway.session_persistence:owner_rule", |call| async {
        let near = Live::name(call, "gateway.owner_identity:host_owner_subject");
        let mut names: Vec<String> = {
            let known = near.other("gateway.owner_identity:_BUNDLED_LOGINS");
            near.function("builtins:list", [known]).await?
        };
        let entries = "hermes_cli.dashboard_auth.registry:list_session_entries";
        if let Some(entries) = near.made_by(entries, ()).await? {
            for entry in entries.items().await? {
                names.push(entry.field("name").await?);
            }
        }
        let named = json!({
            "host_subject": near.call::<Value>("", ()).await?,
            "login_providers": Set { items: names, is_frozen: true },
            "messaging_labels": own(&near, "_messaging_labels").part_of("", ()).await?,
        });
        near.other("persistence.authority.vocabulary:OwnerRule")
            .part_of_named("", (), named)
            .await
    }),
    flow!(
        "gateway.session_persistence:_is_live_system_guard",
        |call| async {
            let error = Live::argument(call, "exc");
            Ok(error.is_one_of(&["builtins:RuntimeError"]).await?
                && error
                    .function::<String>("builtins:str", [&error])
                    .await?
                    .contains("live-system guard"))
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin.retire_runtime_sessions",
        |call| async { retire(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin.fence_retired_routes",
        |call, namespace: Value| async {
            let this = Live::argument(call, "self");
            let Some(store) = this.child("_routing_persistence").await? else {
                let text = "routing store unavailable for deletion fence";
                return Err(HermesError::new("builtins:RuntimeError", text));
            };
            let named = json!({"namespace": namespace, "expiring": this.given("expiring")});
            let known = [this.given("session_ids")];
            store
                .call_named::<Value>("routing.fence_retired_routes", known, named)
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin.strip_retired_mirror_routes",
        |call| async { strip(&Live::argument(call, "self")).await }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._open_persistence_for_active_scope",
        |call| async {
            let this = Live::argument(call, "self");
            let home: HermesPath = match this.given_or_none("home") {
                Some(home) => this.function("pathlib:Path", [home]).await?,
                None => {
                    this.function(
                        "pathlib:Path",
                        [made("hermes_constants:get_hermes_home", &NONE)],
                    )
                    .await?
                }
            };
            let named = json!({"home": home});
            let scope = this
                .other("persistence_assembly:profile_scope")
                .part_of_named("", (), named)
                .await?;
            let open = this.callback(OPEN, json!({"scope": scope}), &[]).await?;
            let folder = scope.part("profile_dir").await?;
            let named = json!({"non_cacheable": own(&this, "_is_live_system_guard")});
            this.make_named("_db_handle_cache.get", (folder, open), named)
                .await
        }
    ),
    inner!(OPEN, |call| async {
        let scope = Live::argument(call, "scope");
        let named = json!({"eager": true});
        let open = scope.other("persistence_assembly:open_persistence");
        match except(open.make_named("", [&scope], named).await)? {
            Err(error)
                if !own(&scope, "_is_live_system_guard")
                    .call::<bool>("", [&error])
                    .await? =>
            {
                let text = format!(
                    "[gateway] Warning: SQLite session store unavailable, falling back to JSONL: {}",
                    error.text()
                );
                scope.function::<Value>("builtins:print", [text]).await?;
                Err(error)
            }
            store => store,
        }
    }),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._pinned_db",
        |call| async {
            let this = Live::argument(call, "self");
            let known = (&this, "_db_pinned", own(&this, "_DB_UNPINNED"));
            this.made_by("builtins:getattr", known).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._db",
        |call| async {
            Ok(match pin(&Live::argument(call, "self")).await? {
                Pin::To(store) => store,
                Pin::No => None,
            })
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._scoped_persistence",
        |call| async {
            let this = Live::argument(call, "self");
            match pin(&this).await? {
                Pin::To(store) => this.make("_persistence_beside", [store]).await,
                Pin::No => this.make("_open_persistence_for_active_scope", ()).await,
            }
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._routing_persistence",
        |call| async {
            let this = Live::argument(call, "self");
            if let Pin::To(store) = pin(&this).await? {
                return this.make("_persistence_beside", [store]).await;
            }
            open_home(&this, this.child("_routing_home").await?).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._named_profile_for_key",
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            if !this.is_on("config.multiplex_profiles").await? {
                return Ok(Value::Null);
            }
            let profile: Value = this
                .call("_profile_from_session_key", [session_key])
                .await?;
            Ok(if is_true(&profile) && profile != "default" {
                profile
            } else {
                Value::Null
            })
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._profile_home_for_key",
        |call, session_key: Value| async {
            home_of(&Live::argument(call, "self"), &session_key).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._persistence_for_key",
        |call, session_key: Value| async {
            let this = Live::argument(call, "self");
            if let Pin::To(store) = pin(&this).await? {
                return this.make("_persistence_beside", [store]).await;
            }
            let profile: Value = this.call("_named_profile_for_key", [&session_key]).await?;
            if profile.is_null() {
                // A chat of the first profile belongs to the folder of the start, and not to the profile that works now.
                let home = this.child("_routing_home").await?;
                return match home {
                    Some(home) if this.is_on("config.multiplex_profiles").await? => {
                        open_home(&this, Some(home)).await
                    }
                    _ => this.make("_open_persistence_for_active_scope", ()).await,
                };
            }
            let home = this.make("_profile_home_for_key", [&session_key]).await?;
            if home.is_none() {
                // Another database would cut one conversation in two.
                let shown = crate::gateway::python::repr;
                tracing::warn!(
                    "gateway.session: profile {} has no resolvable home (key {}); refusing to fall back to the \
                     ambient store",
                    shown(&profile),
                    shown(&session_key),
                );
                return Ok(None);
            }
            open_home(&this, home).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._owner_key_for_session_id",
        |call, session_id: Value| async {
            let this = Live::argument(call, "self");
            if !is_true(&session_id) {
                return Ok(Value::Null);
            }
            if let Ok(Some(key)) = except(owner_key(&this, &session_id).await)? {
                return Ok(key);
            }
            this.call("_state.session_owner_hints.get", [session_id])
                .await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._persistence_for_session_id",
        |call, session_id: Value| async {
            let this = Live::argument(call, "self");
            if !is_true(&session_id) {
                return this.make("_scoped_persistence", ()).await;
            }
            let key: Value = this.call("_owner_key_for_session_id", [session_id]).await?;
            store_of(&this, key).await
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin.persistence",
        |call| async {
            let this = Live::argument(call, "self");
            match pin(&this).await? {
                Pin::To(_) => Ok(None),
                Pin::No => this.make("_open_persistence_for_active_scope", ()).await,
            }
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._persistence_beside",
        |call| async {
            let Some(store) = Live::optional(call, "db") else {
                return Ok(None);
            };
            let is_store = store
                .is_one_of(&["persistence_assembly:Persistence"])
                .await?;
            Ok(is_store.then_some(store))
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin.close_all_db_handles",
        |call| async {
            let this = Live::argument(call, "self");
            let close = this.callback(CLOSE, json!({}), &["handle"]).await?;
            this.call::<Value>("_db_handle_cache.close_all", [close])
                .await
                .map(drop)
        }
    ),
    inner!(CLOSE, |call| async {
        let closed = Live::argument(call, "handle")
            .call::<Value>("close", ())
            .await;
        if let Err(error) = except(closed)? {
            tracing::debug!(
                "Storage handle close error during handle sweep: {}",
                error.text()
            );
        }
        Ok(())
    }),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._routing_scope",
        |call| async {
            let this = Live::argument(call, "self");
            // Two gateways with other folders never share a route.
            let HermesPath { path } = this
                .function("pathlib:Path", [this.part("sessions_dir").await?])
                .await?;
            Ok(resolve(&path).to_string_lossy().into_owned())
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin._chat_labels_meta_key",
        |call, scope_id: Value, chat_id: Value| async {
            let app = match Live::optional(call, "platform") {
                Some(app) => match app.known_field::<Value>("value").await? {
                    Some(name) => name,
                    None => app.field("").await?,
                },
                None => Value::Null,
            };
            Ok(labels_key(&app, &scope_id, &chat_id))
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin.record_chat_labels",
        |call| async {
            let this = Live::argument(call, "self");
            let Some(store) = this.child("_routing_persistence").await? else {
                return Ok(false);
            };
            let source = this.given("source");
            let names = ["platform", "scope_id", "chat_id", "chat_name", "chat_topic"];
            let (app, scope, chat, name, topic): (Value, Value, Value, Value, Value) =
                crate::gateway::busy::fields(&source, &names).await?;
            let key: String = this
                .call("_chat_labels_meta_key", (app, scope, chat))
                .await?;
            let labels: String = this.function("json:dumps", [[name, topic]]).await?;
            store.call::<Value>("state_meta.set", (key, labels)).await?;
            Ok(true)
        }
    ),
    flow!(
        "gateway.session_persistence:SessionPersistenceMixin.chat_labels",
        |call, platform: Value, scope_id: Value, chat_id: Value| async {
            let this = Live::argument(call, "self");
            let Some(store) = this.child("_routing_persistence").await? else {
                return Err(HermesError::new(
                    "builtins:LookupError",
                    "session database unavailable",
                ));
            };
            let key: String = this
                .call("_chat_labels_meta_key", (platform, scope_id, chat_id))
                .await?;
            let labels: Option<String> = store.call("state_meta.get", [key]).await?;
            let Some(labels) = labels.filter(|labels| !labels.is_empty()) else {
                return Ok(None);
            };
            let [name, topic]: [Value; 2] = this.function("json:loads", [labels]).await?;
            Ok(Some(crate::gateway::rules::values::Tuple {
                items: (name, topic),
            }))
        }
    ),
];

const NONE: [Value; 0] = [];

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_persistence:{name}"))
}

/// A test, or a program that has its own database, can set it for all chats.
enum Pin<'a> {
    No,
    To(Option<Live<'a>>),
}

async fn pin<'a>(this: &Live<'a>) -> Step<Pin<'a>> {
    let Some(store) = this.make("_pinned_db", ()).await? else {
        return Ok(Pin::To(None));
    };
    let is_free = store.same(&own(this, "_DB_UNPINNED")).await?;
    Ok(if is_free {
        Pin::No
    } else {
        Pin::To(Some(store))
    })
}

/// The database of a folder. A gateway without a list of databases has none.
async fn open_home<'a>(this: &Live<'a>, home: Option<Live<'a>>) -> Step<Option<Live<'a>>> {
    let named = home.map_or_else(|| json!({}), |home| json!({"home": home}));
    match this
        .make_named("_open_persistence_for_active_scope", (), named)
        .await
    {
        Err(error) if ["AttributeError", "RuntimeError"].contains(&error.class_name()) => Ok(None),
        store => store,
    }
}

/// The folder of the profile that owns a chat.
async fn home_of(this: &Live<'_>, key: &Value) -> Step<Option<HermesPath>> {
    let profile: Value = this.call("_named_profile_for_key", [key]).await?;
    if profile.is_null() {
        return Ok(None);
    }
    if this
        .call("_profile_home_cache.__contains__", [&profile])
        .await?
    {
        return this
            .call("_profile_home_cache.__getitem__", [&profile])
            .await;
    }
    let work = async {
        let profiles = |name: &str| this.other(&format!("hermes_cli.profiles:{name}"));
        if !profiles("profile_exists").call("", [&profile]).await? {
            return Ok(None);
        }
        let folder: Value = profiles("get_profile_dir").call("", [&profile]).await?;
        this.function("pathlib:Path", [folder]).await.map(Some)
    };
    let home: Option<HermesPath> = match except(work.await)? {
        Ok(home) => home,
        Err(error) => {
            let key = crate::gateway::python::repr(key);
            tracing::debug!("Could not resolve profile home for {key}: {}", error.text());
            None
        }
    };
    // A profile can get its folder after the start. So only a found one stays in memory.
    if let Some(home) = &home {
        this.put("_profile_home_cache", &profile, home).await?;
    }
    Ok(home)
}

/// The chat that is in this conversation now.
async fn owner_key(this: &Live<'_>, id: &Value) -> Step<Option<Value>> {
    let entries = this.part_of("_entries.values", ()).await?;
    let entries = this.other("builtins:list").part_of("", [entries]).await?;
    let names = ["session_id", "session_key"];
    let rows: Vec<(Value, Value)> =
        crate::gateway::delivery::objects::fields_of(&entries, &names).await?;
    Ok(rows
        .into_iter()
        .find(|(known, _)| known == id)
        .map(|(_, key)| key))
}

/// Takes the routes of deleted conversations out of the memory.
async fn retire(this: &Live<'_>) -> Step<()> {
    let ids: Vec<String> = this
        .function("builtins:list", [this.given("session_ids")])
        .await?;
    let work = async {
        let state = this.part("_state").await?;
        if !state.is_on("loaded").await? || state.is_on("reconcile_in_progress").await? {
            // A read of the rows that runs now can still bring the route back.
            state
                .call::<Value>("retired_during_load.update", [&ids])
                .await?;
        }
        let ids = Set {
            items: ids,
            is_frozen: false,
        };
        let keys = state
            .part_of("route_keys_for_sessions_locked", [&ids])
            .await?;
        state.call::<Value>("drop_routes_locked", [keys]).await?;
        for id in &ids.items {
            state
                .make("session_owner_hints.pop", (id, Value::Null))
                .await?;
        }
        Ok(())
    };
    this.hold("_lock", work).await
}

/// Takes the routes of deleted conversations out of the file. It never makes the file.
async fn strip(this: &Live<'_>) -> Step<()> {
    let store = this.child("_routing_persistence").await?;
    let HermesPath { path } = this.field("sessions_dir").await?;
    let path: PathBuf = path.join("sessions.json");
    let Some(store) = store.filter(|_| path.exists()) else {
        return Ok(());
    };
    let wanted: Option<Vec<String>> = match this.given_or_none("session_ids") {
        Some(ids) => Some(this.function("builtins:list", [ids]).await?),
        None => None,
    };
    let work = async {
        let Some(rows) = read_file(this, &path).await? else {
            return Ok(());
        };
        let count = rows.len();
        let mut kept = Map::new();
        for (key, row) in rows {
            let id = row.get("session_id").and_then(Value::as_str);
            let is_wanted = |id: &str| {
                wanted
                    .as_ref()
                    .is_none_or(|wanted| wanted.iter().any(|known| known == id))
            };
            let id = id.filter(|id| !key.starts_with('_') && is_wanted(id));
            let is_gone = match id {
                Some(id) => is_retired(&store, &key, &json!(id)).await?,
                None => false,
            };
            if !is_gone {
                kept.insert(key, row);
            }
        }
        if kept.len() < count {
            super::save::write_file(this, &kept).await?;
        }
        Ok(())
    };
    this.hold("_state.save_lock", work).await
}

/// Whether the person deleted the conversation of this route.
pub(super) async fn is_retired(store: &Live<'_>, key: &str, id: &Value) -> Step<bool> {
    let row = crate::gateway::python::json_dumps(&json!({"session_id": id}));
    let row = row.map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    store.says("routing.route_retired", (key, row)).await
}

/// The rows of the file with the routes. `None` is a file with something else in it.
pub(super) async fn read_file(
    this: &Live<'_>,
    path: &std::path::Path,
) -> Step<Option<Map<String, Value>>> {
    let text = tokio::fs::read_to_string(path)
        .await
        .map_err(|error| HermesError::os(&error))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let Plain(rows) = this.function("json:loads", [text]).await?;
    Ok(match rows {
        Value::Object(rows) => Some(rows),
        _ => None,
    })
}

/// The name of a chat in the database, for its title and its topic.
fn labels_key(app: &Value, scope: &Value, chat: &Value) -> String {
    let shown = crate::gateway::delivery::objects::shown;
    let scope = if is_true(scope) {
        shown(scope)
    } else {
        String::new()
    };
    format!("gateway_chat_labels:{}:{scope}:{}", shown(app), shown(chat))
}
