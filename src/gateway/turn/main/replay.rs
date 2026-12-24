//! The messages of a chat in the form that the agent gets for its next turn.

use serde::Serialize;
use serde_json::{Value, json};

use super::super::tools::or_nothing;
use crate::gateway::{
    access::{
        ask::Done,
        dictionary::{Dictionary, field, is_dictionary},
    },
    busy::{made, partial},
    python::{is_space, str_of, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Set, Truth, Tuple, is_true},
    },
};

/// The app Telegram gives the chat this prompt when the agent also hears what others say in a group.
const OBSERVED_PROMPT: &str = "observed Telegram group context";
const OBSERVED: &str = "[Observed Telegram group context - context only, not requests]";
const ADDRESSED: &str = "[Current addressed message - answer only this unless it explicitly asks you to use the \
                         observed context]";
/// The notes of older releases that told the agent to go on. They are no words of the person.
const NOTES: [&str; 2] = [
    "[System note: Your previous turn",
    "[System note: A new message",
];
/// What the provider needs back with each answer: its thoughts and its signatures.
const OF_ANSWER: [&str; 6] = [
    "reasoning",
    "reasoning_content",
    "reasoning_details",
    "codex_reasoning_items",
    "codex_message_items",
    "finish_reason",
];
/// The marks of the database. They say which rows a message stands for.
const UID: &str = "message_uid";
const ABSORBED: &str = "_absorbed_message_uids";
const STORED: &str = "_db_persisted";
const OF_ROWS: [&str; 4] = [
    "_merged_durable_rows",
    "_unnamed_durable_rows",
    "_retired_durable_rows",
    "_merged_turn_prefix",
];
const SENT: &str = "api_content";
const MORE_FIELDS: &str = "gateway.run:replay_metadata_fields";
const WITH_TIME: &str = "gateway.message_timestamps:render_user_content_with_timestamp";
const WITHOUT_TIME: &str = "gateway.message_timestamps:strip_leading_message_timestamps";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(
        "gateway.run:_build_replay_entry",
        |call, role: Value, content: Value, msg: Value, preserve_timestamp: Truth| async {
            let more = Live::name(call, MORE_FIELDS);
            let more: Value = more.call("", [&msg]).await?;
            Ok(entry(&role, &content, &msg, preserve_timestamp.0, &more))
        }
    ),
    plain!(
        "gateway.run:_uses_telegram_observed_group_context",
        &[],
        |_call, channel_prompt: Option<String>| hears_others(channel_prompt.as_deref())
    ),
    plain!(
        "gateway.run:_message_timestamps_enabled",
        &[],
        |_call, user_config: Value| {
            let gateway = Some(&user_config).filter(|config| is_dictionary(config));
            let gateway = gateway.and_then(|config| field(config, "gateway"));
            let shows = gateway
                .filter(|gateway| is_dictionary(gateway))
                .and_then(|gateway| field(gateway, "message_timestamps"));
            match shows {
                Some(shows) if is_dictionary(shows) => field(shows, "enabled").is_some_and(is_true),
                shows => shows.is_some_and(is_true),
            }
        }
    ),
    plain!(
        "gateway.run:_has_replayable_sidecar",
        &[],
        |_call, role: Value, content: Value, msg: Value| was_only_sent(&role, &content, &msg)
    ),
    flow!(
        "gateway.run:_build_gateway_agent_history",
        |call, history: Value, channel_prompt: Option<String>, inject_timestamps: Truth| async {
            let near = Live::name(call, "hermes_time:get_timezone");
            let zone = near.make("", ()).await?;
            let work = History {
                near: &near,
                zone: &zone,
                hears_others: hears_others(channel_prompt.as_deref()),
                has_times: inject_timestamps.0,
            };
            let rows = history.as_array().map_or(&[][..], Vec::as_slice);
            Box::pin(work.of(rows)).await
        }
    ),
    flow!("gateway.run:_select_cached_agent_history", |call| async {
        let kept = Live::argument(call, "persisted_history");
        let list = Object::name("builtins:list");
        let live = Live::argument(call, "live_history");
        let is_list = kept.function::<bool>("builtins:isinstance", (&live, list));
        if is_list.await? && is_newer(&live, &kept).await? {
            return Ok(made("builtins:list", &[live]));
        }
        Ok(json!(kept))
    })
    .keeps(&["live_history", "persisted_history"]),
    plain!(
        "gateway.run:_wrap_current_message_with_observed_context",
        &[],
        |_call, message: Value, observed_context: Value| {
            if is_true(&observed_context) {
                with_context(message, &str_of(&observed_context))
            } else {
                message
            }
        }
    ),
    plain!(
        "gateway.run:_last_transcript_timestamp",
        &[],
        |_call, history: Value| {
            let rows = history.as_array().map_or(&[][..], Vec::as_slice);
            let last = rows.iter().rev().filter(|row| is_dictionary(row));
            let mut last = last.filter(|row| is_of_person_or_agent(row));
            let time = last.next().and_then(|row| field(row, "timestamp"));
            time.cloned()
        }
    ),
    plain!(
        "gateway.run:_is_auto_continue_noise",
        &[],
        |_call, content: Value| content.as_str().is_some_and(is_note)
    ),
    plain!(
        "gateway.run:_strip_auto_continue_noise",
        &[],
        |_call, content: Value| {
            match content.as_str().filter(|text| is_note(text)) {
                Some(text) => without_notes(text).into(),
                None => content,
            }
        }
    ),
    flow!(
        "gateway.run:_slack_ignored_channels_from_gateway_config",
        |call| async {
            let items = ignored(call).await?;
            Ok(Set {
                items,
                is_frozen: false,
            })
        }
    )
    .keeps(&["adapter", "config"]),
    plain!(
        "gateway.run:_slack_parent_channel_id",
        &[],
        |_call, chat_id: Value| channel(&chat_id)
    ),
    flow!(
        "gateway.run:_is_slack_ignored_channel",
        |call, chat_id: Value| async {
            let channel = channel(&chat_id);
            let ignored = ignored(call).await?;
            Ok(!channel.is_empty() && ignored.iter().any(|id| id == "*" || *id == channel))
        }
    )
    .keeps(&["adapter", "config"]),
];

