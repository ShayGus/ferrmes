//! Copies the rows of a damaged table that can still be read.
//!
//! A read of a range of row ids stops at the first damaged page. Then each half of the rest gets a read of its own, until
//! only the rows on the damaged pages are left.

use rusqlite::{Connection, ErrorCode, params_from_iter, types::Value as Cell};
use serde_json::{Map, Value, json};

use crate::error::sqlite_message;

use super::{
    CopyProgress, RecoveryError, Watch,
    cursor::{Cursor, Record, first},
    tables::{self, GENERATED_KEYS, META, Status, TableCopy, in_transaction, insert_all, lists},
};

pub(super) const MODE: &str = "rowid_range_salvage";
const MOST_QUERIES: u32 = 10_000;

/// Row ids that are not in the new file, and why.
#[derive(Debug, PartialEq, Eq)]
struct Skipped {
    low: i64,
    high: i64,
    error: String,
}

pub(super) fn copy(
    from: &Connection,
    to: &Connection,
    table: &'static str,
    rows: Option<i64>,
    watch: &Watch<'_>,
) -> Result<TableCopy, RecoveryError> {
    let columns = tables::shared_columns(from, to, table)?;
    let (names, end) = match columns {
        Ok(columns) => (columns, None),
        Err(end) => (Vec::new(), Some(end)),
    };
    let mut salvage = Salvage::new(from, to, table, names, rows, watch);
    if let Some((status, error)) = end {
        return Ok(salvage.end(status, error.map(str::to_owned)));
    }
    let bounds = Bounds::of(from, table);
    salvage
        .more
        .insert("rowid_bounds".to_owned(), bounds.report());
    let (low, high) = match (bounds.low, bounds.high) {
        (Some(low), Some(high)) => (low, high),
        _ if bounds.errors.is_empty() => return Ok(salvage.end(Status::Complete, None)),
        _ => {
            let error = format!(
                "could not determine a rowid range for salvage: {}",
                bounds.errors.join("; ")
            );
            return Ok(salvage.end(Status::Failed, Some(error)));
        }
    };
    salvage.copy_range(low, high)?;
    Ok(salvage.end_of_ranges())
}

struct Salvage<'a> {
    from: &'a Connection,
    to: &'a Connection,
    table: &'static str,
    columns: Vec<String>,
    /// The place of the key, if some keys do not go into the new file.
    key: Option<usize>,
    rows: Option<i64>,
    watch: &'a Watch<'a>,
    select: String,
    select_one: String,
    insert: String,
    copied: u64,
    excluded: u64,
    queries: u32,
    recovered_alone: u64,
    rejected: u64,
    is_at_limit: bool,
    skipped: Vec<Skipped>,
    more: Map<String, Value>,
}

impl<'a> Salvage<'a> {
    fn new(
        from: &'a Connection,
        to: &'a Connection,
        table: &'static str,
        columns: Vec<String>,
        rows: Option<i64>,
        watch: &'a Watch<'a>,
    ) -> Self {
        let (names, places) = lists(&columns);
        let is_meta = table == META;
        let key = columns.iter().position(|column| column == "key");
        let verb = if is_meta {
            "INSERT OR REPLACE"
        } else {
            "INSERT"
        };
        Self {
            from,
            to,
            table,
            key: key.filter(|_| is_meta),
            columns,
            rows,
            watch,
            select: format!(
                "SELECT rowid, {names} FROM \"{table}\" WHERE rowid BETWEEN ? AND ? ORDER BY rowid"
            ),
            select_one: format!("SELECT {names} FROM \"{table}\" WHERE rowid = ?"),
            insert: format!("{verb} INTO \"{table}\" ({names}) VALUES ({places})"),
            copied: 0,
            excluded: 0,
            queries: 0,
            recovered_alone: 0,
            rejected: 0,
            is_at_limit: false,
            skipped: Vec::new(),
            more: Map::new(),
        }
    }

