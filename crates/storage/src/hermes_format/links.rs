//! The fixed ids of messages and of tool calls in their cells.

use ferrmes_types::{CallUids, Json, JsonObject, MessageUid, ToolCallUid, ToolCallUids, Wtf8Buf};

/// Ids that one cell keeps as JSON.
pub(crate) trait StoredLinks: Default {
    /// `None` if there are no ids: Hermes leaves the cell empty.
    fn to_json(&self) -> Option<Json>;
    /// `None` if the JSON has something else.
    fn from_json(json: &Json) -> Option<Self>;
}

/// The messages that Hermes joined into one.
impl StoredLinks for Vec<MessageUid> {
    fn to_json(&self) -> Option<Json> {
        let uids = self.iter().map(|uid| Json::from(uid.as_str()));
        (!self.is_empty()).then(|| uids.collect())
    }

    fn from_json(json: &Json) -> Option<Self> {
        let uids = json.to_items()?;
        uids.iter()
            .map(|uid| MessageUid::new(text(uid)?).ok())
            .collect()
    }
}

/// Hermes sorts the ids of the provider. The map does the same.
impl StoredLinks for ToolCallUids {
    fn to_json(&self) -> Option<Json> {
        let uids = self.iter().map(|(id, uids)| {
            let uids = match uids {
                CallUids::One(uid) => uid.as_str().into(),
                CallUids::Each(uids) => uids.iter().map(|uid| Json::from(uid.as_str())).collect(),
            };
            (id.as_wtf8().to_owned(), uids)
        });
        (!self.is_empty()).then(|| (&uids.collect::<JsonObject>()).into())
    }

    fn from_json(json: &Json) -> Option<Self> {
        let uid = |json: &Json| ToolCallUid::new(text(json)?).ok();
        let uids = json.to_object()?;
        uids.iter()
            .map(|(id, uids)| {
                let uids = match uids.to_items() {
                    Some(uids) => CallUids::Each(uids.iter().map(uid).collect::<Option<_>>()?),
                    None => CallUids::One(uid(uids)?),
                };
                Some((id.to_owned().into(), uids))
            })
            .collect()
    }
}

fn text(json: &Json) -> Option<String> {
    json.to_text().map(Wtf8Buf::into_string)?.ok()
}
