//! The parts of an event of `SimpleX`, and the commands for its program.

use serde_json::{Value, json};

use crate::gateway::{
    apps::text::{ending, length, text_of},
    python::{first_letters, is_true, json_dumps, str_of, strip},
    rules::{Answer, HermesError, Rule},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.simplex.adapter:_parse_comma_list",
        &[],
        |call| {
            let value: String = call.get("value")?;
            let parts = value.split(',').map(strip).filter(|part| !part.is_empty());
            Some(parts.collect::<Vec<_>>().into())
        },
    ),
    Rule::plain(
        "plugins.platforms.simplex.adapter:_redact_id",
        &[],
        |call| Some(hidden(&call.get("contact_id")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.simplex.adapter:_is_image_ext",
        &[],
        |call| Some(is_picture(&call.get::<String>("ext")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.simplex.adapter:_is_audio_ext",
        &[],
        |call| Some(is_sound(&call.get::<String>("ext")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.simplex.adapter:_mime_for_ext",
        &[],
        |call| Some(mime_for(&call.get::<String>("ext")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.simplex.adapter:_display_name",
        &[],
        |call| {
            let (thing, key): (Value, String) = (call.get("obj")?, call.get("profile_key")?);
            Some(name_of(&thing, &key, &call.get::<Value>("default")?).into())
        },
    ),
    Rule::plain("plugins.platforms.simplex.adapter:_send_cmd", &[], |call| {
        let (chat, items): (String, Value) = (call.get("chat_id")?, call.get("items")?);
        Some(Answer::result(command_for(&chat, &items)))
    }),
    Rule::plain("plugins.platforms.simplex.adapter:_file_key", &[], |call| {
        let (item, number): (Value, Value) = (call.get("chat_item")?, call.get("file_id")?);
        Some(key_of(&item, &number).into())
    }),
    Rule::plain(
        "plugins.platforms.simplex.adapter:_file_transfer_details",
        &[],
        |call| {
            let event: Value = call.get("resp")?;
            let done = Done::new(&event);
            let name = done.name;
            Some(json!({"$tuple": [done.number, done.path, name]}).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.simplex.adapter:SimplexAdapter.get_chat_info",
        &[],
        |call| {
            let chat: String = call.get("chat_id")?;
            let group = chat.strip_prefix("group:");
            let kind = if group.is_some() { "group" } else { "dm" };
            let name = group.unwrap_or(&chat);
            Some(json!({"chat_id": chat, "type": kind, "name": name}).into())
        },
    ),
];

/// The number of a person or a group for the log.
pub(super) fn hidden(number: &Value) -> String {
    let number = text_of(Some(number));
    match length(&number) {
        0 => "<none>".to_owned(),
        1..=4 => number,
        count => {
            let start = first_letters(&number, 2);
            let rest = first_letters(&number, count - 2).len();
            format!("{start}**{}", &number[rest..])
        }
    }
}

fn is_picture(end: &str) -> bool {
    [".jpg", ".jpeg", ".png", ".gif", ".webp"].contains(&&*end.to_lowercase())
}

fn is_sound(end: &str) -> bool {
    [".mp3", ".wav", ".ogg", ".m4a", ".aac", ".opus"].contains(&&*end.to_lowercase())
}

/// The kind of a file by the ending of its name.
pub(super) fn mime_for(end: &str) -> String {
    let word = end.trim_start_matches('.');
    if is_picture(end) {
        format!("image/{word}")
    } else if is_sound(end) {
        format!("audio/{word}")
    } else {
        "application/octet-stream".to_owned()
    }
}

/// The ending of a file: from its path, or from its name.
pub(super) fn ending_of(path: &str, name: &str) -> String {
    let end = ending(path);
    if end.is_empty() { ending(name) } else { end }.to_lowercase()
}

/// The name of a person or a group.
pub(super) fn name_of(thing: &Value, profile: &str, default: &Value) -> Value {
    let short = &thing["localDisplayName"];
    if is_true(short) {
        return short.clone();
    }
    let name = thing[profile].get("displayName");
    name.unwrap_or(default).clone()
}

/// The command that sends these things to a chat. The number of the chat is in it: `SimpleX` loses a message for a name
/// that it does not know.
pub(super) fn command_for(chat: &str, items: &Value) -> Result<String, HermesError> {
    let target = match chat.strip_prefix("group:") {
        Some(group) => format!("#{group}"),
        None => format!("@{chat}"),
    };
    let items = json_dumps(items)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    Ok(format!("/_send {target} json {items}"))
}

/// `str(thing.get(key, ""))`.
pub(super) fn number_in(thing: &Value, key: &str) -> String {
    thing.get(key).map_or_default(str_of)
}

/// The key of a file. Two chats can have a file with the same number.
pub(super) fn key_of(item: &Value, number: &Value) -> String {
    let place = &item["chatInfo"];
    let chat = match place["type"].as_str() {
        Some("group") => format!("group:{}", number_in(&place["groupInfo"], "groupId")),
        Some("direct") => format!("direct:{}", number_in(&place["contact"], "contactId")),
        _ => String::new(),
    };
    format!("{chat}:{}", str_of(number))
}

/// A file that `SimpleX` has now in full.
pub(super) struct Done {
    pub(super) number: Value,
    pub(super) path: Option<String>,
    name: String,
}

impl Done {
    /// The versions of the program have the parts in two places.
    pub(super) fn new(event: &Value) -> Self {
        let places = [
            &event["chatItem"]["chatItem"]["file"],
            &event["rcvFileTransfer"],
        ];
        let number = places.iter().map(|place| &place["fileId"]);
        let number = number.into_iter().find(|number| !number.is_null());
        let mut paths = places.iter().map(|place| &place["fileSource"]["filePath"]);
        let mut names = places.iter().map(|place| &place["fileName"]);
        let path = paths.find(|path| is_true(path));
        Self {
            number: number.cloned().unwrap_or_default(),
            path: path.map(str_of),
            name: names.find(|name| is_true(name)).map_or_default(str_of),
        }
    }
}
