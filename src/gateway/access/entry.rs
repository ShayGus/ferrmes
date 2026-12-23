//! A conversation in the list of the gateway: its key, its id, and the chat where it began. It is a part of
//! `gateway/session.py` of Hermes.
//!
//! The list is a file and a table in the database, and all versions of Hermes read them. So each field has the same
//! name and the same place as there.

use std::sync::LazyLock;

use chrono::DateTime;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::source::{App, Source, source_needs};
use crate::gateway::{
    python::{OnlyPython, known_repr, pattern},
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Dict, Object, Record, is_true, to_text},
    },
};

const PIN_VERSION: &str = "gateway.session_prompt_pin:PROMPT_PIN_VERSION";

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.session:_is_path_unsafe", &[], |call| {
        let (id, is_strict): (Value, bool) = (call.get("value")?, call.get("strict")?);
        Some(leaves_folder(&id, is_strict)?.into())
    }),
    Rule::plain(
        "gateway.session:SessionSource.__post_init__",
        &["scope_id", "guild_id"],
        |call| {
            let field = |name| {
                call.maybe::<Value>(name)
                    .ok()
                    .map(Option::unwrap_or_default)
            };
            let (scope, guild) = (field("scope_id")?, field("guild_id")?);
            let none = Answer::from(Value::Null);
            Some(if !scope.is_null() {
                none.changes("self.guild_id", scope)
            } else if guild.is_null() {
                none
            } else {
                none.changes("self.scope_id", guild)
            })
        },
    ),
    Rule::plain("gateway.session:SessionSource._describe", &[], |call| {
        let kind: Option<String> = call.get("chat_type")?;
        let (person, chat): (String, String) = (call.get("user_label")?, call.get("chat_label")?);
        Some(super::prompt::describe(kind.as_deref(), &person, &chat).into())
    }),
    Rule::plain(
        "gateway.session:SessionSource.description",
        source_needs!(".self"),
        |call| Some(Source::of(call, ".self")?.description().into()),
    ),
    Rule::plain("gateway.session:SessionSource.to_dict", &[], |call| {
        let source: Record<Map<String, Value>> = call.get("self")?;
        Some(Value::Object(write_source(&source.fields)?).into())
    }),
    Rule::flow("gateway.session:SessionSource.from_dict", &[], |call| {
        Box::pin(async move {
            let Dict(data) = call.get("data")?;
            Some(match read_source(&call, &data).await? {
                Ok(fields) => Answer::of(&Record {
                    class: class(&call)?,
                    fields,
                })?,
                Err(error) => Answer::raises(error),
            })
        })
    }),
    Rule::plain("gateway.session:SessionContext.to_dict", &[], |call| {
        let context: Record<Context> = call.get("self")?;
        Some(Value::Object(context.fields.write()?).into())
    }),
    Rule::plain("gateway.session:sanitize_model_override", &[], |call| {
        let kept = model_choice(&call.get("override")?).ok()?;
        Some(kept.map_or(Value::Null, Value::Object).into())
    }),
    Rule::plain(
        "gateway.session:SessionEntry.to_dict",
        &[PIN_VERSION],
        |call| {
            let entry: Record<Map<String, Value>> = call.get("self")?;
            Some(Value::Object(write(call, &entry.fields)?).into())
        },
    ),
    Rule::flow(
        "gateway.session:SessionEntry.from_dict",
        &[PIN_VERSION],
        |call| {
            Box::pin(async move {
                let Dict(data) = call.get("data")?;
                Some(match read(&call, data).await? {
                    Ok(fields) => Answer::of(&Record {
                        class: class(&call)?,
                        fields,
                    })?,
                    Err(error) => Answer::raises(error),
                })
            })
        },
    ),
    Rule::plain(
        "gateway.session:build_channel_continuity_note",
        source_needs!(
            ".source",
            ".entry.prev_session_id",
            ".entry.reset_had_activity",
        ),
        |call| {
            let source = Source::of(call, ".source")?;
            let field = |name| call.need::<Value>(name).filter(is_true);
            let last = field(".entry.prev_session_id").filter(|_| {
                ["slack", "discord"].contains(&source.app())
                    && field(".entry.reset_had_activity").is_some()
            });
            let Some(last) = last else {
                return Some(Value::Null.into());
            };
            Some(note_about_last(&source, &to_text(&last)?).into())
        },
    ),
];

/// A subclass makes objects of its own class.
fn class(call: &Call) -> Option<String> {
    match call.get("cls")? {
        Object::Name { name } => Some(name),
        _ => None,
    }
}

