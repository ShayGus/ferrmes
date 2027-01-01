//! Changes the rows of a file that an older Hermes made.
//!
//! The version in the file says which steps it needs. The steps and the log lines are those of `_schema.py` of Hermes
//! (MIT, see `test-kit/HERMES-LICENSE`).

mod chat_list;
pub(crate) mod marks;
mod names;
mod prompts;
mod tables;
mod titles;

use rusqlite::Connection;
use tracing::debug;

use crate::{
    StoreError,
    error::{is_lock, is_operational, sqlite_message},
    files::folder_of,
    hermes_format::LOG,
    search_index::{Place, SearchIndex, renewal, waits_for_user},
};

use super::{VERSION, meta};

pub(super) use marks::remove_from_resets;
pub(super) use names::DONE as NAMES_DONE;
pub(super) use tables::{give_scope_to_routes, give_task_to_usage};
pub(crate) use titles::{make_unique as make_titles_unique, next_title};

/// Does the steps that came after this version, and writes the present one.
pub(super) fn change_rows(
    conn: &Connection,
    place: Place<'_>,
    index: &mut SearchIndex,
    version: i64,
) -> Result<(), StoreError> {
    let is_before = |step| version < step;
    if is_before(16) {
        try_step(16, marks::add_to_helpers(conn))?;
    }
    if is_before(18) {
        chat_list::copy(conn, folder_of(place.database))?;
    }
    if is_before(20) {
        try_step(20, tables::count_usage_of_chats(conn))?;
    }
    if is_before(22) {
        tables::add_task_to_key(conn)?;
    }
    if is_before(23) && waits_for_user(conn)? {
        meta::set(conn, renewal::AVAILABLE, "1")?;
    }
    if is_before(25) {
        prompts::share(conn)?;
    }
    if is_before(33) {
        try_step(33, marks::add_to_lost_helpers(conn))?;
    }
    if is_before(34) {
        try_step(34, marks::add_to_adopted_helpers(conn))?;
    }
    if is_before(35) {
        try_step(35, marks::correct_continued_helpers(conn))?;
    }
    names::give_to_messages(conn)?;
    if is_before(30) {
        index.leave_out_jobs(conn, place)?;
    }
    if is_before(VERSION) {
        conn.execute("UPDATE schema_version SET version = ?", [VERSION])?;
    }
    Ok(())
}

/// Goes on after an error, but not while another program holds the file. The open starts again then, and the step is not
/// lost.
fn try_step(version: i64, step: rusqlite::Result<()>) -> rusqlite::Result<()> {
    match step {
        Err(error) if is_operational(&error) && !is_lock(&error) => {
            skip(version, &sqlite_message(&error));
            Ok(())
        }
        step => step,
    }
}

fn skip(version: i64, reason: &str) {
    debug!(target: LOG, "v{version} data migration skipped: {reason}");
}