    fn copy_range(&mut self, low: i64, high: i64) -> Result<(), RecoveryError> {
        if low > high {
            return Ok(());
        }
        if self.queries >= MOST_QUERIES {
            self.is_at_limit = true;
            self.skip(low, high, "salvage range query limit reached".to_owned());
            return Ok(());
        }
        self.watch.show(None)?;
        self.queries += 1;
        let mut last = None;
        let error = match self.copy_readable(low, high, &mut last) {
            Err(RecoveryError::Sqlite(error)) => error,
            done => return done,
        };
        if last == Some(high) {
            return Ok(());
        }
        let low = last.map_or(low, |last| last + 1);
        if low == high {
            if !self.copy_one(low)? {
                self.skip(low, high, sqlite_message(&error));
            }
            return Ok(());
        }
        let middle = (i128::from(low) + i128::from(high)).div_euclid(2);
        // It is between two numbers of this type.
        let middle = i64::try_from(middle).unwrap_or(low);
        self.copy_range(low, middle)?;
        self.copy_range(middle + 1, high)
    }

    /// `last` is the last row that is in the new file for certain.
    fn copy_readable(
        &mut self,
        low: i64,
        high: i64,
        last: &mut Option<i64>,
    ) -> Result<(), RecoveryError> {
        let from = self.from;
        let mut statement = from.prepare(&self.select)?;
        let mut cursor = Cursor::new(&mut statement, (low, high))?;
        loop {
            let mut records = cursor.take(self.watch.chunk)?;
            let mut end = None;
            for record in &mut records {
                if let Cell::Integer(id) = record.remove(0) {
                    end = Some(id);
                }
            }
            if end.is_none() {
                return Ok(());
            }
            let count = records.len();
            records.retain(|record| self.keeps(record));
            if !records.is_empty() {
                insert_all(self.to, &self.insert, &records)?;
            }
            self.copied += records.len() as u64;
            self.excluded += (count - records.len()) as u64;
            *last = end;
            self.watch.show(Some(CopyProgress {
                table: self.table,
                copied: self.copied,
                total: self.rows,
            }))?;
        }
    }

    /// To end a range, `SQLite` must also read what comes behind it. If that is damaged, the row is lost, so this asks for
    /// the row alone. Gives `false` if nobody can read it.
    fn copy_one(&mut self, id: i64) -> Result<bool, RecoveryError> {
        self.queries += 1;
        let record = match first(self.from, &self.select_one, [id]) {
            Ok(Some(record)) => record,
            Ok(None) => return Ok(true),
            Err(_) => return Ok(false),
        };
        if !self.keeps(&record) {
            self.excluded += 1;
            return Ok(true);
        }
        let inserted: rusqlite::Result<usize> = in_transaction(self.to, || {
            self.to.execute(&self.insert, params_from_iter(&record))
        });
        match inserted {
            Ok(_) => {
                self.copied += 1;
                self.recovered_alone += 1;
            }
            // A damaged page can give a row that never was there.
            Err(error)
                if matches!(
                    error.sqlite_error_code(),
                    Some(ErrorCode::ConstraintViolation | ErrorCode::TypeMismatch)
                ) =>
            {
                self.rejected += 1;
                let error = sqlite_message(&error);
                self.skip(
                    id,
                    id,
                    format!("destination constraint rejected row: {error}"),
                );
            }
            Err(error) => return Err(error.into()),
        }
        Ok(true)
    }

    fn keeps(&self, record: &Record) -> bool {
        self.key
            .is_none_or(|key| !tables::is_generated(&record[key]))
    }

    fn skip(&mut self, low: i64, high: i64, error: String) {
        if let Some(before) = self.skipped.last_mut()
            && before.high.checked_add(1) == Some(low)
            && before.error == error
        {
            before.high = high;
            return;
        }
        self.skipped.push(Skipped { low, high, error });
    }

