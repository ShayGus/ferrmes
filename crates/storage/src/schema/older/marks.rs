//! The marks in the settings of a chat that say how it belongs to its parent.
//!
//! A chat with a parent can be the next part of it, a branch, a new chat after a reset, or the chat of a helper. Without
//! the mark of a helper, Hermes shows the chat in the lists, or goes on in it in place of the parent.

use rusqlite::{Connection, params_from_iter, types::Value};
use tracing::{debug, warn};

use crate::{
    error::{is_operational, sqlite_message},
    hermes_format::LOG,
    search_index::index_shown_chats,
};

pub(crate) const DELEGATE_FROM: &str = "_delegate_from";
const BRANCHED_FROM: &str = "_branched_from";
const RESET_FROM: &str = "_reset_from";
const SUBAGENT_ID: &str = "_subagent_id";
const CHAT_ADOPTED: &str = "_chat_adopted";
/// A chat with one of these marks is no next part of the chat that the mark names.
pub(crate) const OF_OTHER_CHATS: [&str; 3] = [BRANCHED_FROM, DELEGATE_FROM, RESET_FROM];

/// The value of a mark. Settings that are no JSON have no marks.
pub(crate) fn mark(chat: &str, name: &str) -> String {
    let config = format!("{chat}.model_config");
    format!(
        "json_extract(CASE WHEN json_valid({config}) THEN {config} ELSE '{{}}' END, '$.{name}')"
    )
}

/// Whether a child is the next part of its parent, and not a branch, a chat after a reset, a helper or a tool. The next
/// part has a copy of the settings, so only a mark with the name of the parent counts.
pub(crate) fn is_next_part(child: &str, parent: &str) -> String {
    let other = OF_OTHER_CHATS
        .map(|name| format!("COALESCE({}, '') != {parent}.id AND ", mark(child, name)));
    format!("({}COALESCE({child}.source, '') != 'tool')", other.concat())
}

/// Whether a chat is the one of a helper, also without a mark: it has a parent, and nothing says that it is something
/// else.
pub(crate) fn is_helper(chat: &str) -> String {
    format!(
        "({chat}.parent_session_id IS NOT NULL AND NOT {} AND NOT {} AND NOT {})",
        is_branch(chat),
        has_parent(chat, "p.end_reason = 'compression'"),
        is_after_reset(chat),
    )
}

/// Whether a chat is a branch. An older one has no mark.
pub(crate) fn is_branch(chat: &str) -> String {
    let branched = format!("p.end_reason = 'branched' AND {chat}.started_at >= p.ended_at");
    format!(
        "({} IS NOT NULL OR {})",
        mark(chat, BRANCHED_FROM),
        has_parent(chat, &branched)
    )
}

/// Whether a chat is the new one after a reset. An older one has no mark.
pub(crate) fn is_after_reset(chat: &str) -> String {
    let reset = format!(
        "p.end_reason IN ('session_reset', 'session_switch', 'idle', 'daily', 'suspended', 'resume_pending_expired')
             AND {chat}.session_key IS NOT NULL AND {chat}.session_key != '' AND {chat}.session_key = p.session_key"
    );
    format!(
        "({} IS NOT NULL OR {})",
        mark(chat, RESET_FROM),
        has_parent(chat, &reset)
    )
}

fn has_parent(chat: &str, condition: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM sessions p WHERE p.id = {chat}.parent_session_id AND {condition})"
    )
}

/// Before version 16, the chat of a helper had no mark. When somebody deleted the parent, it became a normal chat.
pub(super) fn add_to_helpers(conn: &Connection) -> rusqlite::Result<()> {
    let delegate = mark("sessions", DELEGATE_FROM);
    conn.execute(
        &format!(
            "UPDATE sessions
             SET model_config = json_set(COALESCE(model_config, '{{}}'), '$.{DELEGATE_FROM}', parent_session_id)
             WHERE parent_session_id IS NOT NULL AND {delegate} IS NULL AND {}",
            is_helper("sessions"),
        ),
        [],
    )?;
    // Nobody knows the parent any more. But a short chat with tools and without a title is one of a helper.
    conn.execute(
        &format!(
            "UPDATE sessions
             SET model_config = json_set(COALESCE(model_config, '{{}}'), '$.{DELEGATE_FROM}', '__orphaned__')
             WHERE parent_session_id IS NULL AND {delegate} IS NULL AND {} IS NULL
                 AND title IS NULL AND message_count <= 25
                 AND EXISTS (SELECT 1 FROM messages m WHERE m.session_id = sessions.id AND m.role = 'tool')
                 AND NOT EXISTS (SELECT 1 FROM sessions child WHERE child.parent_session_id = sessions.id)",
            mark("sessions", BRANCHED_FROM),
        ),
        [],
    )?;
    Ok(())
}

/// Before version 33, an early change of the settings could delete the mark.
pub(super) fn add_to_lost_helpers(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        &format!(
            "UPDATE sessions
             SET model_config = json_set(COALESCE(model_config, '{{}}'), '$.{DELEGATE_FROM}', parent_session_id)
             WHERE source = 'subagent' AND parent_session_id IS NOT NULL
                 AND json_valid(COALESCE(model_config, '{{}}')) AND {} IS NULL
                 AND NOT EXISTS (SELECT 1 FROM sessions p WHERE p.id = sessions.parent_session_id
                     AND p.source = 'subagent' AND p.end_reason = 'compression')",
            mark("sessions", DELEGATE_FROM),
        ),
        [],
    )?;
    Ok(())
}

