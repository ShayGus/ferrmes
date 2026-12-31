//! No two chats can have the same title. An older Hermes did not check it.

use indexmap::IndexMap;
use rusqlite::{Connection, ErrorCode};
use tracing::{error, warn};

use crate::{
    error::{is_operational, sqlite_message},
    hermes_format::{LOG, parse_integer, repr::str_repr},
    sessions::older::like_pattern,
};

const UNIQUE: &str = "CREATE UNIQUE INDEX IF NOT EXISTS idx_sessions_title_unique ON sessions(title) WHERE title IS NOT NULL";

pub(crate) fn make_unique(conn: &Connection) -> rusqlite::Result<()> {
    match conn.execute_batch(UNIQUE) {
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {
            repair(conn)
        }
        Err(error) if !is_operational(&error) => Err(error),
        _ => Ok(()),
    }
}

/// Changes all titles, or none. A failure must not stop the open.
fn repair(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("SAVEPOINT title_repair")?;
    let repaired = change_titles(conn)
        .and_then(|()| conn.execute_batch(UNIQUE))
        .and_then(|()| conn.execute_batch("RELEASE title_repair"));
    if let Err(reason) = repaired {
        conn.execute_batch("ROLLBACK TO title_repair; RELEASE title_repair")?;
        error!(
            target: LOG,
            "Could not repair duplicate session titles; unique title index not created\n{}",
            sqlite_message(&reason),
        );
    }
    Ok(())
}

/// Who gave a chat its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Author {
    /// Hermes took the start of the first message.
    Hermes,
    Model,
    /// A chat without this value is from a time when only a person gave titles.
    Person,
}

impl Author {
    fn of(source: Option<&str>) -> Self {
        match source {
            None | Some("user") => Self::Person,
            Some("llm") => Self::Model,
            Some(_) => Self::Hermes,
        }
    }
}

struct Chat {
    row: i64,
    source: Option<String>,
    started_at: f64,
}

impl Chat {
    fn author(&self) -> Author {
        Author::of(self.source.as_deref())
    }
}

/// The title of a person never goes away: the oldest chat keeps it, and the later ones get a number. If only Hermes and
/// the model gave the title, the newest chat of the better author keeps it, and the others lose it.
fn change_titles(conn: &Connection) -> rusqlite::Result<()> {
    let mut chats = conn
        .prepare(
            "SELECT title, rowid, title_source, started_at FROM sessions WHERE title IN
                 (SELECT title FROM sessions WHERE title IS NOT NULL GROUP BY title HAVING COUNT(*) > 1)",
        )?
        .query_map([], |row| {
            let chat = Chat {
                row: row.get(1)?,
                source: row.get(2)?,
                started_at: row.get(3)?,
            };
            Ok((row.get(0)?, chat))
        })?
        .collect::<rusqlite::Result<Vec<(String, Chat)>>>()?;
    chats.sort_by(|(_, one), (_, other)| {
        let by_author = other.author().cmp(&one.author());
        by_author
            .then(other.started_at.total_cmp(&one.started_at))
            .then(other.row.cmp(&one.row))
    });
    let mut groups: IndexMap<String, Vec<Chat>> = IndexMap::new();
    for (title, chat) in chats {
        groups.entry(title).or_default().push(chat);
    }
    for (title, chats) in &groups {
        // The best chat is the first one, and the oldest one of a person is the last one of all persons.
        let persons = chats
            .iter()
            .filter(|chat| chat.author() == Author::Person)
            .count();
        for chat in chats[..persons].iter().rev().skip(1) {
            let new_title = next_title(conn, title)?;
            conn.execute(
                "UPDATE sessions SET title = ? WHERE rowid = ?",
                (&new_title, chat.row),
            )?;
            warn!(
                target: LOG,
                "Renamed duplicate user session title {} to {}",
                str_repr(title.as_str()),
                str_repr(new_title.as_str()),
            );
        }
        for chat in &chats[persons.max(1)..] {
            conn.execute(
                "UPDATE sessions SET title = NULL WHERE rowid = ?",
                [chat.row],
            )?;
            warn!(
                target: LOG,
                "Cleared duplicate {} session title {}",
                chat.source.as_deref().unwrap_or("None"),
                str_repr(title.as_str()),
            );
        }
    }
    Ok(())
}

