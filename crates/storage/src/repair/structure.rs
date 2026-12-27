//! Whether damage is outside the search indexes. A new index cannot repair such damage.

use std::{collections::HashMap, path::Path, sync::LazyLock, time::Duration};

use regex::Regex;

use crate::{error::is_operational, files::live::LiveConnection};

const BUSY_TIMEOUT: Duration = Duration::from_secs(1);

/// The indexes that Hermes makes, with their tables. A table of the user can have a similar name.
#[expect(clippy::unwrap_used, reason = "the patterns are constants")]
static INDEX_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^messages_fts(_trigram|_cjk)?(_data|_idx|_content|_docsize|_config|_segdir|_segments)?$",
    )
    .unwrap()
});
#[expect(clippy::unwrap_used, reason = "the patterns are constants")]
static TREE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bTree (\d+)\b").unwrap());
#[expect(clippy::unwrap_used, reason = "the patterns are constants")]
static ROW_WITHOUT_INDEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"missing from index (\S+)").unwrap());

/// A file that nobody can open, or that another program holds, does not count as damaged. A check that stops in the
/// middle does.
pub(crate) fn is_damaged(path: &Path) -> bool {
    let Ok(conn) = LiveConnection::read_only(path) else {
        return false;
    };
    match conn.busy_timeout(BUSY_TIMEOUT).and_then(|()| look(&conn)) {
        Ok(is_damaged) => is_damaged,
        Err(error) => !is_operational(&error),
    }
}

fn look(conn: &rusqlite::Connection) -> rusqlite::Result<bool> {
    let names = conn
        .prepare("SELECT rootpage, name FROM sqlite_master WHERE rootpage > 0")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<HashMap<i64, String>>>()?;
    let lines = conn
        .prepare("PRAGMA integrity_check")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(lines
        .iter()
        .flat_map(|line| line.lines())
        .any(|line| is_outside_index(line, &names)))
}

/// `names` has the first page of each table and index. A line that nobody can read does not count.
fn is_outside_index(line: &str, names: &HashMap<i64, String>) -> bool {
    if line.starts_with("Freelist") {
        return true;
    }
    let tree = TREE
        .captures(line)
        .and_then(|found| names.get(&found[1].parse().ok()?))
        .filter(|name| !name.is_empty());
    let index = ROW_WITHOUT_INDEX.captures(line);
    let index = index.as_ref().map(|found| &found[1]);
    [tree.map(String::as_str), index]
        .into_iter()
        .flatten()
        .any(|name| !INDEX_PART.is_match(name))
}