/// Whether an id could point out of the folder of the conversations. The id of a conversation becomes the name of a
/// file. A key (`is_strict` is false) does not, and a chat of Google has `/` inside.
fn leaves_folder(id: &Value, is_strict: bool) -> Option<bool> {
    if !is_true(id) {
        return Some(false);
    }
    let id = to_text(id)?;
    let has_slash = if is_strict {
        id.contains(['/', '\\'])
    } else {
        id.starts_with(['/', '\\'])
    };
    let mut letters = id.chars();
    let is_drive = letters.next().is_some_and(char::is_alphabetic) && letters.next() == Some(':');
    Some(id.contains("..") || has_slash || is_drive)
}

/// The default place of a chat app for an answer that has no chat.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Home {
    platform: App,
    pub(super) chat_id: String,
    pub(super) name: String,
    thread_id: Option<String>,
    user_id: Option<String>,
    scope_id: Option<String>,
}

/// The entries of a dictionary with an app as the key.
pub(super) fn homes(dictionary: &Value) -> Option<Vec<(App, Record<Home>)>> {
    match dictionary.get("$map") {
        Some(rows) => serde_json::from_value(rows.clone()).ok(),
        None => dictionary.as_object()?.is_empty().then(Vec::new),
    }
}

/// The parts of `SessionContext`.
#[derive(Deserialize)]
struct Context {
    source: Record<Map<String, Value>>,
    connected_platforms: Vec<App>,
    home_channels: Value,
    shared_multi_user_session: Value,
    session_key: Value,
    session_id: Value,
    created_at: Value,
    updated_at: Value,
}

impl Context {
    fn write(self) -> Option<Map<String, Value>> {
        let homes = homes(&self.home_channels)?.into_iter().map(|(app, home)| {
            let Home {
                platform,
                chat_id,
                name,
                thread_id,
                user_id,
                scope_id,
            } = home.fields;
            let mut row = Map::from_iter([
                ("platform".to_owned(), platform.0.into()),
                ("chat_id".to_owned(), chat_id.into()),
                ("name".to_owned(), name.into()),
            ]);
            let more = [
                ("thread_id", thread_id),
                ("user_id", user_id),
                ("scope_id", scope_id),
            ];
            for (name, value) in more {
                if let Some(value) = value.filter(|value| !value.is_empty()) {
                    row.insert(name.to_owned(), value.into());
                }
            }
            (app.0, Value::Object(row))
        });
        let apps: Vec<_> = self
            .connected_platforms
            .into_iter()
            .map(|app| app.0)
            .collect();
        Some(Map::from_iter([
            (
                "source".to_owned(),
                write_source(&self.source.fields)?.into(),
            ),
            ("connected_platforms".to_owned(), apps.into()),
            ("home_channels".to_owned(), Value::Object(homes.collect())),
            (
                "shared_multi_user_session".to_owned(),
                self.shared_multi_user_session,
            ),
            ("session_key".to_owned(), self.session_key),
            ("session_id".to_owned(), self.session_id),
            ("created_at".to_owned(), written_time(&self.created_at)?),
            ("updated_at".to_owned(), written_time(&self.updated_at)?),
        ]))
    }
}

/// The text of a time, or nothing for no time.
fn written_time(time: &Value) -> Option<Value> {
    match time {
        Value::Null => Some(Value::Null),
        time => time.get("$time").cloned(),
    }
}

/// These fields of a source are always in the file.
const SOURCE: [&str; 7] = [
    "chat_id",
    "chat_name",
    "chat_type",
    "user_id",
    "user_name",
    "thread_id",
    "chat_topic",
];

/// The source for the file. The other fields are there only when they have a value.
fn write_source(source: &Map<String, Value>) -> Option<Map<String, Value>> {
    let App(app) = serde_json::from_value(source.get("platform")?.clone()).ok()?;
    let mut data = Map::from_iter([("platform".to_owned(), app.into())]);
    for name in SOURCE {
        data.insert(name.to_owned(), source.get(name)?.clone());
    }
    let known = |name: &str| source.get(name).filter(|value| is_true(value)).cloned();
    let mut add = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            data.insert(name.to_owned(), value);
        }
    };
    add("user_id_alt", known("user_id_alt"));
    add("chat_id_alt", known("chat_id_alt"));
    // `guild_id` is the old name of `scope_id`, and older versions read only that one.
    let scope = source.get("scope_id")?;
    let scope = if scope.is_null() {
        known("guild_id")
    } else {
        known("scope_id")
    };
    add("scope_id", scope.clone());
    add("guild_id", scope);
    for name in ["parent_chat_id", "message_id", "profile"] {
        add(name, known(name));
    }
    let yes = |name| known(name).map(|_| Value::Bool(true));
    add("auto_thread_created", yes("auto_thread_created"));
    for name in ["auto_thread_initial_name", "prospective_thread_id"] {
        add(name, known(name));
    }
    add("shared_session", yes("shared_session"));
    Some(data)
}

