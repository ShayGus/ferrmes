//! The last way: reads the rows from the pages of a file whose list of tables is damaged.
//!
//! The `sqlite3` program finds the rows, but not their tables and columns. So this guesses them, and the report says so.
//! The rules and the texts are those of `_recovery.py` and `_lost_and_found.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

mod history;
mod layout;
mod rows;
mod session_ids;
mod shell;

use rusqlite::Connection;
use serde_json::{Map, Value, json};

use super::{
    RecoveryError, RecoveryReport, Work, cleanup, facts, open_copy, report_of,
    tables::{Status, TableCopy},
    verify::{Expected, Verification},
};
use cleanup::Cleaned;
use layout::{FIRST_TIME, KINDS};
use rows::Mapping;
use shell::{NoShell, ShellError};

/// `missing` are the tables that nobody can read.
pub(super) fn recover(work: &Work<'_>, missing: &[&str]) -> Result<RecoveryReport, RecoveryError> {
    let names = missing.join(", ");
    let shell = shell::find(&work.watch)?.map_err(|problem| {
        RecoveryError::Source(match problem {
            NoShell::Missing => format!(
                "Partial recovery still requires readable table schemas for: {names}. {}",
                shell::GUIDANCE
            ),
            NoShell::Unsafe(detail) => format!(
                "Partial recovery requires a page-level salvage shell, but the only sqlite3 CLI on PATH is not safe to \
                 use for it: it {detail}. The readable table schemas for: {names} are still required."
            ),
        })
    })?;
    let rows_path = work.snapshot.folder.path().join("lost_and_found.db");
    let of_shell = shell::recover(&shell, &work.snapshot.path, &rows_path, &work.watch).map_err(
        |error| match error {
            ShellError::Other(RecoveryError::Stopped) => RecoveryError::Stopped,
            error => RecoveryError::Source(format!(
                "Partial recovery could not read the table schemas for: {names}, and page-level .recover salvage failed: \
                 {error}"
            )),
        },
    )?;

    let from = open_copy(&rows_path)?;
    let to = work.make_output()?;
    let mapping = rows::map(&from, &to, &work.watch)?;
    let made = rows::make_missing_chats(&to)?;
    let indexes = rows::make_search_indexes(&to)?;
    let derived = cleanup::finish(&to)?;
    drop((from, to));
    work.watch.show(None)?;

    let copies = KINDS.map(|kind| (kind.table(), copy_of(mapping.count(kind))));
    let cleaned = Cleaned {
        made_chats: made.chats,
        kept_messages: made.messages,
        report: json!({
            "sessions_reconstructed": made.chats,
            "messages_retained": made.messages,
            "messages_removed": 0,
            "total_removed_or_relinked": 0,
        }),
        ..Cleaned::default()
    };
    let mut verification = Verification::of(
        &work.output,
        &Expected {
            counts: &[],
            copies: &copies,
            is_partial: true,
            cleaned: Some(&cleaned),
        },
    )?;
    judge(
        &mut verification,
        &*open_copy(&work.output)?,
        &mapping,
        &of_shell,
    )?;
    if !work.is_source_unchanged()? {
        verification.source_changed();
        verification.is_healthy = false;
    }
    let copies: Map<_, _> = report_of(&copies);
    work.report(
        &verification,
        &json!({
            "allow_partial": true,
            "mode": "lost_and_found_salvage",
            "best_effort": true,
            "unreadable_schemas": missing,
            "sqlite3_cli": of_shell,
            "lost_and_found": mapping.report(),
            "session_stubs": made.report(),
            "fts_rebuild": indexes,
            "copy": copies,
            "orphan_cleanup": cleaned.report,
            "derived_metadata": derived,
        }),
    )
}

fn copy_of(rows: u64) -> TableCopy {
    TableCopy {
        status: Status::Partial,
        copied: rows,
        error: Some(
            "recovered via page-level lost_and_found salvage; row completeness cannot be verified against the source"
                .to_owned(),
        ),
        more: facts(&json!({"mode": "lost_and_found_salvage"})),
    }
}

/// A check of the pages cannot see a value in the wrong column, so this looks at the times.
fn judge(
    verification: &mut Verification,
    to: &Connection,
    mapping: &Mapping,
    of_shell: &Value,
) -> rusqlite::Result<()> {
    verification.warnings.push(
        "BEST-EFFORT page-level salvage: the source table schemas were unreadable, so rows were rebuilt from raw pages \
         and mapped heuristically. Review every count before trusting this output."
            .to_owned(),
    );
    if of_shell["header_zeroed"] == true {
        verification.warnings.push(
            "header salvage: SQLite refused the source outright (page-1 header damaged, 'file is not a database'); the \
             header of the private snapshot copy was zeroed so .recover could walk the surviving pages. Rows written only \
             to a -wal after the last checkpoint are not included."
                .to_owned(),
        );
    }
    verification.has_loss = true;
    verification.is_complete = false;
    let mut errors = wrong_times(to)?;
    if mapping.guessed > 0 {
        let widths: Vec<_> = mapping
            .guessed_widths
            .iter()
            .map(|(kind, widths)| {
                let mut widths = widths.clone();
                widths.sort_unstable();
                let widths: Vec<_> = widths.iter().map(usize::to_string).collect();
                (kind.table(), widths.join("/"))
            })
            .collect::<std::collections::BTreeMap<_, _>>()
            .into_iter()
            .map(|(table, widths)| format!("{table} rows with {widths} fields"))
            .collect();
        errors.push(format!(
            "{} salvaged row(s) matched no known physical column layout and were mapped positionally ({}); their fields \
             may be shifted. Inspect those sessions before trusting them.",
            mapping.guessed,
            widths.join(", ")
        ));
    }
    if !errors.is_empty() {
        verification.errors.extend(errors);
        verification.is_healthy = false;
    }
    Ok(())
}

/// If no row of a table has a good time, the columns are in the wrong order.
fn wrong_times(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let of_rows = format!("COALESCE(title, '') NOT LIKE '[{}%'", rows::LABEL);
    let mut errors = Vec::new();
    for (table, column, which) in [
        ("sessions", "started_at", of_rows.as_str()),
        ("messages", "timestamp", "TRUE"),
    ] {
        let (total, wrong): (u64, u64) = conn.query_row(
            &format!(
                "SELECT COUNT(*), COUNT(*) FILTER (WHERE {column} IS NULL OR {column} < ?) FROM {table} WHERE {which}"
            ),
            [FIRST_TIME],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if total > 0 && wrong == total {
            errors.push(format!(
                "{table}.{column} is implausible in all {total} salvaged row(s) (NULL or before 2001-09): the source's \
                 physical column order did not match the destination template, so cells were mapped onto the wrong columns"
            ));
        }
    }
    Ok(errors)
}