fn hears_others(prompt: Option<&str>) -> bool {
    prompt.is_some_and(|prompt| prompt.contains(OBSERVED_PROMPT))
}

/// Whether the row has words of the person or of the agent. The other rows are notes of the gateway.
fn is_of_person_or_agent(row: &Value) -> bool {
    let role = field(row, "role").filter(|role| is_true(role));
    role.is_some_and(|role| role != "session_meta" && role != "system")
}

fn is_note(text: &str) -> bool {
    NOTES.iter().any(|note| text.starts_with(note))
}

/// The words of the person behind the notes.
fn without_notes(mut text: &str) -> &str {
    while is_note(text) {
        let Some((_, rest)) = text.split_once(']') else {
            return "";
        };
        text = rest.trim_start_matches(is_space);
    }
    text
}

/// Whether the words of an answer are only in the form that went to the model.
fn was_only_sent(role: &Value, content: &Value, row: &Value) -> bool {
    let sent = field(row, SENT).and_then(Value::as_str);
    role == "assistant" && !is_true(content) && sent.is_some_and(|sent| !sent.is_empty())
}

/// A message without a call of a tool. `more` are the marks that the agent wants to keep.
fn entry(role: &Value, content: &Value, row: &Value, has_time: bool, more: &Value) -> Dictionary {
    let some = |name: &str| field(row, name).filter(|value| is_true(value));
    let mut entry = Dictionary::default();
    entry.put("role", role.clone());
    entry.put("content", content.clone());
    let is_agent = role == "assistant";
    // The form that went to the model stays only when nobody changed the words.
    if let Some(sent) = some(SENT).filter(|sent| sent.is_string())
        && (is_agent || role == "user")
        && field(row, "content").unwrap_or(&Value::Null) == content
    {
        entry.put(SENT, sent.clone());
    }
    for name in OF_ANSWER.into_iter().filter(|_| is_agent) {
        // For some providers an empty text here says that the model did not think.
        let value = if name == "reasoning_content" {
            field(row, name).filter(|value| !value.is_null())
        } else {
            some(name)
        };
        if let Some(value) = value {
            entry.put(name, value.clone());
        }
    }
    if let Some(time) = some("timestamp").filter(|_| has_time) {
        entry.put("timestamp", time.clone());
    }
    entry.update(Dictionary::or_empty(Some(more)));
    if let Some(uid) = some(UID).filter(|uid| uid.is_string()) {
        entry.put(UID, uid.clone());
    }
    if let Some(uids) = some(ABSORBED).filter(|uids| uids.is_array()) {
        entry.put(ABSORBED, uids.clone());
    }
    if some(STORED).is_some() {
        entry.put(STORED, true);
    }
    for name in OF_ROWS {
        if let Some(value) = some(name) {
            entry.put(name, value.clone());
        }
    }
    entry
}

