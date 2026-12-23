//! A chat that lost its route gets it back from its conversation in the database. After each change of a route, the rows
//! of the database follow.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::{active_profile, entry_of, is_child, rows_ready, store_of};
use crate::gateway::{
    busy::{Step, fields, made},
    commands::step::{except, is_a},
    delivery::objects::shown,
    python::{equal, is_true, number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Plain, Tuple, is_word},
    },
};

const FIND_STORE: &str =
    "gateway.session_recovery:SessionRecoveryMixin._generate_session_key.<locals>.<lambda>";
const LOG: &str =
    "gateway.session_recovery:SessionRecoveryMixin._finish_route_transition.<locals>.<lambda>";

/// A row of a conversation in the database.
struct Row {
    id: String,
    key: Option<String>,
    started_at: f64,
    ended_at: Option<f64>,
    reason: Option<String>,
}

impl Row {
    async fn of(record: &Live<'_>) -> Step<Self> {
        let names = [
            "session_id",
            "session_key",
            "started_at",
            "ended_at",
            "end_reason",
        ];
        let (id, key, started_at, ended_at, reason) = fields(record, &names).await?;
        Ok(Self {
            id,
            key,
            started_at,
            ended_at,
            reason,
        })
    }
}

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_recovery:_origin_json", |call| async {
        let Some(source) = Live::optional(call, "source") else {
            return Ok(None);
        };
        let work = async {
            let data = source.part_of("to_dict", ()).await?;
            source.function("json:dumps", [data]).await
        };
        Ok(except(work.await)?.ok().map(|text: String| text))
    }),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._poisoned_route_owner",
        |call, session_key: String, session_id: String| async {
            lost_owner(&Live::argument(call, "self"), &session_key, session_id).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._owner_route_entry",
        |call, owner: String| async {
            let entry = Live::argument(call, "entry");
            let reset = entry.other("gateway.session_recovery:OWNER_HAND_BACK_RESET");
            let mut named: Map<String, Value> = reset.field("").await?;
            named.insert("session_id".to_owned(), json!(owner));
            replaced(&entry, json!(named)).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._resolve_profile_for_key",
        |call| async {
            let this = Live::argument(call, "self");
            if !this.is_on("config.multiplex_profiles").await? {
                return Ok(Value::Null);
            }
            let source = this.given_or_none("source");
            let identity = "gateway.session_identity:identity_of";
            if let Some(identity) = this.made_by(identity, [&source]).await? {
                return identity.field("session_key_profile").await;
            }
            if let Some(source) = source {
                let profile: Value = source.field("profile").await?;
                if is_true(&profile) {
                    return Ok(profile);
                }
            }
            Ok(except(active_profile(&this).await)?.map_or(Value::Null, Value::String))
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._profile_from_session_key",
        |call, session_key: Value| async {
            Live::name(call, "session_keys:profile_from_session_key")
                .call::<Value>("", [session_key])
                .await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._active_profile_name",
        |call| async {
            let near = Live::name(call, "gateway.session_recovery:logger");
            Ok(except(active_profile(&near).await)?.unwrap_or_else(|_| "default".to_owned()))
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._recovered_row_allowed_for_active_profile",
        |call, requested_session_key: String, recovered: Plain| async {
            let this = Live::argument(call, "self");
            let key = recovered
                .0
                .get("session_key")
                .filter(|key| is_true(key))
                .map(shown);
            let Some(key) = key.filter(|key| *key != requested_session_key) else {
                return Ok(true);
            };
            let profile_of =
                async |key: &str| this.call::<Value>("_profile_from_session_key", [key]).await;
            let profile = profile_of(&key).await?;
            if profile.is_null() {
                return Ok(true);
            }
            if this.is_on("config.multiplex_profiles").await? {
                let wanted = profile_of(&requested_session_key).await?;
                return Ok(wanted.is_null() || wanted == profile);
            }
            Ok(this.call::<Value>("_active_profile_name", ()).await? == profile)
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._generate_session_key",
        |call| async { key_for(&Live::argument(call, "self")).await }
    ),
    inner!(FIND_STORE, |call| async {
        let store = Live::argument(call, "store");
        let find = "gateway.session_dm_threads:session_db_for_source";
        store.made_by(find, (&store, store.given("keyed"))).await
    }),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._legacy_slack_session_key",
        |call| async {
            let source = Live::argument(call, "source");
            let (app, scope): (Value, Value) = fields(&source, &["platform", "scope_id"]).await?;
            if !is_word(&app, "slack") || !is_true(&scope) {
                return Ok(Value::Null);
            }
            let old = replaced(&source, json!({"scope_id": null, "guild_id": null})).await?;
            source
                .given("self")
                .call("_generate_session_key", (&source, old))
                .await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._claim_legacy_slack_key",
        |call, legacy_key: Option<String>| async {
            let this = Live::argument(call, "self");
            let Some(key) = legacy_key.filter(|key| !key.is_empty()) else {
                return Ok(false);
            };
            let lock = this.other("gateway.session_recovery:threading.Lock");
            let lock = this
                .part_of("_lazy", ("_legacy_slack_claim_lock", lock))
                .await?;
            let work = async {
                let new = this.other("builtins:set");
                let known = this
                    .part_of("_lazy", ("_claimed_legacy_slack_keys", new))
                    .await?;
                if known.call("__contains__", [&key]).await? {
                    return Ok(false);
                }
                known.call::<()>("add", [&key]).await?;
                Ok(true)
            };
            lock.hold("", work).await
        }
    ),
    plain!(
        "gateway.session_recovery:SessionRecoveryMixin._recovered_row_matches_source_scope",
        &[".source.platform", ".source.chat_type", ".source.scope_id"],
        |call, recovered: Plain| {
            let of = |name: &str| call.need::<Value>(name).unwrap_or_default();
            is_same_team(
                &recovered.0,
                &of(".source.platform"),
                &of(".source.chat_type"),
                &of(".source.scope_id"),
            )
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._create_entry_from_recovered_row",
        |call, row: Plain, session_key: String| async {
            entry_from(&Live::argument(call, "source"), &row.0, &session_key).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._find_gateway_session_row",
        |call, session_key: String, allow_peer_fallback: bool| async {
            let source = Live::argument(call, "source");
            let this = source.given("self");
            let names = [
                "platform.value",
                "user_id",
                "chat_id",
                "chat_type",
                "thread_id",
            ];
            let (app, user, chat, kind, thread): (Value, Value, Value, Value, Value) =
                fields(&source, &names).await?;
            let store = store_of(&this, &session_key).await?;
            // The group of chat, kind and user has no team. So a chat of a Slack team looks only for its own key.
            let peer = |value: Value| {
                if allow_peer_fallback {
                    value
                } else {
                    Value::Null
                }
            };
            let raises: bool = call.get("raise_on_lookup_error").unwrap_or_default();
            let named = json!({
                "source": app, "session_key": session_key, "user_id": user, "chat_id": peer(chat),
                "chat_type": peer(kind), "thread_id": thread, "raise_on_lookup_error": raises,
            });
            this.call_named::<Value>("_peer_row", [store], named).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._peer_row",
        |call, source: String, session_key: String, peer: Map<String, Value>| async {
            let Some(store) = Live::optional(call, "store") else {
                return Ok(Value::Null);
            };
            let mut named = peer;
            named.insert("source".to_owned(), json!(source));
            named.insert("session_key".to_owned(), json!(session_key));
            let found = store
                .make_named("routing.latest_session_for_peer", (), json!(named))
                .await;
            let found = match except(found)? {
                Ok(found) => found,
                Err(error) => {
                    tracing::debug!(
                        "Gateway session DB recovery failed for {session_key}: {}",
                        error.text()
                    );
                    let raises: bool = call.get("raise_on_lookup_error").unwrap_or_default();
                    return if raises { Err(error) } else { Ok(Value::Null) };
                }
            };
            match found {
                Some(found) => row_from(&found).await,
                None => Ok(Value::Null),
            }
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin.resolve_session_id_for_key",
        |call, session_key: Option<String>, not_after: Option<f64>| async {
            find_for_key(&Live::argument(call, "self"), session_key, not_after).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._recover_session_from_db",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            let raises: bool = call.get("raise_on_lookup_error").unwrap_or_default();
            let found = query(
                &this,
                &session_key,
                json!({"raise_on_lookup_error": raises}),
            )
            .await?;
            let Some((entry, is_moved)) = found else {
                return Ok(None);
            };
            let id: String = entry.field("session_id").await?;
            this.call::<Value>("_reopen_session_row", (&session_key, id))
                .await?;
            if is_moved {
                record_peer(&this, &entry, &session_key, &this.given("source")).await?;
            }
            Ok(Some(entry))
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._query_recoverable_session",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            let Some((entry, is_moved)) = query(&this, &session_key, json!({})).await? else {
                return Ok(None);
            };
            if is_moved {
                record_peer(&this, &entry, &session_key, &this.given("source")).await?;
            }
            Ok(Some(entry))
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._query_recoverable_row",
        |call, session_key: String| async {
            let raises: bool = call.get("raise_on_lookup_error").unwrap_or_default();
            query_row(&Live::argument(call, "self"), &session_key, raises).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._promote_session_reset",
        |call, session_key: String, session_id: String, reason: String| async {
            let this = Live::argument(call, "self");
            let work = async {
                let store = this.part_of("_persistence_for_key", [&session_key]).await?;
                store
                    .call::<Value>("sessions.promote_to_reset", (&session_id, reason))
                    .await?;
                let release = "gateway.session_bot:release_superseded_bot_chat";
                this.function::<Value>(release, (&store, &this, &session_key, &session_id))
                    .await?;
                // The timer of the conversation that the chat left must stop too.
                let timer = format!("heartbeat:{session_id}");
                if store.says("state_meta.get", [&timer]).await? {
                    store.call::<Value>("state_meta.set", (&timer, "")).await?;
                }
                Ok(())
            };
            if let Err(error) = except(work.await)? {
                this.given("log").call::<Value>("", [&error]).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._reopen_session_row",
        |call, session_key: String, session_id: String, log_prefix: String| async {
            let this = Live::argument(call, "self");
            let work = async {
                let store = this.part_of("_persistence_for_key", [&session_key]).await?;
                store.call::<Value>("sessions.reopen", [session_id]).await
            };
            if let Err(error) = except(work.await)? {
                let error = error.text();
                if log_prefix.is_empty() {
                    tracing::debug!("Gateway session DB reopen failed for {session_key}: {error}");
                } else {
                    tracing::debug!("{log_prefix}: {error}");
                }
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._adopt_delegate_row",
        |call, session_key: String, session_id: String| async {
            let this = Live::argument(call, "self");
            let store = this.part_of("_persistence_for_key", [&session_key]).await?;
            let is_ours = match store.make("sessions.get", [&session_id]).await? {
                Some(record) => is_child(&record).await?,
                None => false,
            };
            if is_ours {
                let marker = this.other("gateway.session_recovery:CHAT_ADOPTED_MARKER");
                let marker: String = marker.field("").await?;
                let patch = json!({marker: true});
                store
                    .call::<Value>("sessions.patch_model_config", (&session_id, patch))
                    .await?;
            }
            Ok(is_ours)
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._record_gateway_session_peer",
        |call, session_id: String, session_key: String| async {
            write_peer(&Live::argument(call, "self"), &session_id, &session_key).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._adopt_legacy_slack_entry",
        |call, session_key: String| async {
            adopt_old_key(&Live::argument(call, "self"), &session_key).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._finish_route_transition",
        |call, session_key: String, end_session_id: Option<String>, end_reason: String| async {
            let this = Live::argument(call, "self");
            finish(&this, &session_key, end_session_id, &end_reason).await
        }
    ),
    inner!(LOG, |call, before: String, after: String| async {
        let error = Live::argument(call, "error");
        let error: String = error.function("builtins:str", [&error]).await?;
        tracing::warn!("{before}: {error} — {after}");
        Ok(())
    }),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._announce_route",
        |call, session_key: String| async {
            let this = Live::argument(call, "self");
            if let Some(listener) = this.child("route_named").await?
                && let Some(entry) = this.given_or_none("entry")
            {
                let known = (
                    session_key,
                    entry.field::<Value>("session_id").await?,
                    entry.child("origin").await?,
                );
                listener.call::<Value>("", known).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._row_settled",
        |call, session_id: String| async {
            rows_ready(&Live::argument(call, "self"), &[session_id]).await
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._session_create_kwargs",
        |call,
         session_id: Value,
         session_key: Value,
         source_value: Value,
         display_name: Value,
         parent_session_id: Value| async {
            let near = Live::name(call, "gateway.session_recovery:_origin_json");
            let origin = near.given_or_none("origin");
            let names = ["user_id", "chat_id", "chat_type", "thread_id", "profile"];
            let known: [Value; 5] = match &origin {
                Some(origin) => fields(origin, &names).await?,
                None => Default::default(),
            };
            let [user, chat, kind, thread, profile] = known;
            let transport = "gateway.session_identity:transport_profile_of";
            let transport: Value = near.function(transport, [&origin]).await?;
            let origin: Value = near.call("", [&origin]).await?;
            let config =
                is_true(&parent_session_id).then(|| json!({"_reset_from": parent_session_id}));
            Ok(json!({
                "session_id": session_id, "source": source_value, "user_id": user, "session_key": session_key,
                "chat_id": chat, "chat_type": kind, "thread_id": thread, "profile_name": profile,
                "transport_profile": transport, "origin_json": origin, "display_name": display_name,
                "parent_session_id": parent_session_id, "model_config": config,
            }))
        }
    ),
    flow!(
        "gateway.session_recovery:SessionRecoveryMixin._create_session_row",
        |call,
         session_key: String,
         db_create_kwargs: Map<String, Value>,
         display_name: Option<String>| async {
            let this = Live::argument(call, "self");
            let id = db_create_kwargs.get("session_id").cloned();
            let mut new = db_create_kwargs;
            let work = async {
                let origin = new.shift_remove("origin_json").unwrap_or_default();
                let origin: Value = match origin.as_str() {
                    Some(origin) => this.function("json:loads", [origin]).await?,
                    None => Value::Null,
                };
                new.insert("origin".to_owned(), origin);
                let spec = this.other("persistence.conversation.sessions:NewSession");
                let spec = spec.part_of_named("", (), json!(new)).await?;
                let store = this.part_of("_persistence_for_key", [&session_key]).await?;
                store.call::<Value>("sessions.create", [spec]).await?;
                let known = (id, &session_key, this.given_or_none("origin"));
                let named = json!({"display_name": display_name});
                this.call_named::<Value>("_record_gateway_session_peer", known, named)
                    .await
            };
            if let Err(error) = except(work.await)? {
                this.given("log").call::<Value>("", [&error]).await?;
            }
            Ok(())
        }
    ),
];

/// `dataclasses.replace(object, **named)`.
async fn replaced<'a>(object: &Live<'a>, named: Value) -> Step<Live<'a>> {
    object
        .other("dataclasses:replace")
        .part_of_named("", [object], named)
        .await
}

/// The chat whose route a helper agent took. It is only sure when the way from the helper leads to a conversation of
/// the same chat, and the chat had no other conversation after it.
async fn lost_owner(this: &Live<'_>, key: &str, id: String) -> Step<Option<String>> {
    let Some(store) = store_of(this, key).await? else {
        return Ok(None);
    };
    let Some(child) = store.make("sessions.get", [&id]).await? else {
        return Ok(None);
    };
    if !is_child(&child).await? {
        return Ok(None);
    }
    let most = this.other("gateway.run_notifications_ownership:_MAX_DELEGATE_PROVENANCE_HOPS");
    let most: usize = most.field("").await?;
    let mut chain = HashSet::from([id]);
    let child_row = Row::of(&child).await?;
    let mut record = child;
    while is_child(&record).await? {
        let parent = record.part("model_config").await?;
        let parent: Value = parent.call("get", ["_delegate_from"]).await?;
        let Value::String(parent) = parent else {
            return Ok(None);
        };
        if chain.contains(&parent) || chain.len() > most {
            return Ok(None);
        }
        let Some(next) = store.make("sessions.get", [&parent]).await? else {
            return Ok(None);
        };
        chain.insert(parent);
        record = next;
    }
    let owner = Row::of(&record).await?;
    if owner.key.as_deref() != Some(key) || owner.started_at > child_row.started_at {
        return Ok(None);
    }
    if let Some(end) = owner.ended_at
        && (owner.reason.as_deref() != Some("session_switch") || end < child_row.started_at)
    {
        return Ok(None);
    }
    let model = |name: &str| this.other(&format!("persistence.conversation.sessions:{name}"));
    let query = json!({
        "session_key": key, "include_children": true, "project_compression_tips": false,
        "include_archived": true, "include_hidden": true,
    });
    let query = model("SessionQuery").part_of_named("", (), query).await?;
    let window = model("SessionWindow")
        .part_of_named("", (), json!({"limit": null}))
        .await?;
    let named = json!({"compact_rows": true});
    let list = store
        .part_of_named("sessions.list_sessions", (query, window), named)
        .await?;
    for found in list.items().await? {
        let record = found.part("session").await?;
        let row = Row::of(&record).await?;
        if chain.contains(&row.id) || row.key.as_deref() != Some(key) || is_child(&record).await? {
            continue;
        }
        let is_later = match row.ended_at {
            None => true,
            Some(end) => {
                row.started_at > owner.started_at || owner.ended_at.is_some_and(|own| end > own)
            }
        };
        if is_later {
            return Ok(None);
        }
    }
    Ok(Some(owner.id))
}

/// The key of the chat of a message.
async fn key_for(this: &Live<'_>) -> Step<Value> {
    let source = this.given("source");
    let keyed = this
        .given_or_none("key_source")
        .unwrap_or_else(|| source.clone());
    let threads = |name: &str| this.other(&format!("gateway.session_dm_threads:{name}"));
    let config = this.part("config").await?;
    let extra = threads("telegram_extra_for")
        .make("", (&keyed, &config))
        .await?;
    let find = this
        .callback(FIND_STORE, json!({"store": this, "keyed": keyed}), &[])
        .await?;
    let chat = threads("dm_thread_key_source")
        .make("", (&keyed, extra, find))
        .await?;
    let setting = async |name: &str, or: bool| {
        let value: Value = this
            .function("builtins:getattr", (&config, name, or))
            .await?;
        Ok::<_, HermesError>(value)
    };
    let named = json!({
        "group_sessions_per_user": setting("group_sessions_per_user", true).await?,
        "thread_sessions_per_user": setting("thread_sessions_per_user", false).await?,
        "profile": this.call::<Value>("_resolve_profile_for_key", [&source]).await?,
    });
    this.other("gateway.session:build_session_key")
        .call_named("", [chat], named)
        .await
}

/// Whether a conversation belongs to the Slack team of the message. A row that names no team is not sure enough.
fn is_same_team(row: &Value, app: &Value, kind: &Value, team: &Value) -> bool {
    if !is_word(app, "slack") || kind == "dm" || !is_true(team) {
        return true;
    }
    let origin = row
        .get("origin_json")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Ok(Value::Object(origin)) = crate::gateway::python::parse(origin) else {
        return false;
    };
    let known = origin.get("scope_id").or_else(|| origin.get("guild_id"));
    equal(known.unwrap_or(&Value::Null), team)
}

/// The time in a row. A time that Python cannot read gives `None`.
async fn moment<'a>(near: &Live<'a>, value: &Value) -> Step<Option<Live<'a>>> {
    let seconds = near.function::<f64>("builtins:float", [value]).await;
    let time = match seconds {
        Ok(seconds) => {
            let read = near.other("gateway.session_recovery:datetime.fromtimestamp");
            read.part_of("", [seconds]).await
        }
        Err(error) => Err(error),
    };
    match time {
        Ok(time) => Ok(Some(time)),
        Err(error) => {
            let classes = [
                "builtins:TypeError",
                "builtins:ValueError",
                "builtins:OSError",
            ];
            if is_a(near, &error, &classes).await? {
                Ok(None)
            } else {
                Err(error)
            }
        }
    }
}

/// A route that a row of the database gives back.
async fn entry_from<'a>(source: &Live<'a>, row: &Value, key: &str) -> Step<Live<'a>> {
    let of = |name: &str| row.get(name).unwrap_or(&Value::Null);
    let Some(id) = row.get("id") else {
        return Err(HermesError::new("builtins:KeyError", "id"));
    };
    let started_at = match moment(source, of("started_at")).await? {
        Some(time) => time,
        // A wrong time must look old, and never new.
        None => {
            source
                .other("gateway.session_recovery:datetime.fromtimestamp")
                .part_of("", [0])
                .await?
        }
    };
    let last = of("last_activity_at");
    let updated_at = if last.is_null() {
        None
    } else {
        moment(source, last).await?
    };
    let had_activity = match of("_has_messages") {
        Value::Null => is_true(of("message_count")) || !last.is_null(),
        known => is_true(known),
    };
    let transport = "gateway.session_identity:transport_profile_of";
    let named = json!({
        "session_key": key, "session_id": shown(id), "created_at": started_at,
        "updated_at": updated_at.as_ref().unwrap_or(&started_at), "origin": source,
        "display_name": source.child("chat_name").await?, "platform": source.child("platform").await?,
        "chat_type": source.field::<Value>("chat_type").await?, "reset_had_activity": had_activity,
        "transport_profile": source.function::<Value>(transport, [source]).await?,
    });
    source
        .other("gateway.session:SessionEntry")
        .part_of_named("", (), named)
        .await
}

/// The columns that the search for a lost route reads.
async fn row_from(found: &Live<'_>) -> Step<Value> {
    let row = found.part("session").await?;
    let names = [
        "session_id",
        "session_key",
        "started_at",
        "last_activity_at",
        "message_count",
    ];
    let [id, key, started_at, last, count]: [Value; 5] = fields(&row, &names).await?;
    let origin: Value = match row.child("origin").await? {
        Some(origin) => {
            row.function("json:dumps", [made("builtins:dict", &[origin])])
                .await?
        }
        None => Value::Null,
    };
    Ok(json!({
        "id": id, "session_key": key, "started_at": started_at, "last_activity_at": last,
        "message_count": count, "_has_messages": found.field::<Value>("has_messages").await?,
        "origin_json": origin,
    }))
}

/// The conversation of a key, for messages that waited while the gateway stopped. It never makes a new one.
async fn find_for_key<'a>(
    this: &Live<'a>,
    key: Option<String>,
    not_after: Option<f64>,
) -> Step<Option<Tuple<(Value, Live<'a>)>>> {
    let Some(key) = key.filter(|key| !key.is_empty()) else {
        return Ok(None);
    };
    let Some(store) = store_of(this, &key).await? else {
        return Ok(None);
    };
    let id: Value = this.call("peek_session_id", [&key]).await?;
    if is_true(&id) {
        return Ok(Some(Tuple { items: (id, store) }));
    }
    let mut parts = key.split(':');
    let app = if parts.next() == Some("agent") {
        parts.nth(1)
    } else {
        None
    };
    let Some(app) = app.filter(|app| !app.is_empty()) else {
        return Ok(None);
    };
    // An error goes on to the caller. `None` says for sure that there is no such conversation.
    let named = json!({"source": app, "session_key": key, "raise_on_lookup_error": true});
    let row: Value = this.call_named("_peer_row", [&store], named).await?;
    let Some(id) = row.get("id").filter(|id| is_true(id)) else {
        return Ok(None);
    };
    // The time of the file has whole seconds, and the time of the row has parts of a second.
    if let Some(latest) = not_after
        && let Some(started_at) = row.get("started_at").and_then(number)
        && started_at.floor() > latest.trunc()
    {
        return Ok(None);
    }
    Ok(Some(Tuple {
        items: (json!(shown(id)), store),
    }))
}

/// The lost route of a chat, and whether it had the old key of Slack.
async fn query<'a>(this: &Live<'a>, key: &str, mut named: Value) -> Step<Option<(Live<'a>, bool)>> {
    named["session_key"] = json!(key);
    named["source"] = json!(this.given("source"));
    named["now"] = json!(this.given("now"));
    let found = this
        .part_of_named("_query_recoverable_row", (), named)
        .await?;
    let Some(entry) = found.item(0).await? else {
        return Ok(None);
    };
    Ok(Some((entry, found.value(1).await?)))
}

async fn record_peer(this: &Live<'_>, entry: &Live<'_>, key: &str, source: &Live<'_>) -> Step<()> {
    let (id, name): (Value, Value) = fields(entry, &["session_id", "display_name"]).await?;
    let named = json!({"display_name": name});
    let known = (id, key, source);
    this.call_named::<Value>("_record_gateway_session_peer", known, named)
        .await
        .map(drop)
}

async fn query_row<'a>(
    this: &Live<'a>,
    key: &str,
    raises: bool,
) -> Step<Tuple<(Option<Live<'a>>, bool)>> {
    let source = this.given("source");
    let nothing = || {
        Ok(Tuple {
            items: (None, false),
        })
    };
    let find = async |key: &str, by_peer: bool| {
        let named = json!({
            "session_key": key, "source": source, "allow_peer_fallback": by_peer, "raise_on_lookup_error": raises,
        });
        this.call_named::<Value>("_find_gateway_session_row", (), named)
            .await
    };
    let old: Option<String> = this.call("_legacy_slack_session_key", [&source]).await?;
    let mut row = find(key, old.is_none()).await?;
    let mut is_moved = false;
    if !is_true(&row)
        && let Some(old) = old.filter(|old| !old.is_empty())
        && this.call("_claim_legacy_slack_key", [&old]).await?
    {
        row = find(&old, false).await?;
        is_moved = is_true(&row);
    }
    if !row.is_object() {
        return nothing();
    }
    if !this
        .call::<bool>("_recovered_row_matches_source_scope", (&row, &source))
        .await?
    {
        return nothing();
    }
    let named = json!({"requested_session_key": key, "recovered": row});
    let is_ours: bool = this
        .call_named("_recovered_row_allowed_for_active_profile", (), named)
        .await?;
    if !is_ours {
        let other = shown(row.get("session_key").unwrap_or(&Value::Null));
        tracing::warn!(
            "Gateway session DB recovery ignored {other} for {key} because the row belongs to a different profile"
        );
        return nothing();
    }
    let named = json!({"row": row, "session_key": key, "source": source, "now": this.given("now")});
    let entry = this
        .make_named("_create_entry_from_recovered_row", (), named)
        .await?;
    Ok(Tuple {
        items: (entry, is_moved),
    })
}

/// Writes to the row of a conversation which chat it belongs to.
async fn write_peer(this: &Live<'_>, id: &str, key: &str) -> Step<()> {
    let Some(store) = store_of(this, key).await? else {
        return Ok(());
    };
    let Some(source) = this.given_or_none("source") else {
        return Ok(());
    };
    let columns = [
        "platform.value",
        "user_id",
        "chat_id",
        "chat_type",
        "thread_id",
        "chat_name",
    ];
    let [app, user, chat, kind, thread, name]: [Value; 6] = fields(&source, &columns).await?;
    let app: Value = this
        .function("gateway.session_api:api_storage_source", (&store, id, app))
        .await?;
    let find = "gateway.session_a2a:storage_source";
    let app: Value = this.function(find, (&store, &source, id, app)).await?;
    let given = |name: &str| this.given_or_none(name);
    let work = async {
        let is_app = "gateway.session_route_recovery:_messaging_platform";
        let is_app = this.made_by(is_app, [&app]).await?.is_some();
        let origin: Value = this
            .function("gateway.session_recovery:_origin_json", [&source])
            .await?;
        let transport = match given("transport_profile") {
            Some(profile) if profile.is_true().await? => Some(profile),
            _ => {
                this.made_by("gateway.session_identity:transport_profile_of", [&source])
                    .await?
            }
        };
        let name = match given("display_name") {
            Some(given) if given.is_true().await? => json!(given),
            _ => name,
        };
        let ancestors = given("include_compression_ancestors");
        let named = json!({
            "source": app, "user_id": user, "session_key": key, "chat_id": chat, "chat_type": kind,
            "thread_id": thread, "display_name": name, "origin_json": origin,
            "include_compression_ancestors": ancestors, "messaging_lane": is_app, "transport_profile": transport,
        });
        store
            .call_named::<Value>("routing.record_session_peer", [id], named)
            .await
    };
    if let Err(error) = except(work.await)? {
        tracing::debug!(
            "Gateway session peer record failed for {key}: {}",
            error.text()
        );
    }
    Ok(())
}

/// Moves a route of Slack from its old key, which had no team, to the new one. A second team with the same numbers must
/// not get the same conversation, so the route moves only once.
async fn adopt_old_key(this: &Live<'_>, key: &str) -> Step<()> {
    let source = this.given("source");
    let old: Option<String> = this.call("_legacy_slack_session_key", [&source]).await?;
    let Some(old) = old.filter(|old| !old.is_empty()) else {
        return Ok(());
    };
    this.call::<Value>("_ensure_loaded", ()).await?;
    let work = async {
        let entry = entry_of(this, &old).await?;
        if this.call("_entries.__contains__", [key]).await? {
            return Ok(None);
        }
        let Some(entry) = entry else {
            return Ok(None);
        };
        let team: Option<Value> = entry.known_field("origin.scope_id").await?;
        let (wanted, kind): (Value, Value) = fields(&source, &["scope_id", "chat_type"]).await?;
        let is_same = match team {
            Some(team) => equal(&team, &wanted),
            None => kind == "dm",
        };
        if !is_same || !this.call::<bool>("_claim_legacy_slack_key", [&old]).await? {
            return Ok(None);
        }
        // This drops the number of the old key too. So a save of the old key that still runs changes nothing.
        this.call::<Value>("_state.drop_routes_locked", [[&old]])
            .await?;
        entry.set("session_key", key).await?;
        entry.set("origin", &source).await?;
        entry
            .set("platform", source.child("platform").await?)
            .await?;
        entry.set("chat_type", kind).await?;
        this.put("_entries", key, &entry).await?;
        Ok(Some((
            entry,
            this.part_of("_routing_save_locked", [key]).await?,
        )))
    };
    let moved = this.hold("_lock", work).await?;
    if let Some((entry, save)) = moved {
        super::persist(this, &save).await?;
        record_peer(this, &entry, key, &source).await?;
    }
    Ok(())
}

/// Ends the old conversation in the database and makes the row of the new one. An error is only a warning, because the
/// next message writes the row again.
async fn finish(this: &Live<'_>, key: &str, end: Option<String>, reason: &str) -> Step<()> {
    let end = end.filter(|end| !end.is_empty());
    if let Some(end) = &end {
        let close = "hermes_cli.observability.relay_shared_metrics:close_session_run";
        this.function::<Value>(close, [end]).await?;
    }
    let during: String = this.given("during").field("").await?;
    let log = async |before: String, after: &str| {
        this.callback(LOG, json!({"before": before, "after": after}), &["error"])
            .await
    };
    if store_of(this, key).await?.is_some()
        && let Some(end) = &end
    {
        let log = log(
            format!("Failed to end predecessor session row {end} for {key}{during}"),
            "the old row remains open and may win restart recovery until the next successful peer refresh",
        );
        let named = json!({"log": log.await?});
        this.call_named::<Value>("_promote_session_reset", (key, end, reason), named)
            .await?;
    }
    let new = this.given_or_none("create_kwargs");
    let has_new = match &new {
        Some(new) => new.is_true().await?,
        None => false,
    };
    if store_of(this, key).await?.is_some()
        && let Some(new) = new.filter(|_| has_new)
    {
        let id: Value = new.call("get", ["session_id"]).await?;
        let log = log(
            format!(
                "Failed to create session row {} for {key}{during}",
                shown(&id)
            ),
            "deferring to the self-healing peer refresh on the next turn",
        );
        let named = json!({"log": log.await?});
        let known = (
            key,
            new,
            this.given_or_none("origin"),
            this.given_or_none("display_name"),
        );
        this.call_named::<Value>("_create_session_row", known, named)
            .await?;
    }
    Ok(())
}