fn no_field(name: &str) -> HermesError {
    HermesError::new("builtins:KeyError", name)
}

/// The fields of a source from the file. What only the running gateway can know is not in the file, so nobody can
/// write a right into it.
async fn read_source(
    call: &Call,
    data: &Map<String, Value>,
) -> Option<Result<Map<String, Value>, HermesError>> {
    let Some(app) = data.get("platform") else {
        return Some(Err(no_field("platform")));
    };
    let app = match App::named(call, app).await {
        Ok(app) => app,
        Err(error) => return Some(Err(error)),
    };
    let Some(chat) = data.get("chat_id") else {
        return Some(Err(no_field("chat_id")));
    };
    let field = |name: &str| data.get(name).cloned().unwrap_or_default();
    let is = |name: &str| data.get(name).is_some_and(is_true);
    let scope = data.get("scope_id").or(data.get("guild_id"));
    let scope = scope.cloned().unwrap_or_default();
    let kind = data.get("chat_type").cloned();
    let fields = json!({
        "platform": app,
        "chat_id": to_text(chat)?,
        "chat_name": field("chat_name"),
        "chat_type": kind.unwrap_or_else(|| "dm".into()),
        "user_id": field("user_id"),
        "user_name": field("user_name"),
        "thread_id": field("thread_id"),
        "chat_topic": field("chat_topic"),
        "user_id_alt": field("user_id_alt"),
        "chat_id_alt": field("chat_id_alt"),
        "is_bot": false,
        "_transport_adapter_ref": null,
        "scope_id": scope,
        "guild_id": scope,
        "parent_chat_id": field("parent_chat_id"),
        "message_id": field("message_id"),
        "role_authorized": false,
        "profile": field("profile"),
        "profile_route_rejected": false,
        "auto_thread_created": is("auto_thread_created"),
        "auto_thread_initial_name": field("auto_thread_initial_name"),
        "prospective_thread_id": field("prospective_thread_id"),
        "shared_session": is("shared_session"),
        "delivered_via_upstream_relay": false,
        "detached_route": null,
    });
    match fields {
        Value::Object(fields) => Some(Ok(fields)),
        _ => None,
    }
}

/// The model that a person chose for the conversation. A key of an account never goes into the file.
fn model_choice(choice: &Value) -> Result<Option<Map<String, Value>>, OnlyPython> {
    let Some(choice) = choice.as_object() else {
        return Ok(None);
    };
    let mut kept = Map::new();
    for (name, value) in choice {
        let is_known = ["model", "provider", "base_url"].contains(&name.as_str());
        if is_known && !value.is_null() && value != "" {
            kept.insert(name.clone(), to_text(value).ok_or(OnlyPython)?.into());
        }
    }
    Ok(Some(kept).filter(|kept| !kept.is_empty()))
}

/// What the model heard about the chat in the last turn of a person. A turn that no person began uses it again. One
/// that does not say which rule for private data it had is not used.
fn prompt_pin(call: &Call, pin: &Value) -> Option<Value> {
    let version: Value = call.need(PIN_VERSION)?;
    let is_text = |name: &str| pin.get(name).is_some_and(Value::is_string);
    let is_text_or_none = |name: &str| {
        pin.get(name)
            .is_none_or(|text| text.is_string() || text.is_null())
    };
    let is_right = pin.get("version") == Some(&version)
        && is_text("context_key")
        && pin["context_key"] != ""
        && is_text("context_prompt")
        && pin.get("redact_pii").is_some_and(Value::is_boolean)
        && is_text_or_none("channel_prompt")
        && is_text_or_none("parent_chat_id");
    let field = |name: &str| pin.get(name).cloned().unwrap_or_default();
    is_right.then(|| {
        json!({
            "version": version, "context_key": field("context_key"), "context_prompt": field("context_prompt"),
            "redact_pii": field("redact_pii"), "channel_prompt": field("channel_prompt"),
            "parent_chat_id": field("parent_chat_id"),
        })
    })
}

