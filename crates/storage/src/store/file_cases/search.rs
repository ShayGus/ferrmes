//! The steps of the cases that search.

use ferrmes_types::{Json, MessageId, Role, SessionId, StoredValue, Timestamp};
use rusqlite::{ToSql, types::Value as Cell};
use serde_json::{Map, Value, json};

use super::{Run, shown_error, text, without_foreign_keys};
use crate::{MessageSearch, ReadOptions, Reader, SearchHit, SearchOrder, StoreError};

impl Run {
    pub(super) fn open_read(&mut self, name: &Value) -> Result<(), StoreError> {
        let reader = Reader::open(
            &self.path("state.db"),
            &self.options(),
            ReadOptions::default(),
        )?;
        self.readers.insert(text(name).to_owned(), reader);
        Ok(())
    }

    /// Rows from another connection. Each message is one second later than the one before it.
    pub(super) fn chat(&mut self, value: &Value) -> Result<(), StoreError> {
        let conn = without_foreign_keys(&self.path("state.db"))?;
        let insert = |table, row: Map<String, Value>| {
            let names: Vec<_> = row.keys().map(String::as_str).collect();
            let places = vec!["?"; row.len()].join(", ");
            let cells: Vec<_> = row.values().map(given).collect();
            let cells: Vec<_> = cells.iter().map(|cell| cell as &dyn ToSql).collect();
            let names = names.join(", ");
            conn.execute(
                &format!("INSERT OR IGNORE INTO {table} ({names}) VALUES ({places})"),
                &*cells,
            )
        };
        let with = |defaults: Value, row: &Value| {
            let (mut all, row) = (defaults, row.as_object().unwrap().clone());
            all.as_object_mut().unwrap().extend(row);
            all.as_object().unwrap().clone()
        };
        let chat = json!({"id": value[0], "source": "cli", "started_at": 1.7e9});
        insert("sessions", with(chat, &value[1]))?;
        for message in value[2].as_array().unwrap() {
            self.clock += 1.0;
            let defaults = json!({"session_id": value[0], "role": "user", "timestamp": self.clock});
            let mut row = with(defaults, message);
            if let Some(Value::Array(parts)) = row.get("content") {
                let parts = parts.iter().map(|part| {
                    let count = usize::try_from(part[1].as_u64().unwrap()).unwrap();
                    text(&part[0]).repeat(count)
                });
                let content: String = parts.collect();
                row.insert("content".to_owned(), content.into());
            }
            insert("messages", row)?;
        }
        Ok(())
    }

    pub(super) fn search(&self, value: &Value) -> Value {
        let options = value.get(2).and_then(Value::as_object);
        let options = options.cloned().unwrap_or_default();
        let is_full = options.get("full") == Some(&Value::Bool(true));
        let queries = value[1].as_array().unwrap().iter().map(|query| {
            let search = MessageSearch {
                needs_context: is_full,
                ..asked(text(query), &options)
            };
            let name = text(&value[0]);
            let found = match self.readers.get(name) {
                Some(reader) => reader.search_messages(&search),
                None => self.stores[name].search_messages(&search),
            };
            match found {
                Ok(hits) if is_full => hits.into_iter().map(shown).collect(),
                Ok(hits) => hits
                    .into_iter()
                    .map(|hit| {
                        let hit = shown(hit);
                        json!([hit["id"], hit["snippet"]])
                    })
                    .collect(),
                Err(error) => shown_error(&error),
            }
        });
        queries.collect()
    }
}

/// A cell of a case.
fn given(value: &Value) -> Cell {
    match value {
        Value::Null => Cell::Null,
        Value::Number(number) => number
            .as_i64()
            .map_or_else(|| number.as_f64().unwrap().into(), Cell::from),
        Value::String(text) => text.clone().into(),
        value => base16ct::lower::decode_vec(text(&value["$bytes"]))
            .unwrap()
            .into(),
    }
}

/// The search with the options of Hermes.
fn asked(query: &str, options: &Map<String, Value>) -> MessageSearch {
    let texts = |name: &str| {
        let texts = options.get(name)?.as_array().unwrap().iter();
        Some(
            texts
                .map(|value| text(value).to_owned())
                .collect::<Vec<_>>(),
        )
    };
    let number = |name: &str| options.get(name).map(|value| value.as_i64().unwrap());
    let chat = |id: String| SessionId::new(id).unwrap();
    let mut search = MessageSearch::new(query);
    for name in options.keys() {
        match name.as_str() {
            "full" => {}
            "source_filter" => search.sources = texts(name),
            "exclude_sources" => search.without_sources = texts(name),
            "role_filter" => {
                search.roles = texts(name).unwrap().into_iter().map(Role::from).collect();
            }
            "limit" => search.limit = number(name).unwrap(),
            "offset" => search.offset = number(name).unwrap(),
            "sort" => {
                search.order = match text(&options[name]) {
                    "newest" => SearchOrder::Newest,
                    "oldest" => SearchOrder::Oldest,
                    order => panic!("unknown order {order}"),
                }
            }
            "include_inactive" => search.with_inactive = options[name] == true,
            "after_ts" => search.started_from = number(name),
            "before_ts" => search.started_before = number(name),
            "session_ids" => {
                search.sessions = Some(texts(name).unwrap().into_iter().map(chat).collect());
            }
            "compacted_in_session" => {
                search.compacted_in = Some(chat(text(&options[name]).to_owned()));
            }
            name => panic!("unknown option {name}"),
        }
    }
    search
}

fn shown(hit: SearchHit) -> Value {
    let context = hit.context.iter().map(|message| {
        let role = message.role.as_str();
        Some(json!({"role": role, "content": message.content.as_str().ok()?}))
    });
    // `serde_json` has no half of a pair, so the answers of Hermes have such a list as the text of its JSON.
    let context = context.collect::<Option<Value>>().unwrap_or_else(|| {
        let messages = hit.context.iter().map(|message| {
            let text = Json::from(&*message.content);
            let role = message.role.as_str();
            format!(r#"{{"role": "{role}", "content": {}}}"#, text.as_str())
        });
        json!({"$json": format!("[{}]", messages.collect::<Vec<_>>().join(", "))})
    });
    let mut shown = json!({
        "id": hit.id.map(MessageId::get),
        "session_id": hit.session_id.map(|id| id.to_string()),
        "role": hit.role.as_str(),
        "snippet": hit.snippet,
        "timestamp": hit.timestamp.map(Timestamp::as_secs_f64),
        "tool_name": hit.tool_name,
        "source": hit.source,
        "model": hit.model,
        "session_started": hit.session_started.map(Timestamp::as_secs_f64),
        "context": context,
    });
    for (name, value) in hit.unusual {
        shown[name] = match value {
            StoredValue::Integer(number) => number.into(),
            StoredValue::Real(number) => number.into(),
            StoredValue::Text(text) => text.into(),
            StoredValue::Bytes(bytes) => {
                json!({"$bytes": base16ct::lower::encode_string(&bytes)})
            }
            StoredValue::Json(json) => json!({"$json": json.as_str()}),
        };
    }
    shown
}