struct History<'a> {
    near: &'a Live<'a>,
    zone: &'a Option<Live<'a>>,
    /// The words of others in a group come apart from the messages for the agent.
    hears_others: bool,
    has_times: bool,
}

/// One message before it becomes an entry.
struct Row<'a> {
    stored: &'a Value,
    content: Value,
    time: Value,
}

impl History<'_> {
    /// `list(map(function, lists))` for a function that also takes the time zone.
    async fn each(&self, function: &str, lists: impl Serialize) -> Done<Vec<Value>> {
        let named = json!({"tz": self.zone});
        let function = partial(self.near, [Object::name(function)], named).await?;
        let mut args = vec![json!(function)];
        args.extend(json!(lists).as_array().into_iter().flatten().cloned());
        let all = made("builtins:map", &args);
        self.near.function("builtins:list", [all]).await
    }

    async fn with_time(&self, text: &str, time: &Value) -> Done<String> {
        let mut all = self.each(WITH_TIME, ([text], [time])).await?;
        Ok(str_of(&all.pop().unwrap_or_default()))
    }

    /// The text without the time in front, and that time.
    async fn without_times(&self, texts: Vec<&str>) -> Done<Vec<(String, Value)>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let all = self.each(WITHOUT_TIME, [texts]).await?;
        let pair = |pair: Value| {
            let pair = serde_json::from_value::<Tuple<(String, Value)>>(pair);
            pair.map_or_default(|pair| pair.items)
        };
        Ok(all.into_iter().map(pair).collect())
    }

    async fn of(&self, history: &[Value]) -> Done<Tuple<(Value, Option<String>)>> {
        let is_observed = |row: &Value| {
            field(row, "observed").is_some_and(is_true)
                && field(row, "role").is_some_and(|role| role == "user")
        };
        let mut rows = Vec::new();
        let mut others = Vec::new();
        for row in history.iter().filter(|row| is_of_person_or_agent(row)) {
            let mut content = field(row, "content").cloned().unwrap_or_default();
            let time = field(row, "timestamp").cloned().unwrap_or_default();
            if is_observed(row) {
                if content.is_string() {
                    let about = field(row, "display_metadata");
                    let media = "gateway.run:observed_media_text";
                    content = self.near.function(media, (&content, about)).await?;
                }
                if self.hears_others && is_true(&content) {
                    if let Some(text) = content.as_str().filter(|_| self.has_times) {
                        content = self.with_time(text, &time).await?.into();
                    }
                    others.push(strip(&str_of(&content)).to_owned());
                    continue;
                }
            }
            rows.push(Row {
                stored: row,
                content,
                time,
            });
        }
        let messages = self.messages(rows).await?;
        let messages = made("gateway.run:canonicalize_replay_history", &[messages]);
        let others = others.join("\n");
        let others = Some(strip(&others)).filter(|others| !others.is_empty());
        Ok(Tuple {
            items: (messages, others.map(str::to_owned)),
        })
    }

    async fn messages(&self, mut rows: Vec<Row<'_>>) -> Done<Vec<Dictionary>> {
        rows.retain(|row| {
            let role = field(row.stored, "role").unwrap_or(&Value::Null);
            is_of_tool(row.stored)
                || is_true(&row.content)
                || was_only_sent(role, &row.content, row.stored)
        });
        // The time in front hides an old note, so it goes away before the note is looked for.
        let of_person = |row: &Row<'_>| {
            !is_of_tool(row.stored) && field(row.stored, "role").is_some_and(|role| role == "user")
        };
        let texts = rows.iter().filter(|row| of_person(row));
        let texts = texts.filter_map(|row| row.content.as_str()).collect();
        let mut texts = self.without_times(texts).await?.into_iter();
        for row in rows.iter_mut().filter(|row| of_person(row)) {
            if row.content.is_string()
                && let Some((text, time)) = texts.next()
                && is_note(&text)
            {
                row.content = without_notes(&text).into();
                if !time.is_null() {
                    row.time = time;
                }
            }
        }
        rows.retain(|row| !of_person(row) || is_true(&row.content));
        let plain = rows.iter().filter(|row| !is_of_tool(row.stored));
        let plain: Vec<_> = plain.map(|row| row.stored).collect();
        let more = made("builtins:map", &(Object::name(MORE_FIELDS), plain));
        let more: Vec<Value> = self.near.function("builtins:list", [more]).await?;
        let mut more = more.into_iter();
        let mut messages = Vec::new();
        for row in &rows {
            if is_of_tool(row.stored) {
                let mut message = Dictionary::or_empty(Some(row.stored));
                message
                    .0
                    .retain(|(key, _)| key != "timestamp" && key != "observed");
                messages.push(message);
                continue;
            }
            let more = more.next().unwrap_or_default();
            messages.push(self.message(row, of_person(row), &more).await?);
        }
        Ok(messages)
    }

    async fn message(&self, row: &Row<'_>, is_person: bool, more: &Value) -> Done<Dictionary> {
        let role = field(row.stored, "role").unwrap_or(&Value::Null);
        let mut message = entry(role, &row.content, row.stored, is_person, more);
        // The agent sent a summary without a time, so it stays without one.
        let is_summary = "gateway.run:is_compaction_scaffolding";
        if let Some(text) = row.content.as_str()
            && self.has_times
            && is_person
            && !self.near.function::<bool>(is_summary, [row.stored]).await?
        {
            self.add_time(&mut message, text, &row.time).await?;
        }
        if field(row.stored, "mirror").is_some_and(is_true) {
            let from = field(row.stored, "mirror_source");
            let from = from.map_or_else(|| "another session".to_owned(), str_of);
            let text = str_of(&message.value("content"));
            message.put("content", format!("[Delivered from {from}] {text}"));
            message.take(SENT);
        }
        Ok(message)
    }

    /// Puts the time in front of the words of the person. The form that went to the model stays when it has the same
    /// time.
    async fn add_time(&self, message: &mut Dictionary, text: &str, time: &Value) -> Done<()> {
        let shown = self.with_time(text, time).await?;
        let sent = message.value(SENT);
        if let Some(sent) = sent
            .as_str()
            .filter(|sent| !sent.is_empty() && shown != text)
        {
            let stamp = shown.strip_suffix(text);
            let is_same = sent == shown
                || sent.starts_with(&format!("{shown}\n\n"))
                || stamp.is_some_and(|stamp| sent.contains(stamp));
            if !is_same {
                message.take(SENT);
                // Only this form says what is in a picture.
                if sent.contains("[The user sent an image") {
                    let mut plain = self.without_times(vec![sent]).await?;
                    let plain = plain.pop().unwrap_or_default().0;
                    message.put(SENT, self.with_time(&plain, time).await?);
                }
            }
        }
        message.put("content", shown);
        Ok(())
    }
}

