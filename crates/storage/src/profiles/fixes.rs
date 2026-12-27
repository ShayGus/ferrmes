//! The changes inside one file. Each one looks again at what it changes, because the plan can be old.

use std::collections::BTreeSet;

use ferrmes_types::{Json, JsonObject};
use rusqlite::{Connection, OptionalExtension, Transaction};

use super::{
    Counts,
    keys::{LEGACY, key_profile, namespace},
    store::{
        API_BINDING, POLICY, ProfileStore, Route, Topic, columns_of, legacy_tail, object, text,
    },
};
use crate::StoreError;

impl ProfileStore {
    /// Gives the chat the label of the profile in its key.
    pub(super) fn relabel(&self, chat: &str) -> Result<usize, StoreError> {
        self.open()?.write(|tx| {
            let key = tx
                .query_row(
                    "SELECT session_key FROM sessions WHERE id = ?",
                    [chat],
                    |row| text(row, "session_key"),
                )
                .optional()?
                .flatten();
            let Some(profile) = key.as_deref().and_then(key_profile) else {
                return Ok(0);
            };
            Ok(tx.execute(
                "UPDATE sessions SET profile_name = ?1 WHERE id = ?2 AND profile_name IS NOT ?1",
                [profile, chat],
            )?)
        })
    }

    /// Takes away the parent, if it still has the key of another profile.
    pub(super) fn sever_parent(&self, chat: &str) -> Result<usize, StoreError> {
        self.open()?.write(|tx| {
            let keys = tx
                .query_row(
                    "SELECT s.session_key AS own, p.session_key AS parent FROM sessions s
                     JOIN sessions p ON p.id = s.parent_session_id WHERE s.id = ?",
                    [chat],
                    |row| Ok((text(row, "own")?, text(row, "parent")?)),
                )
                .optional()?;
            let Some((Some(own), Some(parent))) = keys else {
                return Ok(0);
            };
            let is_crossed = key_profile(&own)
                .zip(key_profile(&parent))
                .is_some_and(|(own, parent)| own != parent);
            if !is_crossed {
                return Ok(0);
            }
            Ok(tx.execute(
                "UPDATE sessions SET parent_session_id = NULL WHERE id = ?",
                [chat],
            )?)
        })
    }

    /// Changes `agent:main:…` to the keys of this profile: in the chat, in its receipts and in its routes. All of it is
    /// one transaction, so a crash leaves no chat with two keys. Returns the number of chats that got a new key.
    pub(super) fn rekey(&self, chat: &str, profile: &str) -> Result<usize, StoreError> {
        let namespace = format!("{}:", namespace(profile));
        self.open()?.write(|tx| {
            let mut routes = BTreeSet::from([format!("{LEGACY}local:dm:{chat}")]);
            let row = tx
                .query_row(
                    "SELECT session_key, origin_json FROM sessions WHERE id = ?",
                    [chat],
                    |row| Ok((text(row, "session_key")?, text(row, "origin_json")?)),
                )
                .optional()?;
            let mut changed = 0;
            if let Some((Some(key), origin)) = row {
                let stamped = stamp_origin(origin.as_deref(), profile);
                let origin = stamped.as_ref().map(Json::as_str).or(origin.as_deref());
                if let Some(tail) = key.strip_prefix(LEGACY) {
                    changed = tx.execute(
                        "UPDATE sessions SET session_key = ?, profile_name = ?, origin_json = ? WHERE id = ?",
                        (format!("{namespace}{tail}"), profile, origin, chat),
                    )?;
                    routes.insert(key);
                } else if key.starts_with(&namespace) && stamped.is_some() {
                    // An older repair changed only the key.
                    tx.execute("UPDATE sessions SET origin_json = ? WHERE id = ?", (origin, chat))?;
                }
            }
            for prefix in [POLICY, API_BINDING] {
                rekey_receipt(tx, &format!("{prefix}{chat}"), &namespace, profile, &mut routes)?;
            }
            for route in &routes {
                rekey_routes(tx, route, &namespace, profile)?;
            }
            Ok(changed)
        })
    }

    pub(super) fn delete_route(&self, scope: &str, key: &str) -> Result<usize, StoreError> {
        self.open()?.write(|tx| {
            Ok(tx.execute(
                "DELETE FROM gateway_routing WHERE scope = ? AND session_key = ?",
                [scope, key],
            )?)
        })
    }

    /// A route that is there already stays, because the gateway uses it.
    pub(super) fn adopt_route(&self, route: &Route) -> Result<usize, StoreError> {
        self.open()?.write(|tx| {
            Ok(tx.execute(
                "INSERT OR IGNORE INTO gateway_routing (scope, session_key, entry_json, updated_at)
                 VALUES (?, ?, ?, ?)",
                (
                    &route.scope,
                    &route.session_key,
                    &route.entry,
                    &route.updated_at,
                ),
            )?)
        })
    }