    fn end_of_ranges(mut self) -> TableCopy {
        let span: u64 = self
            .skipped
            .iter()
            .map(|range| range.high.abs_diff(range.low).saturating_add(1))
            .fold(0, u64::saturating_add);
        self.more
            .insert("skipped_rowid_span".to_owned(), json!(span));
        self.more
            .insert("query_limit_reached".to_owned(), json!(self.is_at_limit));
        let (copied, excluded) = (self.copied, self.excluded);
        let (status, error) = if !self.skipped.is_empty() {
            let status = if copied > 0 {
                Status::Partial
            } else {
                Status::Failed
            };
            let count = self.skipped.len();
            (status, Some(format!("{count} rowid range(s) skipped")))
        } else if let Some(rows) = self
            .rows
            .filter(|rows| i64::try_from(copied + excluded) != Ok(*rows))
        {
            let error = format!("copied {copied} and excluded {excluded} of {rows} source rows");
            (Status::Partial, Some(error))
        } else {
            (Status::Complete, None)
        };
        self.end(status, error)
    }

    fn end(mut self, status: Status, error: Option<String>) -> TableCopy {
        let skipped: Vec<_> = self
            .skipped
            .iter()
            .map(|range| json!({"low": range.low, "high": range.high, "error": range.error}))
            .collect();
        self.more.extend(super::facts(&json!({
            "mode": MODE,
            "excluded_rows": self.excluded,
            "columns": self.columns,
            "range_queries": self.queries,
            "exact_lookup_recovered": self.recovered_alone,
            "destination_rejected_rows": self.rejected,
            "skipped_rowid_ranges": skipped,
        })));
        let rows = json!(self.rows);
        if self.table == META {
            self.more.insert("source_meta_rows".to_owned(), rows);
            self.more
                .insert("excluded_keys".to_owned(), json!(GENERATED_KEYS));
        } else {
            self.more.insert("source_rows".to_owned(), rows);
        }
        TableCopy {
            status,
            copied: self.copied,
            error,
            more: self.more,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Low,
    High,
}

impl Edge {
    fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::High => "high",
        }
    }
}

/// The first and the last row id. Both are `None` if the table is empty or nobody can read it.
#[derive(Debug, Default)]
struct Bounds {
    low: Option<i64>,
    high: Option<i64>,
    errors: Vec<String>,
    from_index: Vec<&'static str>,
    guessed: Vec<&'static str>,
    probes: Vec<Value>,
}

impl Bounds {
    fn of(conn: &Connection, table: &str) -> Self {
        let mut found = Self::default();
        for (edge, order) in [(Edge::Low, "ASC"), (Edge::High, "DESC")] {
            let sql = format!("SELECT rowid FROM \"{table}\" ORDER BY rowid {order} LIMIT 1");
            match first(conn, &sql, []) {
                Ok(row) => *found.at(edge) = row.as_deref().and_then(<[Cell]>::first).and_then(id),
                Err(error) => {
                    let error = format!("{} rowid: {}", edge.name(), sqlite_message(&error));
                    found.errors.push(error);
                }
            }
        }
        if found.low.is_none() && found.high.is_none() {
            return found;
        }
        if found.low.is_none() || found.high.is_none() {
            found.ask_index(conn, table);
        }
        found.guess(conn, table);
        found
    }

    fn at(&mut self, edge: Edge) -> &mut Option<i64> {
        match edge {
            Edge::Low => &mut self.low,
            Edge::High => &mut self.high,
        }
    }

    /// An ordered read goes through the damaged page. This one can take the answer from an index.
    fn ask_index(&mut self, conn: &Connection, table: &str) {
        let sql = format!("SELECT min(rowid), max(rowid) FROM \"{table}\"");
        match first(conn, &sql, []) {
            Ok(row) => {
                let row = row.unwrap_or_default();
                for (edge, cell) in [Edge::Low, Edge::High].into_iter().zip(&row) {
                    let place = self.at(edge);
                    if place.is_none()
                        && let Some(id) = id(cell)
                    {
                        *place = Some(id);
                        self.from_index.push(edge.name());
                    }
                }
            }
            Err(error) => {
                let error = format!("aggregate rowid bounds: {}", sqlite_message(&error));
                self.errors.push(error);
            }
        }
    }