/// Whether the message is a call of a tool or its result. These go to the agent as they are.
fn is_of_tool(row: &Value) -> bool {
    field(row, "tool_calls").is_some()
        || field(row, "tool_call_id").is_some()
        || field(row, "role").is_some_and(|role| role == "tool")
}

/// The words of others in the group come before the message for the agent.
fn with_context(message: Value, context: &str) -> Value {
    let before = format!("{OBSERVED}\n{context}\n\n{ADDRESSED}\n");
    let mut parts = match message {
        Value::String(text) => return format!("{before}{text}").into(),
        Value::Array(parts) => parts,
        message => return message,
    };
    let is_text = |part: &&mut Value| {
        is_dictionary(part) && field(part, "type").is_some_and(|kind| kind == "text")
    };
    if let Some(part) = parts.iter_mut().find(is_text) {
        let text = field(part, "text").map_or_default(str_of);
        let mut new = Dictionary::or_empty(Some(part));
        new.put("text", format!("{before}{text}"));
        *part = new.into();
    } else {
        let before = before.trim_end_matches(is_space);
        parts.insert(0, json!({"type": "text", "text": before}));
    }
    parts.into()
}

/// The values of a key in all rows, with one look at Python.
async fn column(rows: &Live<'_>, key: &str) -> Done<Vec<bool>> {
    let get = Object::name("builtins:dict.get");
    let key_of_each = made("itertools:repeat", &[key]);
    let all = made("builtins:map", &(get, rows, key_of_each));
    let all: Vec<Value> = rows.function("builtins:list", [all]).await?;
    Ok(all.iter().map(is_true).collect())
}