    /// Gives the topic the label of its profile. If that profile has the topic too, the old row goes away.
    pub(super) fn relabel_topic(&self, topic: &Topic) -> Result<Counts, StoreError> {
        let place = (&topic.key_profile, &topic.chat, &topic.thread);
        self.open()?.write(|tx| {
            let is_double = tx
                .prepare(
                    "SELECT 1 FROM telegram_dm_topic_bindings
                     WHERE profile_name = ? AND chat_id = ? AND thread_id = ?",
                )?
                .exists(place)?;
            let (mut relabelled, mut removed, mut modes) = (0, 0, 0);
            if is_double {
                removed = tx.execute(
                    "DELETE FROM telegram_dm_topic_bindings
                     WHERE profile_name = 'default' AND chat_id = ? AND thread_id = ?",
                    [&topic.chat, &topic.thread],
                )?;
            } else {
                relabelled = tx.execute(
                    "UPDATE telegram_dm_topic_bindings SET profile_name = ?
                     WHERE profile_name = 'default' AND chat_id = ? AND thread_id = ?",
                    place,
                )?;
            }
            let chat = [&topic.key_profile, &topic.chat];
            let has_modes = columns_of(tx, "telegram_dm_topic_mode")?
                .iter()
                .any(|name| name == "profile_name");
            if has_modes
                && !tx
                    .prepare(
                        "SELECT 1 FROM telegram_dm_topic_mode WHERE profile_name = ? AND chat_id = ?",
                    )?
                    .exists(chat)?
            {
                modes = tx.execute(
                    "UPDATE telegram_dm_topic_mode SET profile_name = ?
                     WHERE profile_name = 'default' AND chat_id = ?",
                    chat,
                )?;
            }
            Ok(vec![
                ("bindings_relabelled", relabelled),
                ("bindings_duplicates_removed", removed),
                ("mode_rows_relabelled", modes),
            ])
        })
    }
}

/// The origin with this profile, or `None` if nothing changes. A text that is no object stays as it is.
fn stamp_origin(origin: Option<&str>, profile: &str) -> Option<Json> {
    let mut origin = object(origin)?;
    stamp(&mut origin, profile).then(|| (&origin).into())
}

fn stamp(origin: &mut JsonObject, profile: &str) -> bool {
    let profile = Json::from(profile);
    let is_new = origin.get("profile") != Some(&profile);
    if is_new {
        origin.insert("profile", profile);
    }
    is_new
}

/// Changes the key and the origin of a route entry. Returns the old key if it was one of the default profile, and
/// whether anything changed.
fn rekey_entry(entry: &mut JsonObject, namespace: &str, profile: &str) -> (Option<String>, bool) {
    let tail = legacy_tail(entry, "session_key");
    if let Some(tail) = &tail {
        let key = format!("{namespace}{tail}");
        entry.insert("session_key", key.as_str().into());
    }
    let mut changed = tail.is_some();
    if let Some(mut origin) = entry.get("origin").and_then(Json::to_object)
        && stamp(&mut origin, profile)
    {
        entry.insert("origin", (&origin).into());
        changed = true;
    }
    (tail.map(|tail| format!("{LEGACY}{tail}")), changed)
}

fn rekey_receipt(
    tx: &Transaction<'_>,
    name: &str,
    namespace: &str,
    profile: &str,
    routes: &mut BTreeSet<String>,
) -> Result<(), StoreError> {
    let value = tx
        .query_row(
            "SELECT value FROM state_meta WHERE key = ?",
            [name],
            |row| text(row, "value"),
        )
        .optional()?
        .flatten();
    let Some(mut receipt) = object(value.as_deref()) else {
        return Ok(());
    };
    let mut changed = false;
    if let Some(tail) = legacy_tail(&receipt, "route") {
        let route = format!("{namespace}{tail}");
        receipt.insert("route", route.as_str().into());
        routes.insert(format!("{LEGACY}{tail}"));
        changed = true;
    }
    if let Some(mut entry) = receipt.get("entry").and_then(Json::to_object) {
        let (route, is_new) = rekey_entry(&mut entry, namespace, profile);
        routes.extend(route);
        if is_new {
            receipt.insert("entry", (&entry).into());
            changed = true;
        }
    }
    if changed {
        tx.execute(
            "UPDATE state_meta SET value = ? WHERE key = ?",
            [Json::from(&receipt).as_str(), name],
        )?;
    }
    Ok(())
}

/// Changes the key of a route in each scope. A row that has the new key already wins, and the old one goes away.
fn rekey_routes(
    conn: &Connection,
    route: &str,
    namespace: &str,
    profile: &str,
) -> Result<(), StoreError> {
    let Some(tail) = route.strip_prefix(LEGACY) else {
        return Ok(());
    };
    let key = format!("{namespace}{tail}");
    let rows: Vec<(i64, String, Option<String>)> = conn
        .prepare(
            "SELECT rowid AS number, scope, entry_json FROM gateway_routing WHERE session_key = ?",
        )?
        .query_map([route], |row| {
            Ok((
                row.get("number")?,
                row.get("scope")?,
                text(row, "entry_json")?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (number, scope, entry) in rows {
        let has_new = conn
            .prepare(
                "SELECT 1 FROM gateway_routing WHERE scope = ? AND session_key = ? AND rowid <> ?",
            )?
            .exists((&scope, &key, number))?;
        if has_new {
            conn.execute("DELETE FROM gateway_routing WHERE rowid = ?", [number])?;
            continue;
        }
        conn.execute(
            "UPDATE gateway_routing SET session_key = ? WHERE rowid = ?",
            (&key, number),
        )?;
        if let Some(mut entry) = object(entry.as_deref())
            && rekey_entry(&mut entry, namespace, profile).1
        {
            conn.execute(
                "UPDATE gateway_routing SET entry_json = ? WHERE rowid = ?",
                (Json::from(&entry).as_str(), number),
            )?;
        }
    }
    Ok(())
}