    fn guess(&mut self, conn: &Connection, table: &str) {
        let missing = [Edge::Low, Edge::High].map(|edge| self.at(edge).is_none());
        for (edge, is_missing) in [Edge::Low, Edge::High].into_iter().zip(missing) {
            if is_missing {
                self.guessed.push(edge.name());
            }
        }
        let [is_low_missing, is_high_missing] = missing;
        if is_high_missing {
            let anchor = self.low.unwrap_or(i64::MIN);
            self.high = Some(self.probe(conn, table, Edge::High, anchor));
        }
        if is_low_missing {
            let anchor = self.high.unwrap_or(i64::MAX);
            self.low = Some(self.probe(conn, table, Edge::Low, anchor));
        }
    }

    /// Looks for the end of the rows from the other edge with steps that become larger. A read of all possible ids would
    /// use up the queries.
    fn probe(&mut self, conn: &Connection, table: &str, edge: Edge, anchor: i64) -> i64 {
        let (is, order, limit, sign) = match edge {
            Edge::High => (">", "ASC", i64::MAX, 1),
            Edge::Low => ("<", "DESC", i64::MIN, -1),
        };
        let sql = format!(
            "SELECT rowid FROM \"{table}\" WHERE rowid {is} ? ORDER BY rowid {order} LIMIT 1"
        );
        let mut probes = 0;
        let mut position = i128::from(anchor);
        let mut step = sign;
        let (bound, is_capped) = loop {
            let next = i64::try_from(position + step)
                .ok()
                .filter(|next| *next != limit);
            let Some(next) = next else {
                break (limit, false);
            };
            probes += 1;
            match first(conn, &sql, [next]) {
                Ok(None) => break (next, true),
                Ok(Some(row)) => {
                    position = row.first().and_then(id).map_or(position, i128::from);
                }
                // The damage is on the way to the answer.
                Err(_) => {}
            }
            step *= 2;
        };
        self.probes.push(json!({
            "edge": edge.name(), "probes": probes, "capped": is_capped, "bound": bound,
        }));
        bound
    }

    fn report(&self) -> Value {
        let mut report = json!({"errors": self.errors, "fallback_edges": self.guessed});
        if self.low.is_none() || self.high.is_none() {
            let name = if self.errors.is_empty() {
                "empty"
            } else {
                "unavailable"
            };
            report[name] = json!(true);
            return report;
        }
        report["low"] = json!(self.low);
        report["high"] = json!(self.high);
        if !self.from_index.is_empty() {
            report["aggregate_edges"] = json!(self.from_index);
        }
        if !self.probes.is_empty() {
            report["edge_probes"] = json!(self.probes);
        }
        report
    }
}

fn id(cell: &Cell) -> Option<i64> {
    match cell {
        Cell::Integer(id) => Some(*id),
        _ => None,
    }
}

/// The expected values are those of `recover_exact_rowid` in `persistence/sqlite/admin/_recovery.py` of Hermes. A damaged file
/// leads there only for some places of the rows, so these tests ask for the row directly.
#[cfg(test)]
mod tests {
    use std::{fs::File, ops::ControlFlow, os::unix::fs::FileExt as _};

    use super::*;

    const NOTES: &str = "CREATE TABLE state_meta (key TEXT PRIMARY KEY, value TEXT)";

