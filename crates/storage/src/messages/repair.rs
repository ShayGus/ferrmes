//! Hermes transcript ownership and replay matching (MIT, see `test-kit/HERMES-LICENSE`).

use blake2::{
    Blake2b,
    digest::{Digest, consts::U16},
};
use ferrmes_types::{
    BatchMessage, BatchReplay, Content, Json, MessageId, ProviderJson, Role, SessionId, Timestamp,
    Wtf8,
};
use rusqlite::{
    Row, Transaction, params_from_iter,
    types::{Value, ValueRef},
};

use super::{
    Appended, CanonicalRow, Fields, RowDisposition, checkpoints, insert::NewRow, links, read,
    uid_or_random, view::without_notes,
};
use crate::{
    StoreError,
    columns::{Cells, is_truthy},
    hermes_format::{content_to_cell, repr::float_repr, strip},
};

// The order and type tags are part of the version carried by a Hermes replay.
const OWNED: &[&str] = &[
    "content",
    "tool_call_id",
    "tool_calls",
    "tool_name",
    "effect_disposition",
    "token_count",
    "finish_reason",
    "reasoning",
    "reasoning_content",
    "reasoning_details",
    "codex_message_items",
    "observed",
    "_compressed_summary",
    "absorbed_message_uids",
    "tool_call_uids",
];
const META: &[&str] = &[
    "api_content",
    "codex_reasoning_items",
    "platform_message_id",
    "display_kind",
    "display_metadata",
];
const BY_ID: &str = "SELECT * FROM messages WHERE session_id = ? AND id = ?";
const LOGICAL: &str = "SELECT * FROM messages WHERE session_id = ? AND active = 1 AND role = ? AND message_uid = ? ORDER BY id DESC LIMIT 1";

pub(super) fn snapshot(row: &Row<'_>) -> rusqlite::Result<String> {
    let mut digest = Blake2b::<U16>::new();
    for column in OWNED {
        let (tag, bytes) = match row.get_ref(*column)? {
            ValueRef::Null => {
                digest.update(b"N");
                continue;
            }
            ValueRef::Blob(bytes) => (b'B', std::borrow::Cow::Borrowed(bytes)),
            ValueRef::Text(bytes) => (b'S', std::borrow::Cow::Borrowed(bytes)),
            ValueRef::Integer(number) => (b'I', number.to_string().into_bytes().into()),
            ValueRef::Real(number) => (b'F', float_repr(number).into_bytes().into()),
        };
        digest.update([tag]);
        digest.update((bytes.len() as u64).to_be_bytes());
        digest.update(bytes);
    }
    Ok(base16ct::lower::encode_string(&digest.finalize()))
}

pub(super) fn inserted_snapshot(tx: &Transaction<'_>, id: MessageId) -> rusqlite::Result<String> {
    tx.prepare_cached("SELECT * FROM messages WHERE id = ?")?
        .query_row([id.get()], snapshot)
}

pub(super) fn later_checkpoints(
    tx: &Transaction<'_>,
    session: &SessionId,
    messages: &[BatchMessage],
) -> Result<Vec<i64>, StoreError> {
    let mut limits = vec![0; messages.len()];
    let mut newest = 0;
    for (index, message) in messages.iter().enumerate().rev() {
        let fields = Fields::from(&message.message.body);
        if !matches!(
            message.replay,
            BatchReplay::Restored {
                tool_write_retry: true
            }
        ) || *fields.role != Role::Assistant
        {
            continue;
        }
        limits[index] = newest;
        if !checkpoints::has_checkpoint(fields) {
            continue;
        }
        let Some(ProviderJson::Value(items)) = fields
            .reasoning
            .and_then(|r| r.codex_reasoning_items.as_ref())
        else {
            continue;
        };
        let Some(uid) = message
            .message
            .uid
            .as_ref()
            .and_then(|uid| uid.as_wtf8().as_str().ok())
        else {
            continue;
        };
        let id: i64 = tx.prepare_cached("SELECT COALESCE(MAX(id), 0) FROM messages WHERE session_id = ? AND active = 1 AND role = 'assistant' AND message_uid = ? AND codex_reasoning_items = ?")?
            .query_row((session.as_str(), uid, items.as_str()), |row| row.get(0))?;
        newest = newest.max(id);
    }
    Ok(limits)
}