/// Whether the agent in the memory has more messages than the database, and one that the database does not have.
async fn is_newer(live: &Live<'_>, kept: &Live<'_>) -> Done<bool> {
    const ORPHAN: &str = "_projected_orphan";
    let count = |orphans: Vec<bool>| orphans.iter().filter(|is_orphan| !**is_orphan).count();
    if count(column(live, ORPHAN).await?) <= count(column(kept, ORPHAN).await?) {
        return Ok(false);
    }
    let stored = column(live, STORED).await?;
    let helps = Object::name("session_rules.turns:_is_ephemeral_scaffolding");
    let helps = made("builtins:map", &(helps, live));
    let helps: Vec<bool> = live.function("builtins:list", [helps]).await?;
    let mut rows = stored.into_iter().zip(helps);
    Ok(rows.any(|(is_stored, is_help)| !is_stored && !is_help))
}

/// The channel of Slack in the id of a chat, which can have a thread behind it.
fn channel(chat: &Value) -> String {
    let chat = or_nothing(chat);
    chat.split_once(':')
        .map_or(chat.as_str(), |(channel, _)| channel)
        .to_owned()
}

/// The channels of Slack that the gateway must not answer. The adapter of the bot has its own list.
async fn ignored(call: &Call) -> Done<Vec<String>> {
    const LIST: &str = "ignored_channels";
    let config = Live::argument(call, "config");
    let adapter = Live::optional(call, "adapter");
    let settings = if let Some(adapter) = &adapter {
        adapter.known_field("config.extra").await?
    } else {
        let all = config.child("platforms").await?;
        let slack = Object::name("gateway.config:Platform.SLACK");
        let of_slack = match all {
            Some(all) => all.make("get", [slack]).await?,
            None => None,
        };
        match of_slack {
            Some(of_slack) => of_slack.known_field("extra").await?,
            None => None,
        }
    };
    let settings: Option<Value> = settings;
    let list = settings.as_ref().and_then(|settings| field(settings, LIST));
    let list = if let Some(list) = list.filter(|list| !list.is_null()) {
        list.clone()
    } else {
        let read = "gateway.platforms._shared:platform_gate_env";
        let list: Value = config.function(read, ["SLACK_IGNORED_CHANNELS"]).await?;
        Some(list).filter(is_true).unwrap_or_default()
    };
    let set = "gateway.run:_csv_or_list_to_set";
    let set: Set<String> = config.function(set, [list]).await?;
    Ok(set.items)
}