/// The fields that go into the file as they are, with their first value.
fn plain_fields() -> [(&'static str, Value); 17] {
    [
        ("input_tokens", 0.into()),
        ("output_tokens", 0.into()),
        ("cache_read_tokens", 0.into()),
        ("cache_write_tokens", 0.into()),
        ("total_tokens", 0.into()),
        ("last_prompt_tokens", 0.into()),
        ("estimated_cost_usd", 0.0.into()),
        ("cost_status", "unknown".into()),
        ("expiry_finalized", false.into()),
        ("suspended", false.into()),
        ("resume_pending", false.into()),
        ("resume_reason", Value::Null),
        ("is_fresh_reset", false.into()),
        ("was_auto_reset", false.into()),
        ("auto_reset_reason", Value::Null),
        ("reset_had_activity", false.into()),
        ("prev_session_id", Value::Null),
    ]
}

/// The first of [`plain_fields`] that says something about a new beginning. In the file, they come after the others.
const FIRST_RESET_FIELD: usize = 12;

fn write(call: &Call, entry: &Map<String, Value>) -> Option<Map<String, Value>> {
    let field = |name: &str| entry.get(name).cloned();
    let time = |name: &str| written_time(entry.get(name)?);
    let app: Option<App> = serde_json::from_value(field("platform")?).ok()?;
    let created = time("created_at").filter(Value::is_string)?;
    let updated = time("updated_at").filter(Value::is_string)?;
    let toggle = field("yolo")?;
    let plain = plain_fields();
    let (state, reset) = plain.split_at(FIRST_RESET_FIELD);

    let mut data = Map::new();
    let mut add = |name: &str, value: Value| {
        data.insert(name.to_owned(), value);
    };
    add("session_key", field("session_key")?);
    add("session_id", field("session_id")?);
    add("created_at", created);
    add("updated_at", updated);
    add("display_name", field("display_name")?);
    add("platform", app.map_or(Value::Null, |App(app)| app.into()));
    add("chat_type", field("chat_type")?);
    add("metadata", field("metadata")?);
    for (name, _) in state {
        add(name, field(name)?);
    }
    // An older version knows only `yolo`, and there `false` also means that nobody chose.
    add("yolo", (toggle == true).into());
    add("yolo_toggle", toggle);
    add("last_resume_marked_at", time("last_resume_marked_at")?);
    add("active_turn_token", field("active_turn_token")?);
    add("active_turn_started_at", time("active_turn_started_at")?);
    for (name, _) in reset {
        add(name, field(name)?);
    }
    let model = field("model_override")?;
    if is_true(&model) {
        add(
            "model_override",
            model_choice(&model)
                .ok()?
                .map_or(Value::Null, Value::Object),
        );
    }
    if let Some(pin) = prompt_pin(call, &field("prompt_pin")?) {
        add("prompt_pin", pin);
    }
    let bot = field("transport_profile")?;
    if is_true(&bot) {
        add("transport_profile", bot);
    }
    let origin = field("origin")?;
    if !origin.is_null() {
        let origin: Record<Map<String, Value>> = serde_json::from_value(origin).ok()?;
        add("origin", write_source(&origin.fields)?.into());
    }
    Some(data)
}

/// A time in the form that Hermes writes. `None` is another form, and Python knows more of them.
fn time(text: &Value) -> Option<Value> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}([.][0-9]{6})?([+-][0-9]{2}:[0-9]{2})?$",
        )
    });
    let text = text.as_str()?;
    let zone = TIME.captures(text)?.get(2);
    let whole = if zone.is_some() {
        text.to_owned()
    } else {
        format!("{text}Z")
    };
    let is_right = !text.contains(":60") && DateTime::parse_from_rfc3339(&whole).is_ok();
    is_right.then(|| json!({"$time": text}))
}

