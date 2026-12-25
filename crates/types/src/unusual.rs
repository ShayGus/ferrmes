use std::collections::BTreeMap;

use crate::Json;

/// A stored value, as Hermes reads it.
#[derive(Clone, Debug, PartialEq)]
pub enum StoredValue {
    Integer(i64),
    Real(f64),
    Text(String),
    Bytes(Vec<u8>),
    Json(Json),
}

/// The values of a row that have no place in a Rust type, by the name of their column.
///
/// `SQLite` can have a value of each type in each column, and Hermes takes it as it is. For example, a damaged file can
/// have bytes in the column `tool_name`.
pub type UnusualValues = BTreeMap<&'static str, StoredValue>;