pub(super) fn existing(
    tx: &Transaction<'_>,
    session: &SessionId,
    item: &BatchMessage,
    warnings: &mut Vec<&'static str>,
) -> Result<Option<Appended>, StoreError> {
    let fields = Fields::from(&item.message.body).in_batch();
    match &item.replay {
        BatchReplay::Addressed { target, snapshot } => {
            let mut query = tx.prepare_cached(BY_ID)?;
            let mut rows = query.query((session.as_str(), target.get()))?;
            let Some(row) = rows.next()? else {
                return Ok(None);
            };
            if row.get_ref("role")? != ValueRef::Text(fields.role.as_str().as_bytes()) {
                return Ok(None);
            }
            if !is_truthy(row.get_ref("active")?)
                && row.get_ref("display_identity")? != ValueRef::Null
                && let Some(clone) = active_clone(tx, session, row)?
            {
                let mut clones = tx.prepare_cached(BY_ID)?;
                if let Some(clone) = clones.query((session.as_str(), clone))?.next()? {
                    return repair(
                        tx,
                        session,
                        item,
                        fields,
                        clone,
                        snapshot.as_deref(),
                        warnings,
                    )
                    .map(Some);
                }
            }
            repair(
                tx,
                session,
                item,
                fields,
                row,
                snapshot.as_deref(),
                warnings,
            )
            .map(Some)
        }
        BatchReplay::Logical { snapshot } => {
            let Some(uid) = item
                .message
                .uid
                .as_ref()
                .and_then(|uid| uid.as_wtf8().as_str().ok())
            else {
                return Ok(None);
            };
            let mut query = tx.prepare_cached(LOGICAL)?;
            let mut rows = query.query((session.as_str(), fields.role.as_str(), uid))?;
            rows.next()?
                .map(|row| repair(tx, session, item, fields, row, Some(snapshot), warnings))
                .transpose()
        }
        BatchReplay::Restored { .. } | BatchReplay::Fresh => Ok(None),
    }
}

