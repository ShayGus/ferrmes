//! A message or a chat as its cells are in the file, for a program that gets the whole row.

use std::rc::Rc;

use ferrmes_types::{Json, JsonObject, MessageDetails, Role, Timestamp, ToolCall, ToolCallId};
use rusqlite::{
    Connection, Params,
    types::{Value, ValueRef},
};

use super::{Fields, identity::display_identity, read};
use crate::{
    StoreError,
    columns::{Cells, is_truthy},
    hermes_format::json,
};

#[derive(Clone, Debug)]
pub(crate) struct Row {
    names: Rc<[String]>,
    cells: Vec<Value>,
}

impl Row {
    /// The rows of a statement. Python stops at a text that is not UTF-8, and so does this.
    pub(crate) fn all(
        conn: &Connection,
        sql: &str,
        values: impl Params,
    ) -> rusqlite::Result<Vec<Self>> {
        let mut query = conn.prepare_cached(sql)?;
        let names: Rc<[String]> = query.column_names().map(str::to_owned).collect();
        let mut rows = query.query(values)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            Cells::validate_text(row)?;
            let cells = (0..names.len()).map(|place| row.get(place));
            found.push(Self {
                names: Rc::clone(&names),
                cells: cells.collect::<Result<_, _>>()?,
            });
        }
        Ok(found)
    }

    pub(crate) fn every_cell(&self) -> Result<JsonObject, StoreError> {
        let mut object = JsonObject::default();
        for name in &*self.names {
            object.insert(name, self.json(name)?);
        }
        Ok(object)
    }

    /// The first column with the name counts.
    fn place(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|known| known == name)
    }

    /// A column that the statement did not read is empty.
    pub(crate) fn cell(&self, name: &str) -> ValueRef<'_> {
        self.place(name)
            .map_or(ValueRef::Null, |place| (&self.cells[place]).into())
    }

    pub(crate) fn set(&mut self, name: &str, value: impl Into<Value>) {
        if let Some(place) = self.place(name) {
            self.cells[place] = value.into();
        }
    }

    pub(super) fn id(&self) -> i64 {
        self.integer("id").unwrap_or_default()
    }

    pub(super) fn integer(&self, name: &str) -> Option<i64> {
        self.cell(name).as_i64_or_null().ok().flatten()
    }

    /// A text with something in it.
    pub(crate) fn filled(&self, name: &str) -> Option<&str> {
        self.text(name).filter(|text| !text.is_empty())
    }

    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        self.cell(name).as_str_or_null().ok().flatten()
    }

    pub(crate) fn is(&self, name: &str) -> bool {
        is_truthy(self.cell(name))
    }

    pub(crate) fn json(&self, name: &str) -> Result<Json, StoreError> {
        Ok(match self.cell(name) {
            ValueRef::Null => serde_json::Value::Null.into(),
            ValueRef::Integer(number) => number.into(),
            ValueRef::Real(number) => number.into(),
            ValueRef::Text(_) => Json::from(self.text(name).unwrap_or_default()),
            ValueRef::Blob(_) => return Err(no_json()),
        })
    }

    pub(super) fn time(&self) -> f64 {
        match self.cell("timestamp") {
            ValueRef::Real(seconds) => seconds,
            #[expect(
                clippy::cast_precision_loss,
                reason = "Python compares the two the same way"
            )]
            ValueRef::Integer(seconds) => seconds as f64,
            _ => f64::NAN,
        }
    }

    /// What the copies of a message have in common.
    pub(super) fn identity(&self, warnings: &mut Vec<&'static str>) -> Result<Vec<u8>, StoreError> {
        let content = read::content(self.cell("content"), warnings)?;
        let role = Role::from(self.text("role").unwrap_or_default().to_owned());
        let calls = self
            .text("tool_calls")
            .and_then(|calls| Json::parse(calls).ok()?.to_items())
            .unwrap_or_default();
        let calls: Vec<_> = calls.into_iter().map(ToolCall::from).collect();
        let call = self
            .text("tool_call_id")
            .map(|id| ToolCallId::from(id.to_owned()));
        let details = MessageDetails {
            api_content: self.text("api_content").map(str::to_owned),
            display_kind: self.text("display_kind").map(str::to_owned),
            ..MessageDetails::default()
        };
        let fields = Fields {
            tool_calls: &calls,
            call_id: call.as_ref(),
            tool_name: self.text("tool_name"),
            ..Fields::new(&role, &content)
        };
        let time = Timestamp::from_secs_f64(self.time());
        let raw = self
            .place("content")
            .map_or(&Value::Null, |place| &self.cells[place]);
        let identity = display_identity(fields, &details, raw, self.text("tool_calls"), time)?;
        Ok(identity.to_vec())
    }

    /// The row as the JSON that Hermes gives to a program.
    pub(super) fn to_json(
        &self,
        warnings: &mut Vec<&'static str>,
    ) -> Result<JsonObject, StoreError> {
        let mut object = JsonObject::default();
        for name in &*self.names {
            let cell = self.cell(name);
            let value = match name.as_str() {
                "display_identity" | "display_order" | "_content_truncated" | "_content_bytes"
                | "_content_chars" => continue,
                "_compressed_summary" => {
                    if !is_truthy(cell) {
                        continue;
                    }
                    true.into()
                }
                "content" => read::content(cell, warnings)?
                    .into_json()
                    .ok_or_else(no_json)?,
                "tool_calls" if is_truthy(cell) => {
                    json::or_warn(json::from_cell(cell), || warnings.push(read::NO_TOOL_CALLS))?
                        .unwrap_or_else(|| Json::from_iter::<[Json; 0]>([]))
                }
                "display_metadata" => read::metadata(cell, warnings)?
                    .map_or_else(|| serde_json::Value::Null.into(), |data| (&data).into()),
                _ => self.json(name)?,
            };
            object.insert(name, value);
        }
        if self.is("_content_truncated") {
            object.insert("content_truncated", true.into());
            for name in ["content_bytes", "content_chars"] {
                if let Some(count) = self.integer(&format!("_{name}")) {
                    object.insert(name, count.into());
                }
            }
        }
        Ok(object)
    }

    /// The ids in a cell with a JSON list.
    pub(super) fn uids(&self, name: &str, warnings: &mut Vec<&'static str>) -> Vec<String> {
        const INVALID: &str = "Failed to deserialize a message uid list, falling back to []";
        let Some(text) = self.text(name) else {
            return Vec::new();
        };
        let Ok(list) = Json::parse(text) else {
            warnings.push(INVALID);
            return Vec::new();
        };
        let mut uids = Vec::new();
        for item in list.to_items().unwrap_or_default() {
            let text = item.to_text().and_then(|text| text.into_string().ok());
            if let Some(text) = text.filter(|text| !text.is_empty() && !uids.contains(text)) {
                uids.push(text);
            }
        }
        uids
    }
}

fn no_json() -> StoreError {
    StoreError::WrongType("Object of type bytes is not JSON serializable".to_owned())
}
