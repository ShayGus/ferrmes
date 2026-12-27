//! A bounded read of an archived database. Diagnostics from Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{fs, io, path::Path, time::Duration};

use rusqlite::{Connection, ErrorCode};

use crate::{
    error::sqlite_message,
    files::{
        beside,
        live::{LiveConnection, read_start},
        resolved,
    },
    store::test_run,
};

use super::Verification;

const MAGIC: &[u8] = b"SQLite format 3\0";

pub(super) fn verify(path: &Path, max_bytes: u64, run_pragma: bool) -> Verification {
    if let Err(error) = test_run::check(path) {
        return Verification {
            valid: None,
            message: error.to_string(),
            size: None,
        };
    }
    let size = match fs::metadata(path) {
        Ok(info) => info.len(),
        Err(error) => {
            return Verification {
                valid: Some(false),
                message: stat_error(path, &error),
                size: None,
            };
        }
    };
    let verdict = |valid, message| Verification {
        valid,
        message,
        size: Some(size),
    };
    let (note, invalid) = header_verdict(path, size);
    let mut scanned = size;
    if let Some(invalid) = invalid {
        let wal = beside(&resolved(path), "-wal");
        let wal_may_serve = run_pragma
            && match fs::metadata(wal) {
                Ok(info) => info.len() > 0,
                Err(error) => error.kind() != io::ErrorKind::NotFound,
            };
        if !wal_may_serve {
            return verdict(Some(false), invalid);
        }
        match query(path, |conn| {
            Ok((
                pragma_num(conn, "page_count")?,
                pragma_num(conn, "page_size")?,
            ))
        }) {
            Ok((0, _)) => {
                return verdict(
                    Some(false),
                    format!("{invalid}; its -wal holds no page SQLite can read"),
                );
            }
            Ok((pages, bytes)) => scanned = scanned.max(pages.saturating_mul(bytes)),
            Err(error) => {
                return verdict(
                    probe_verdict(&error),
                    format!("{note}page probe failed: {}", sqlite_message(&error)),
                );
            }
        }
    }
    if max_bytes > 0 && scanned > max_bytes {
        return match query(path, |conn| {
            conn.pragma_query_value(None, "schema_version", |row| row.get::<_, i64>(0))?;
            conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
                row.get::<_, u64>(0)
            })
        }) {
            Ok(_) => verdict(
                Some(true),
                format!(
                    "{note}size {} bytes exceeds max_bytes {}; skipped PRAGMA integrity_check (header + schema probe passed)",
                    grouped(scanned),
                    grouped(max_bytes)
                ),
            ),
            Err(error) => verdict(
                probe_verdict(&error),
                format!("{note}schema probe failed: {}", sqlite_message(&error)),
            ),
        };
    }
    if run_pragma {
        return match query(path, |conn| pragma_check(conn, "PRAGMA integrity_check")) {
            Ok(rows) if rows == ["ok"] => {
                verdict(Some(true), format!("{note}integrity check passed"))
            }
            Ok(rows) => verdict(
                Some(false),
                format!(
                    "integrity check failed: {}",
                    rows.iter().take(5).cloned().collect::<Vec<_>>().join("; ")
                ),
            ),
            Err(error) => verdict(
                probe_verdict(&error),
                format!("{note}cannot open database: {}", sqlite_message(&error)),
            ),
        };
    }
    if note.is_empty() {
        verdict(Some(true), "header check passed".into())
    } else {
        verdict(None, note.trim_end_matches("; ").to_owned())
    }
}

fn stat_error(path: &Path, error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::NotFound {
        format!("not found: {}", crate::hermes_format::show_path(path))
    } else {
        format!(
            "cannot stat: {}",
            crate::hermes_format::os_error(error, &[path])
        )
    }
}

fn header_verdict(path: &Path, size: u64) -> (String, Option<String>) {
    if size < 100 {
        return (
            format!("main file only {size} bytes, read through its WAL; "),
            Some(format!(
                "too small ({size} bytes) to be a valid SQLite database"
            )),
        );
    }
    let Some(head) = read_start(path, MAGIC.len() as u64).filter(|head| head.len() == MAGIC.len())
    else {
        return ("cannot read header; ".into(), None);
    };
    if head == MAGIC {
        return (String::new(), None);
    }
    let hex = base16ct::lower::encode_string(&head);
    (
        format!("main header damaged (got '{hex}'), read through its WAL; "),
        Some(format!("missing SQLite header magic (got '{hex}')")),
    )
}

pub(super) fn pragma_check(conn: &Connection, pragma: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare(pragma)?
        .query_map([], |row| row.get(0))?
        .collect()
}

fn pragma_num(conn: &Connection, name: &str) -> rusqlite::Result<u64> {
    conn.pragma_query_value(None, name, |row| row.get(0))
}

fn query<T>(
    path: &Path,
    run: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    let conn = LiveConnection::read_only(path)?;
    conn.busy_timeout(Duration::from_secs(1))?;
    run(&conn)
}

fn probe_verdict(error: &rusqlite::Error) -> Option<bool> {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
    .then_some(false)
}

fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.char_indices() {
        if i != 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
