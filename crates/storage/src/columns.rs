//! Reads the cells of a row.
//!
//! `SQLite` can have a value of each type in each column, and Hermes takes it as it is. A Rust field has one type, so a
//! value of another type goes to the unusual values of the row.

use ferrmes_types::{
    EmptyIdError, MessageId, StoredMessageId, StoredValue, Timestamp, UnusualValues,
};
use rusqlite::{Error, Row, ffi, types::ValueRef};

use crate::{
    StoreError,
    hermes_format::{cell_to_int, parse_integer, repr::cell_repr},
};

/// The cells of a row, and the values that have no place in a field.
pub(crate) struct Cells<'row> {
    row: &'row Row<'row>,
    unusual: UnusualValues,
}

impl<'row> Cells<'row> {
    /// Python stops the whole read at a text that is not UTF-8, also in a column that nobody uses.
    pub(crate) fn new(row: &'row Row<'row>) -> rusqlite::Result<Self> {
        Self::validate_text(row)?;
        Ok(Self {
            row,
            unusual: UnusualValues::new(),
        })
    }

    pub(crate) fn validate_text(row: &Row<'_>) -> rusqlite::Result<()> {
        for place in 0..row.as_ref().column_count() {
            if let ValueRef::Text(text) = row.get_ref(place)?
                && str::from_utf8(text).is_err()
            {
                let column = row.as_ref().column_name(place)?;
                let text = String::from_utf8_lossy(text);
                // The error of Python, which goes into the log.
                return Err(Error::SqliteFailure(
                    ffi::Error::new(ffi::SQLITE_ERROR),
                    Some(format!(
                        "Could not decode to UTF-8 column '{column}' with text '{text}'"
                    )),
                ));
            }
        }
        Ok(())
    }

    /// The id of a message. It is a text in a file from an even older form.
    pub(crate) fn row_id(&self) -> Result<StoredMessageId, StoreError> {
        let cell = self.get("id")?;
        let number = match cell {
            ValueRef::Integer(id) => return Ok(MessageId::new(id).into()),
            ValueRef::Text(text) => str::from_utf8(text).ok().and_then(parse_integer),
            ValueRef::Blob(text) if text.is_ascii() => {
                str::from_utf8(text).ok().and_then(parse_integer)
            }
            ValueRef::Real(value) if value.is_finite() => {
                let value = value.trunc();
                Some(if value == 0.0 {
                    "0".to_owned()
                } else {
                    format!("{value:.0}")
                })
            }
            ValueRef::Real(value) if value.is_infinite() => {
                return Err(StoreError::InfiniteInteger);
            }
            _ => {
                cell_to_int(cell)?;
                None
            }
        };
        number
            .as_deref()
            .and_then(StoredMessageId::from_decimal)
            .ok_or_else(|| StoreError::InvalidNumber(cell_repr(cell)))
    }

    pub(crate) fn get(&self, column: &str) -> rusqlite::Result<ValueRef<'row>> {
        self.row.get_ref(column)
    }

    pub(crate) fn text(&mut self, column: &'static str) -> rusqlite::Result<Option<String>> {
        let cell = self.get(column)?;
        if let Ok(text) = cell.as_str_or_null() {
            return Ok(text.map(str::to_owned));
        }
        self.keep_cell(column, cell);
        Ok(None)
    }

    pub(crate) fn integer(&mut self, column: &'static str) -> rusqlite::Result<Option<i64>> {
        let cell = self.get(column)?;
        if let Ok(number) = cell.as_i64_or_null() {
            return Ok(number);
        }
        self.keep_cell(column, cell);
        Ok(None)
    }

    /// `int()` of Python: a fraction loses what follows the point, and a number below zero keeps its sign.
    pub(crate) fn counted(&mut self, column: &'static str) -> rusqlite::Result<Option<i64>> {
        let cell = self.get(column)?;
        if let Ok(number) = cell.as_i64_or_null() {
            return Ok(number);
        }
        if let ValueRef::Real(number) = cell {
            return Ok(python_int(number));
        }
        self.keep_cell(column, cell);
        Ok(None)
    }

    pub(crate) fn time(&mut self, column: &'static str) -> rusqlite::Result<Option<Timestamp>> {
        let cell = self.get(column)?;
        if let Ok(seconds) = cell.as_f64_or_null() {
            return Ok(seconds.map(Timestamp::from_secs_f64));
        }
        self.keep_cell(column, cell);
        Ok(None)
    }

    /// A text that has a type of its own, and that type has no empty text.
    pub(crate) fn id<T>(&mut self, column: &'static str) -> rusqlite::Result<Option<T>>
    where
        T: TryFrom<String, Error = EmptyIdError>,
    {
        let id = self.text(column)?.map(T::try_from);
        if let Some(Err(EmptyIdError)) = id {
            self.keep(column, StoredValue::Text(String::new()));
        }
        Ok(id.and_then(Result::ok))
    }

    /// `bool(cell)`.
    pub(crate) fn flag(&self, column: &str) -> rusqlite::Result<bool> {
        self.get(column).map(is_truthy)
    }

    pub(crate) fn keep(&mut self, column: &'static str, value: StoredValue) {
        self.unusual.insert(column, value);
    }

    pub(crate) fn keep_cell(&mut self, column: &'static str, cell: ValueRef<'_>) {
        let value = match cell {
            ValueRef::Null => return,
            ValueRef::Integer(number) => StoredValue::Integer(number),
            ValueRef::Real(number) => StoredValue::Real(number),
            ValueRef::Text(text) => StoredValue::Text(String::from_utf8_lossy(text).into_owned()),
            ValueRef::Blob(bytes) => StoredValue::Bytes(bytes.to_vec()),
        };
        self.keep(column, value);
    }

    pub(crate) fn into_unusual(self) -> UnusualValues {
        self.unusual
    }
}

/// `int(number)` of Python, when the number fits in the token counters.
fn python_int(number: f64) -> Option<i64> {
    if !number.is_finite() {
        return None;
    }
    let truncated = number.trunc();
    #[expect(
        clippy::cast_precision_loss,
        reason = "the bound is only a range check"
    )]
    if truncated < i64::MIN as f64 || truncated > i64::MAX as f64 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the range check above keeps the value inside i64"
    )]
    Some(truncated as i64)
}

/// `bool(cell)`: Python counts zero and an empty text as false.
pub(crate) fn is_truthy(cell: ValueRef<'_>) -> bool {
    match cell {
        ValueRef::Null => false,
        ValueRef::Integer(number) => number != 0,
        ValueRef::Real(number) => number != 0.0,
        ValueRef::Text(bytes) | ValueRef::Blob(bytes) => !bytes.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::python_int;

    /// Point 5 of ferrmes-7th.28. The float equal to the `i64` bound is still a count.
    #[test]
    #[expect(
        clippy::cast_precision_loss,
        reason = "the bound is the float the check compares"
    )]
    fn the_float_bound_of_i64_is_kept() {
        assert_eq!(python_int(i64::MIN as f64), Some(i64::MIN));
        assert_eq!(python_int(i64::MAX as f64), Some(i64::MAX));
    }
}