pub(super) fn restored(
    tx: &Transaction<'_>,
    session: &SessionId,
    item: &BatchMessage,
    fields: Fields<'_>,
    checkpoint_limit: i64,
    warnings: &mut Vec<&'static str>,
) -> Result<bool, StoreError> {
    let Some(uid) = &item.message.uid else {
        return Ok(false);
    };
    let uid_text = uid
        .as_wtf8()
        .as_str()
        .map_err(|_| StoreError::HalfCharacter)?;
    let mut query = tx.prepare_cached(
        "SELECT * FROM messages WHERE session_id = ? AND active = 1 AND message_uid = ?",
    )?;
    let mut rows = query.query((session.as_str(), uid_text))?;
    while let Some(row) = rows.next()? {
        let time = Timestamp::from_secs_f64(row.get("timestamp")?);
        let values = NewRow {
            session,
            fields,
            details: &item.message.details,
            data_use: &item.data_use,
            timestamp: time,
            uid,
            links: &item.links,
        }
        .values()?;
        let mut same = true;
        for (column, value) in &values {
            if !OWNED.contains(column)
                && !matches!(*column, "api_content" | "codex_reasoning_items")
            {
                continue;
            }
            if matches!(
                *column,
                "token_count" | "_compressed_summary" | "absorbed_message_uids" | "tool_call_uids"
            ) && !is_truthy(ValueRef::from(value))
            {
                continue;
            }
            let raw = row.get_ref(*column)?;
            if raw == ValueRef::from(value) {
                continue;
            }
            if *column == "codex_reasoning_items"
                && row.get_ref("role")? == ValueRef::Text(b"assistant")
                && row.get::<_, i64>("id")? < checkpoint_limit
                && let Some(ProviderJson::Value(items)) = fields
                    .reasoning
                    .and_then(|r| r.codex_reasoning_items.as_ref())
                && let Some(checkpoints::Pruned(kept)) = checkpoints::without_checkpoints(items)
                && raw
                    == kept.as_ref().map_or(ValueRef::Null, |items| {
                        ValueRef::Text(items.as_str().as_bytes())
                    })
            {
                continue;
            }
            if *column == "content" {
                let mut loaded = read::content(raw, warnings)?;
                if matches!(row.get_ref("role")?, ValueRef::Text(b"user" | b"assistant"))
                    && let Content::Text(text) = &mut loaded
                {
                    *text = without_notes(text);
                }
                if *value == content_to_cell(&loaded)? {
                    continue;
                }
            }
            same = false;
            break;
        }
        if same {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn restored_outcome(
    tx: &Transaction<'_>,
    session: &SessionId,
    item: &BatchMessage,
) -> Result<Option<Appended>, StoreError> {
    let Some(uid) = item
        .message
        .uid
        .as_ref()
        .and_then(|uid| uid.as_wtf8().as_str().ok())
    else {
        return Ok(None);
    };
    let fields = Fields::from(&item.message.body);
    let mut query = tx.prepare_cached(LOGICAL)?;
    let mut rows = query.query((session.as_str(), fields.role.as_str(), uid))?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let mut cells = Cells::new(row)?;
    let links = restored_links(&item.links, &read::message_links(&mut cells)?);
    Ok(Some(Appended {
        id: MessageId::new(row.get("id")?),
        timestamp: Timestamp::from_secs_f64(row.get("timestamp")?),
        uid: cells.id("message_uid")?,
        links,
        disposition: RowDisposition::Repaired,
        snapshot: Some(snapshot(row)?),
        canonical: None,
    }))
}

fn restored_links(
    live: &ferrmes_types::MessageLinks,
    stored: &ferrmes_types::MessageLinks,
) -> ferrmes_types::MessageLinks {
    use ferrmes_types::CallUids;
    let mut links = live.clone();
    for (key, value) in &stored.tool_calls {
        if let (Some(CallUids::Each(live)), CallUids::One(stored)) =
            (links.tool_calls.get(key), value)
            && live.contains(stored)
        {
            continue;
        }
        links.tool_calls.insert(key.clone(), value.clone());
    }
    links.answered_call = stored.answered_call.clone().or(links.answered_call);
    links
}

fn active_clone(
    tx: &Transaction<'_>,
    session: &SessionId,
    row: &Row<'_>,
) -> rusqlite::Result<Option<i64>> {
    let payload =
        OWNED
            .iter()
            .chain(META)
            .copied()
            .chain(["role", "display_identity", "timestamp"]);
    let predicate = payload
        .clone()
        .map(|column| format!("{column} IS ?"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let values = payload
        .map(|column| row.get_ref(column))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut query = tx.prepare_cached(&format!("SELECT id FROM messages WHERE session_id = ? AND id != ? AND active = 1 AND {predicate} LIMIT 2"))?;
    let id = row.get_ref("id")?;
    let mut rows = query.query(params_from_iter(
        [ValueRef::Text(session.as_str().as_bytes()), id]
            .into_iter()
            .chain(values),
    ))?;
    let first = rows.next()?.map(|row| row.get(0)).transpose()?;
    if rows.next()?.is_some() {
        Ok(None)
    } else {
        Ok(first)
    }
}

fn repair(
    tx: &Transaction<'_>,
    session: &SessionId,
    item: &BatchMessage,
    fields: Fields<'_>,
    row: &Row<'_>,
    expected: Option<&str>,
    warnings: &mut Vec<&'static str>,
) -> Result<Appended, StoreError> {
    let id = MessageId::new(row.get("id")?);
    let time = Timestamp::from_secs_f64(row.get("timestamp")?);
    let adopted = if let Some(expected) = expected {
        if snapshot(row)? == expected {
            rewrite_owned(tx, session, item, row, id, time, warnings)?;
            false
        } else {
            true
        }
    } else {
        false
    };
    let mut canonical = None;
    if expected.is_none() && *fields.role == Role::Assistant {
        let old = row.get_ref("content")?;
        let content = read::content(old, warnings)?;
        if blank(&content) {
            tx.execute(
                "UPDATE messages SET content = ? WHERE id = ? AND session_id = ? AND content IS ?",
                (
                    content_to_cell(fields.content)?,
                    id.get(),
                    session.as_str(),
                    old,
                ),
            )?;
        } else {
            // Hermes decodes again when returning the canonical content to the caller.
            canonical = Some(CanonicalRow::Content(read::content(old, warnings)?));
        }
    }
    let mut query = tx.prepare_cached(BY_ID)?;
    let mut rows = query.query((session.as_str(), id.get()))?;
    let final_row = rows.next()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let mut cells = Cells::new(final_row)?;
    let links = restored_links(&item.links, &read::message_links(&mut cells)?);
    let uid = cells
        .id("message_uid")?
        .or_else(|| item.message.uid.clone());
    if adopted {
        let stored = read::repaired_message(cells, warnings)?;
        canonical = Some(CanonicalRow::Version(Box::new(stored)));
    } else if expected.is_some() {
        let wants_kind = item.message.details.display_kind.is_none();
        let wants_metadata = item.message.details.display_metadata.is_empty();
        if (wants_kind && final_row.get_ref("display_kind")? != ValueRef::Null)
            || (wants_metadata && final_row.get_ref("display_metadata")? != ValueRef::Null)
        {
            let stored = read::repaired_message(cells, warnings)?;
            let kind = wants_kind.then_some(stored.details.display_kind).flatten();
            let values = if wants_metadata {
                read::metadata(final_row.get_ref("display_metadata")?, &mut Vec::new())?
            } else {
                None
            };
            canonical = Some(CanonicalRow::Metadata { kind, values });
        }
    }
    Ok(Appended {
        id,
        timestamp: time,
        uid,
        links,
        snapshot: Some(snapshot(final_row)?),
        disposition: if matches!(
            canonical,
            Some(CanonicalRow::Content(_) | CanonicalRow::Version(_))
        ) {
            RowDisposition::Adopted
        } else {
            RowDisposition::Repaired
        },
        canonical,
    })
}

fn rewrite_owned(
    tx: &Transaction<'_>,
    session: &SessionId,
    item: &BatchMessage,
    row: &Row<'_>,
    id: MessageId,
    time: Timestamp,
    warnings: &mut Vec<&'static str>,
) -> Result<(), StoreError> {
    let fields = Fields::from(&item.message.body).in_batch();
    let stored = read::message_links(&mut Cells::new(row)?)?;
    let mut links = item.links.clone();
    for call in fields.tool_calls.iter().filter_map(links::call_id) {
        let key = call.into();
        if let Some(uids) = stored.tool_calls.get(&key) {
            links.tool_calls.entry(key).or_insert_with(|| uids.clone());
        }
    }
    let uid = uid_or_random(&item.message);
    let mut values = NewRow {
        session,
        fields,
        details: &item.message.details,
        data_use: &item.data_use,
        timestamp: time,
        uid: &uid,
        links: &links,
    }
    .values()?;
    if let Some((_, value)) = values
        .iter_mut()
        .find(|(name, _)| *name == "token_count")
        .filter(|(_, value)| *value == Value::Null)
    {
        *value = row.get("token_count")?;
    }
    let mut changed = false;
    for (column, value) in &values {
        if OWNED.contains(column) && row.get_ref(*column)? != ValueRef::from(value) {
            changed = true;
            break;
        }
    }
    if changed {
        rewrite(tx, session, row, id, &values, warnings)?;
    }
    Ok(())
}

fn blank(content: &Content) -> bool {
    match content {
        Content::Empty => true,
        Content::Text(text) => strip(Wtf8::new(text.as_str())).is_empty(),
        Content::Json(json) => json.to_items().is_some_and(|items| {
            items.iter().all(|part| {
                let part = part.to_object().unwrap_or_default();
                part.get("type")
                    .and_then(ferrmes_types::Json::to_text)
                    .is_none_or(|ty| ty.as_bytes() != b"text")
                    || part
                        .get("text")
                        .and_then(ferrmes_types::Json::to_text)
                        .is_none_or(|text| strip(&text).is_empty())
            })
        }),
        Content::Bytes(_) => false,
    }
}

fn rewrite(
    tx: &Transaction<'_>,
    session: &SessionId,
    row: &Row<'_>,
    id: MessageId,
    values: &[(&str, Value)],
    warnings: &mut Vec<&'static str>,
) -> Result<(), StoreError> {
    let value = |key| {
        values
            .iter()
            .find(|(column, _)| *column == key)
            .map_or(ValueRef::Null, |(_, value)| ValueRef::from(value))
    };
    let old = row.get_ref("display_identity")?;
    let old_peers = if old == ValueRef::Null {
        Vec::new()
    } else {
        tx.prepare_cached("SELECT id FROM messages WHERE session_id = ? AND id != ? AND (active = 1 OR compacted = 1) AND display_identity IS ? ORDER BY id")?
            .query_map((session.as_str(), id.get(), old), |row| row.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let assignment = OWNED
        .iter()
        .map(|column| format!("{column} = ?"))
        .collect::<Vec<_>>()
        .join(", ");
    tx.prepare_cached(&format!("UPDATE messages SET {assignment}, display_metadata = CASE WHEN json_valid(display_metadata) AND json_extract(display_metadata, '$.typed_ask') IS NOT NULL AND content IS NOT ? AND json_extract(COALESCE(?, '{{}}'), '$.typed_ask') IS NULL THEN json_remove(display_metadata, '$.typed_ask') ELSE display_metadata END WHERE id = ? AND session_id = ?"))?
        .execute(params_from_iter(OWNED.iter().map(|column| value(*column)).chain([
            value("content"), value("display_metadata"), ValueRef::Integer(id.get()), ValueRef::Text(session.as_str().as_bytes()),
        ])))?;
    repair_reply_hold(
        tx,
        session,
        row,
        id,
        value("display_kind"),
        value("display_metadata"),
        warnings,
    )?;
    if let Some(first) = old_peers.first() {
        let mut update = tx.prepare_cached("UPDATE messages SET display_identity = ?, display_order = ? WHERE session_id = ? AND id = ?")?;
        for peer in &old_peers {
            update.execute((old, first, session.as_str(), peer))?;
        }
    }
    let new = value("display_identity");
    let visible = is_truthy(row.get_ref("active")?) || is_truthy(row.get_ref("compacted")?);
    let order: i64 = if visible {
        let order: i64 = tx.prepare_cached("SELECT MIN(COALESCE(display_order, id), ?) FROM messages WHERE session_id = ? AND id != ? AND (active = 1 OR compacted = 1) AND display_identity IS ? ORDER BY 1 LIMIT 1")?
            .query((id.get(), session.as_str(), id.get(), new))?.next()?.map_or(Ok(id.get()), |row| row.get(0))?;
        tx.execute("UPDATE messages SET display_order = ? WHERE session_id = ? AND id != ? AND (active = 1 OR compacted = 1) AND display_identity IS ?", (order, session.as_str(), id.get(), new))?;
        order
    } else {
        id.get()
    };
    tx.execute("UPDATE messages SET display_identity = ?, display_order = ? WHERE session_id = ? AND id = ?", (new, order, session.as_str(), id.get()))?;
    Ok(())
}

fn repair_reply_hold(
    tx: &Transaction<'_>,
    session: &SessionId,
    row: &Row<'_>,
    id: MessageId,
    incoming_kind: ValueRef<'_>,
    incoming_metadata: ValueRef<'_>,
    warnings: &mut Vec<&'static str>,
) -> Result<(), StoreError> {
    const PENDING: &str = "pending_silence_turn";
    const ADMISSION: &str = "silence_admission_id";
    let inbound = read::metadata(incoming_metadata, warnings)?.unwrap_or_default();
    let original = read::metadata(row.get_ref("display_metadata")?, warnings)?.unwrap_or_default();
    let pending = |value: Option<&Json>| {
        value.is_some_and(|value| {
            !matches!(
                value.as_str(),
                "null" | "false" | "\"\"" | "[]" | "{}" | "0"
            ) && value.to_f64() != Some(0.0)
        })
    };
    let incoming_hold = pending(inbound.get(PENDING));
    if !incoming_hold && !pending(original.get(PENDING)) {
        return Ok(());
    }
    let mut query = tx.prepare_cached(BY_ID)?;
    let mut rows = query.query((session.as_str(), id.get()))?;
    let current = rows.next()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let mut metadata =
        read::metadata(current.get_ref("display_metadata")?, warnings)?.unwrap_or_default();
    if incoming_hold && current.get_ref("display_kind")? == ValueRef::Null {
        for key in [PENDING, ADMISSION] {
            if let Some(value) = inbound.get(key) {
                metadata.insert(key, value.clone());
            }
        }
    } else if !incoming_hold
        && pending(metadata.get(PENDING))
        && incoming_kind == ValueRef::Text(b"hidden")
    {
        metadata.remove(PENDING);
        metadata.remove(ADMISSION);
    } else {
        return Ok(());
    }
    let metadata = (!metadata.is_empty()).then(|| Json::from(&metadata));
    tx.execute("UPDATE messages SET display_kind = 'hidden', display_metadata = ? WHERE id = ? AND session_id = ?", (metadata.as_ref().map(Json::as_str), id.get(), session.as_str()))?;
    Ok(())
}