/// Before version 34, nothing said that a person took over the chat of a helper. The states of a handoff show it.
pub(super) fn add_to_adopted_helpers(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        &format!(
            "UPDATE sessions
             SET model_config = json_set(COALESCE(model_config, '{{}}'), '$.{CHAT_ADOPTED}', json('true'))
             WHERE handoff_state IN ('pending', 'running', 'completed', 'failed') AND created_source = 'subagent'
                 AND NOT (COALESCE(end_reason, '') = 'compression' AND EXISTS (SELECT 1 FROM sessions c
                     WHERE c.parent_session_id = sessions.id AND {}))
                 AND json_valid(COALESCE(model_config, '{{}}'))
                 AND COALESCE({}, '') = '' AND {} IS NULL",
            is_next_part("c", "sessions"),
            mark("sessions", DELEGATE_FROM),
            mark("sessions", CHAT_ADOPTED),
        ),
        [],
    )?;
    Ok(())
}

/// Before version 35, a helper that went on later got the mark of the chat that continued it. It belongs to its parent.
///
/// The next part of a helper has a copy of the mark, and there it is right. So a mark changes only with a proof that the
/// chat is the first part: the parent is the chat of another helper, or the mark names a later part of the parent.
pub(super) fn correct_continued_helpers(conn: &Connection) -> rusqlite::Result<()> {
    let delegate = mark("s", DELEGATE_FROM);
    let chats = conn
        .prepare(&format!(
            "SELECT s.id, s.parent_session_id, {delegate}, {}, {} FROM sessions s
             LEFT JOIN sessions p ON p.id = s.parent_session_id
             WHERE s.parent_session_id IS NOT NULL AND COALESCE({delegate}, '') NOT IN ('', s.parent_session_id)",
            mark("s", SUBAGENT_ID),
            mark("p", SUBAGENT_ID),
        ))?
        .query_map([], |row| {
            Ok((
                row.get::<_, Value>(0)?,
                row.get::<_, Value>(1)?,
                row.get::<_, Value>(2)?,
                row.get::<_, Value>(3)?,
                row.get::<_, Value>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut is_later_part = conn.prepare(&format!(
        "WITH RECURSIVE part(id) AS (
             SELECT ?1
             UNION
             SELECT p.id FROM part JOIN sessions c ON c.id = part.id JOIN sessions p ON p.id = c.parent_session_id
             WHERE p.end_reason = 'compression' AND {}
         ) SELECT 1 FROM part WHERE id = ?2",
        is_next_part("c", "p"),
    ))?;
    let is_name = |id: &Value| matches!(id, Value::Text(id) if !id.is_empty());
    let mut wrong = Vec::new();
    for (chat, parent, named, helper, helper_of_parent) in chats {
        let is_of_other =
            is_name(&helper) && is_name(&helper_of_parent) && helper != helper_of_parent;
        if is_of_other || is_later_part.exists((&named, &parent))? {
            wrong.push((parent, chat));
        }
    }
    for change in &wrong {
        conn.execute(
            &format!(
                "UPDATE sessions SET model_config = json_set(model_config, '$.{DELEGATE_FROM}', ?) WHERE id = ?"
            ),
            params_from_iter([&change.0, &change.1]),
        )?;
    }
    Ok(())
}

/// A chat of a chat app that starts new after a reset is no chat of a helper. With both marks, Hermes would not show it,
/// although the messages go there.
pub(in crate::schema) fn remove_from_resets(conn: &Connection) -> rusqlite::Result<()> {
    let wrong = format!(
        "session_key IS NOT NULL AND session_key != '' AND json_valid(model_config)
         AND {} IS NOT NULL AND {} IS NOT NULL",
        mark("sessions", DELEGATE_FROM),
        mark("sessions", RESET_FROM),
    );
    let remove = || {
        let chats = conn
            .prepare(&format!("SELECT id FROM sessions WHERE {wrong}"))?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<Value>>>()?;
        if chats.is_empty() {
            // Also a statement that changes nothing would wait for other programs.
            return Ok((chats, 0));
        }
        let count = conn.execute(
            &format!(
                "UPDATE sessions SET model_config = json_remove(model_config, '$.{DELEGATE_FROM}') WHERE {wrong}"
            ),
            [],
        )?;
        Ok((chats, count))
    };
    let removed: rusqlite::Result<_> = remove();
    let (chats, count) = match removed {
        Err(error) if is_operational(&error) => {
            let error = sqlite_message(&error);
            debug!(target: LOG, "reset-row delegate-marker heal skipped: {error}");
            return Ok(());
        }
        removed => removed?,
    };
    if chats.is_empty() {
        return Ok(());
    }
    index_shown_chats(conn, &chats)?;
    warn!(
        target: LOG,
        "Healed {count} chat session(s) hidden by a stray _delegate_from marker (#109073)",
    );
    Ok(())
}