/// The next free title of a family: after "Trip" comes "Trip #2".
pub(crate) fn next_title(conn: &Connection, title: &str) -> rusqlite::Result<String> {
    let base = numbered(title).map_or(title, |(base, _)| base);
    let titles = conn
        .prepare_cached("SELECT title FROM sessions WHERE title = ? OR title LIKE ? ESCAPE '\\'")?
        .query_map((base, format!("{} #%", like_pattern(base))), |row| {
            row.get(0)
        })?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    if titles.is_empty() {
        return Ok(base.to_owned());
    }
    // The title without a number is the first one.
    let numbers = titles
        .iter()
        .filter_map(|title| numbered(title).map(|(_, number)| number));
    let last = numbers.max_by(|one, other| (one.len(), one).cmp(&(other.len(), other)));
    let last = last.filter(|number| number != "0");
    Ok(format!(
        "{base} #{}",
        next_number(last.as_deref().unwrap_or("1"))
    ))
}

/// The number after this one. It can have thousands of digits, as in Python.
fn next_number(number: &str) -> String {
    let start = number.trim_end_matches('9');
    let nines = "0".repeat(number.len() - start.len());
    match start.chars().last().and_then(|digit| digit.to_digit(10)) {
        Some(digit) => format!("{}{}{nines}", &start[..start.len() - 1], digit + 1),
        None => format!("1{nines}"),
    }
}

/// The parts of a title such as "Trip #2". The number has no zeros at its start.
fn numbered(title: &str) -> Option<(&str, String)> {
    // The rule of Hermes also takes a title with an empty line at its end.
    let line = title.strip_suffix('\n').unwrap_or(title);
    let (base, number) = line.rsplit_once(" #")?;
    let is_number = !number.is_empty() && number.chars().all(char::is_numeric);
    if !is_number || base.contains('\n') {
        return None;
    }
    Some((base, parse_integer(number)?))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn damage_stops_the_index_for_titles() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.db");
        fs::write(&path, "no database ".repeat(100)).unwrap();
        let error = make_unique(&Connection::open(&path).unwrap()).unwrap_err();
        assert_eq!(error.sqlite_error_code(), Some(ErrorCode::NotADatabase));
    }

    /// The answers are those of `_NUMBERED_TITLE_RE` in Hermes.
    #[test]
    fn a_number_stands_at_the_end_of_a_title() {
        for (title, parts) in [
            ("Trip #2", Some(("Trip", 2))),
            ("Trip #1 #02", Some(("Trip #1", 2))),
            (" #3", Some(("", 3))),
            ("Trip #2\n", Some(("Trip", 2))),
            ("Trip #\u{667}", Some(("Trip", 7))),
            ("Trip", None),
            ("Trip #", None),
            ("Trip#2", None),
            ("Trip #2a", None),
            ("Trip #-2", None),
            ("Trip # 2", None),
            ("Trip #1_0", None),
            ("Trip #\u{bd}", None),
            ("a\nTrip #2", None),
        ] {
            let parts = parts.map(|(base, number): (_, u8)| (base, number.to_string()));
            assert_eq!(numbered(title), parts, "{title:?}");
        }
    }

    #[test]
    fn a_number_can_have_each_size() {
        for (number, next) in [
            ("1", "2"),
            ("9", "10"),
            ("199", "200"),
            (
                "340282366920938463463374607431768211455",
                "340282366920938463463374607431768211456",
            ),
        ] {
            assert_eq!(next_number(number), next);
        }
    }
}
