//! Reads rows as the `sqlite3` module of Python does.

use rusqlite::{
    Connection, Params, Rows, Statement, fallible_streaming_iterator::FallibleStreamingIterator,
    types::Value,
};

use crate::columns::Cells;

/// The values of one row.
pub(super) type Record = Vec<Value>;

/// Python looks for the next row before it gives this one. So damage behind a row also loses the row itself, and the
/// numbers in the report depend on that.
pub(super) struct Cursor<'stmt>(Rows<'stmt>);

impl<'stmt> Cursor<'stmt> {
    pub(super) fn new(
        statement: &'stmt mut Statement<'_>,
        values: impl Params,
    ) -> rusqlite::Result<Self> {
        let mut rows = statement.query(values)?;
        rows.advance()?;
        Ok(Self(rows))
    }

    pub(super) fn next(&mut self) -> rusqlite::Result<Option<Record>> {
        let Some(row) = self.0.get() else {
            return Ok(None);
        };
        Cells::validate_text(row)?;
        let values = (0..row.as_ref().column_count())
            .map(|place| row.get(place))
            .collect::<rusqlite::Result<_>>()?;
        self.0.advance()?;
        Ok(Some(values))
    }

    /// The next rows, and none at the end.
    pub(super) fn take(&mut self, count: usize) -> rusqlite::Result<Vec<Record>> {
        let mut records = Vec::new();
        while records.len() < count
            && let Some(record) = self.next()?
        {
            records.push(record);
        }
        Ok(records)
    }
}

/// The first row that a statement gives.
pub(super) fn first(
    conn: &Connection,
    sql: &str,
    values: impl Params,
) -> rusqlite::Result<Option<Record>> {
    let mut statement = conn.prepare(sql)?;
    Cursor::new(&mut statement, values)?.next()
}