    fn notes(more: &str) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(&format!("{NOTES};{more}")).unwrap();
        conn
    }

    fn copy_first(from: &Connection, to: &Connection) -> (Result<bool, RecoveryError>, [u64; 4]) {
        let watch = Watch {
            chunk: 1,
            show: &|_| ControlFlow::Continue(()),
        };
        let columns = ["key", "value"].map(str::to_owned).to_vec();
        let mut salvage = Salvage::new(from, to, META, columns, None, &watch);
        let done = salvage.copy_one(1);
        let Salvage {
            copied,
            excluded,
            rejected,
            recovered_alone,
            ..
        } = salvage;
        (done, [copied, excluded, rejected, recovered_alone])
    }

    #[test]
    fn a_row_that_is_read_alone_is_counted() {
        for (key, counts) in [("a_note", [1, 0, 0, 1]), ("fts_cjk_stale", [0, 1, 0, 0])] {
            let from = notes(&format!("INSERT INTO state_meta VALUES ('{key}', '1')"));
            let (done, found) = copy_first(&from, &notes(""));
            assert!(done.unwrap(), "{key}");
            assert_eq!(found, counts, "{key}");
        }
    }

    #[test]
    fn a_full_disk_is_no_row_that_the_new_file_refuses() {
        let from = notes("INSERT INTO state_meta VALUES ('a_note', hex(zeroblob(99999)))");
        let (done, counts) = copy_first(&from, &notes("PRAGMA max_page_count = 4"));
        // SQLite has ended the transaction, and Python shows the error of the last statement.
        let error = done.unwrap_err().to_string();
        assert_eq!(error, "cannot rollback - no transaction is active");
        assert_eq!(counts, [0; 4]);
    }

    #[test]
    fn a_table_without_any_row_is_no_part_of_a_table() {
        let (from, to) = (notes(""), notes(""));
        let watch = Watch {
            chunk: 1,
            show: &|_| ControlFlow::Continue(()),
        };
        for (copied, status) in [(0, Status::Failed), (1, Status::Partial)] {
            let mut salvage = Salvage::new(&from, &to, META, Vec::new(), None, &watch);
            salvage.copied = copied;
            salvage.skip(1, 9, "database disk image is malformed".to_owned());
            assert_eq!(salvage.end_of_ranges().status, status);
        }
    }

    /// The answers are those of `_probe_populated_edge` of Hermes.
    #[test]
    fn the_search_for_the_last_row_takes_larger_steps() {
        const LAST: i64 = i64::MAX;
        for (rows, edge, anchor, probes, is_capped, bound) in [
            ("(1), (2), (3), (10), (100)", Edge::High, 1, 4, true, 108),
            ("(1), (2), (3), (10), (100)", Edge::High, 100, 1, true, 101),
            ("(1), (2), (3), (10), (100)", Edge::Low, 100, 3, true, -1),
            ("(1), (2), (3), (10), (100)", Edge::Low, 1, 1, true, 0),
            ("(9223372036854775806)", Edge::High, 0, 1, false, LAST),
            ("(-9223372036854775807)", Edge::Low, 0, 1, false, i64::MIN),
        ] {
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch(&format!(
                "CREATE TABLE notes (id INTEGER PRIMARY KEY); INSERT INTO notes VALUES {rows}"
            ))
            .unwrap();
            let mut bounds = Bounds::default();
            assert_eq!(bounds.probe(&conn, "notes", edge, anchor), bound);
            let probe =
                json!({"edge": edge.name(), "probes": probes, "capped": is_capped, "bound": bound});
            assert_eq!(bounds.probes, [probe], "{rows} {edge:?} {anchor}");
        }
    }

    /// The answers are those of `_salvage_rowid_bounds` of Hermes for the same file. The tables of Hermes have an index that
    /// can answer, and this one has none.
    #[test]
    fn a_damaged_end_of_a_table_without_an_index_is_guessed() {
        const PAGE: u64 = 4096;
        let folder = tempfile::tempdir().unwrap();
        for (page, edge, low, high, probes) in
            [(11, "high", 1, i64::MAX, 63), (3, "low", i64::MIN, 9, 64)]
        {
            let path = folder.path().join(edge);
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "PRAGMA page_size = 4096; CREATE TABLE notes (id INTEGER PRIMARY KEY, text); WITH RECURSIVE n(i) AS \
                 (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 9) INSERT INTO notes SELECT i, zeroblob(3000) FROM n;",
            )
            .unwrap();
            drop(conn);
            let file = File::options().write(true).open(&path).unwrap();
            file.write_all_at(b"\xff", (page - 1) * PAGE).unwrap();
            let conn = Connection::open(&path).unwrap();
            let bound = if edge == "low" { low } else { high };
            let expected = json!({
                "errors": [
                    format!("{edge} rowid: database disk image is malformed"),
                    "aggregate rowid bounds: database disk image is malformed",
                ],
                "fallback_edges": [edge],
                "low": low,
                "high": high,
                "edge_probes": [{"edge": edge, "probes": probes, "capped": false, "bound": bound}],
            });
            assert_eq!(Bounds::of(&conn, "notes").report(), expected);
        }
    }
}
