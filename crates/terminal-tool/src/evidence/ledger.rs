//! `verification_evidence.db`: the checks of the last 30 days.
//!
//! The tables and the statements are those of `agent/verification_evidence.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::sync::{Mutex, PoisonError};

use chrono::{DateTime, Days, SubsecRound as _, Timelike as _, Utc};
use ferrmes_storage::{DatabaseSettings, StoreError, open_small};
use ferrmes_types::python_text;
use rusqlite::{Connection, Transaction, params};

use crate::host::Host;
use crate::text::python_strip;

use super::Run;
use super::checks::Check;

const NAME: &str = "verification_evidence.db";
const TABLES: &str = include_str!("tables.sql");
const LONGEST_OUTPUT: usize = 2000;
const DAYS: Days = Days::new(30);
const MOST_OF_CHAT: u32 = 100;
const MOST: u32 = 10_000;

/// Two threads of this program would only wait for each other in the file.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A check that ran in a chat.
pub(super) struct Event<'a> {
    pub(super) session: &'a str,
    pub(super) cwd: &'a str,
    pub(super) root: &'a str,
    pub(super) run: &'a Run<'a>,
    pub(super) check: &'a Check,
    pub(super) output: &'a str,
}

/// `datetime.isoformat()`.
fn iso(time: DateTime<Utc>) -> String {
    let time = time.trunc_subsecs(6);
    let form = if time.nanosecond() == 0 {
        "%Y-%m-%dT%H:%M:%S+00:00"
    } else {
        "%Y-%m-%dT%H:%M:%S%.6f+00:00"
    };
    time.format(form).to_string()
}

/// The start and the end of a long output.
fn summary(output: &str) -> String {
    let output = python_strip(output);
    let length = output.chars().count();
    if length <= LONGEST_OUTPUT {
        return output.to_owned();
    }
    let start = LONGEST_OUTPUT / 3;
    let place = |number: usize| {
        let place = output.char_indices().nth(number);
        place.map_or(output.len(), |(at, _)| at)
    };
    format!(
        "{}\n... [{} chars omitted] ...\n{}",
        &output[..place(start)],
        length - LONGEST_OUTPUT,
        &output[place(length + start - LONGEST_OUTPUT)..]
    )
}

fn open(host: &Host) -> Result<Connection, StoreError> {
    let env = host.env.clone();
    let variables = move || {
        let env = env.clone();
        Some(move |name: &str| {
            let value = env.get(std::ffi::OsStr::new(name))?;
            Some(value.to_string_lossy().into_owned())
        })
    };
    let settings =
        DatabaseSettings::unreadable().following(host.hermes_home.join("config.yaml"), variables);
    let conn = open_small(&host.hermes_home.join(NAME), NAME, &settings)?;
    conn.execute_batch(TABLES)?;
    Ok(conn)
}

/// Adds the check. It is the last one of the chat in this project then, and no edit is newer.
pub(super) fn insert(host: &Host, event: &Event<'_>) -> Result<(), StoreError> {
    let now = Utc::now();
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let conn = open(host)?;
    let change = conn.unchecked_transaction()?;
    // The database takes no text with half of a surrogate pair.
    if let Some(error) = python_text::strict_encode_error(event.run.command) {
        return Err(rusqlite::Error::ToSqlConversionFailure(error.into()).into());
    }
    change.execute(
        "INSERT INTO verification_events(created_at, session_id, cwd, root, command, canonical_command, kind, scope, \
         status, exit_code, output_summary) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            iso(now),
            event.session,
            event.cwd,
            event.root,
            python_text::shown(event.run.command),
            event.check.command,
            event.check.kind,
            event.check.scope(),
            event.check.status(),
            event.run.code,
            summary(event.output),
        ],
    )?;
    change.execute(
        "INSERT INTO verification_state(session_id, root, last_event_id, last_edit_at, changed_paths_json) \
         VALUES (?, ?, ?, NULL, '[]') ON CONFLICT(session_id, root) DO UPDATE SET \
         last_event_id = excluded.last_event_id, last_edit_at = NULL, changed_paths_json = '[]'",
        params![event.session, event.root, change.last_insert_rowid()],
    )?;
    prune(&change, event, now)?;
    change.commit()?;
    Ok(())
}

/// Drops old checks. The last one of a chat that still counts stays, so the states must go before the checks.
fn prune(change: &Transaction<'_>, event: &Event<'_>, now: DateTime<Utc>) -> rusqlite::Result<()> {
    let oldest = iso(now - DAYS);
    change.execute(
        "DELETE FROM verification_events WHERE session_id = ?1 AND root = ?2 AND id NOT IN (\
         SELECT id FROM verification_events WHERE session_id = ?1 AND root = ?2 ORDER BY id DESC LIMIT ?3)",
        params![event.session, event.root, MOST_OF_CHAT],
    )?;
    change.execute(
        "DELETE FROM verification_state WHERE (last_edit_at IS NOT NULL AND last_edit_at < ?1) \
         OR (last_edit_at IS NULL AND last_event_id IN (SELECT id FROM verification_events WHERE created_at < ?1))",
        [&oldest],
    )?;
    change.execute(
        "DELETE FROM verification_events WHERE created_at < ?1 AND id NOT IN (\
         SELECT last_event_id FROM verification_state WHERE last_event_id IS NOT NULL)",
        [&oldest],
    )?;
    change.execute(
        "DELETE FROM verification_events WHERE id NOT IN (\
         SELECT id FROM verification_events ORDER BY id DESC LIMIT ?1) \
         AND id NOT IN (SELECT last_event_id FROM verification_state WHERE last_event_id IS NOT NULL)",
        [MOST],
    )?;
    Ok(())
}