/// A conversation from the file.
async fn read(
    call: &Call,
    data: Map<String, Value>,
) -> Option<Result<Map<String, Value>, HermesError>> {
    let field = |name: &str| data.get(name).cloned().unwrap_or_default();
    let maybe_time = |name: &str| match field(name) {
        value if !is_true(&value) => Some(Value::Null),
        value => time(&value),
    };
    let origin = match data.get("origin") {
        Some(Value::Object(origin)) => match read_source(call, origin).await? {
            Ok(fields) => {
                let class = "gateway.session:SessionSource".to_owned();
                json!(Record { class, fields })
            }
            Err(error) => return Some(Err(error)),
        },
        _ => Value::Null,
    };
    let mut app = None;
    if let Some(name) = data.get("platform").filter(|name| is_true(name)) {
        match App::named(call, name).await {
            Ok(known) => app = Some(known),
            Err(error) if error.is("builtins:ValueError") => {
                let name = known_repr(name)?;
                tracing::debug!("Unknown platform value {name}: {}", error.text());
            }
            Err(error) => return Some(Err(error)),
        }
    }
    let mut token = field("active_turn_token");
    let mut started = maybe_time("active_turn_started_at")?;
    if token.as_str().is_none_or(str::is_empty) {
        // Both come together. With only one of them, the turn must not go on alone.
        (token, started) = (Value::Null, Value::Null);
    }
    for name in ["session_key", "session_id"] {
        if !data.contains_key(name) {
            return Some(Err(no_field(name)));
        }
    }
    for (name, is_strict) in [("session_id", true), ("session_key", false)] {
        if leaves_folder(&field(name), is_strict)? {
            return Some(Err(HermesError::new(
                "builtins:ValueError",
                format!("Invalid {name}: potential directory traversal detected"),
            )));
        }
    }
    let mut entry = Map::new();
    let mut add = |name: &str, value: Value| {
        entry.insert(name.to_owned(), value);
    };
    add("session_key", field("session_key"));
    add("session_id", field("session_id"));
    add("created_at", time(data.get("created_at")?)?);
    add("updated_at", time(data.get("updated_at")?)?);
    add("origin", origin);
    add("display_name", field("display_name"));
    add("platform", json!(app));
    let kind = data.get("chat_type").cloned();
    add("chat_type", kind.unwrap_or_else(|| "dm".into()));
    let metadata = Some(field("metadata")).filter(is_true);
    let metadata = metadata.unwrap_or_else(|| Map::new().into());
    if !metadata.is_object() {
        return None;
    }
    add("metadata", metadata);
    for (name, first) in plain_fields() {
        add(name, data.get(name).cloned().unwrap_or(first));
    }
    if !data.contains_key("expiry_finalized") {
        // The old name.
        let is_done = data.get("memory_flushed").cloned();
        add("expiry_finalized", is_done.unwrap_or(Value::Bool(false)));
    }
    add(
        "last_resume_marked_at",
        maybe_time("last_resume_marked_at")?,
    );
    add("active_turn_token", token);
    add("active_turn_started_at", started);
    add(
        "model_override",
        json!(model_choice(&field("model_override")).ok()?),
    );
    let bot = field("transport_profile");
    let is_name = bot.as_str().is_some_and(|bot| !bot.is_empty());
    add("transport_profile", if is_name { bot } else { Value::Null });
    add("prompt_pin", json!(prompt_pin(call, &field("prompt_pin"))));
    let toggle = match data.get("yolo_toggle") {
        Some(toggle) => toggle.clone(),
        None if data.get("yolo") == Some(&Value::Bool(true)) => Value::Bool(true),
        None => Value::Null,
    };
    add("yolo", toggle);
    Some(Ok(entry))
}

/// Tells the model where the older part of a channel is, after the conversation started again without a command.
fn note_about_last(source: &Source, last: &str) -> String {
    let thread = source.thread_id.as_deref().unwrap_or_default();
    let place = if thread.is_empty() {
        "channel"
    } else {
        "thread"
    };
    format!(
        "[System note: This {place} had an earlier Hermes session (session_id: {last}) that was auto-reset. If the \
         user refers to earlier work here, or the request depends on this {place}'s history, use the session_search \
         tool to recall that prior session before acting — do not assume an unrelated recent session is the right \
         context.]"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_stays_in_its_folder() {
        for (id, strict, loose) in [
            ("20260101_ab", false, false),
            ("a/b", true, false),
            ("/a", true, true),
            ("a..b", true, true),
            ("C:x", true, true),
        ] {
            let leaves = |is_strict| leaves_folder(&id.into(), is_strict).unwrap();
            assert_eq!((leaves(true), leaves(false)), (strict, loose), "{id}");
        }
    }

    #[test]
    fn a_time_has_the_form_of_hermes() {
        for text in ["2026-12-23T10:00:00", "2026-12-23T10:00:00.123456+02:00"] {
            assert_eq!(time(&text.into()), Some(json!({"$time": text})));
        }
        for text in [
            "2026-12-23",
            "2026-13-23T10:00:00",
            "",
            "2026-12-23T10:00:60",
        ] {
            assert_eq!(time(&text.into()), None, "{text}");
        }
    }
}
