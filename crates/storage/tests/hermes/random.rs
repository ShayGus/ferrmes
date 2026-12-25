//! Random steps for chats and messages. A difference from Hermes becomes a scenario of `steps.json`, so that the usual test
//! has it without Hermes.

use std::iter;

use proptest::{
    collection::{btree_map, vec},
    num::f64::{ANY, NORMAL, ZERO},
    option,
    prelude::*,
    sample::select,
};

use super::{oracle::assert_same_as_in_hermes, *};

/// The chats of the steps. Most steps are about the first one, so that they have to do with each other.
const CHATS: [&str; 3] = ["s", "t", "u"];

/// Texts that some rule of Hermes looks for, and parts of them.
const WORDS: &[&str] = &[
    "",
    " ",
    "\u{1c}",
    "\u{3000}",
    "a",
    "é",
    "|",
    "a|b",
    " a ",
    "'",
    "\"",
    "\\",
    "\n",
    "\0",
    "\0json:",
    "\0json:[1",
    "[]",
    "{}",
    "null",
    "\"a\"",
    "1",
    "1_0",
    "1.",
    "1e999",
    "unknown",
    "local",
    "cli",
    "steer",
    "compression",
    "\"compaction\"",
    "[CONTEXT SUMMARY]:",
];

#[test]
#[ignore = "needs Hermes, see test-kit/README.md"]
fn random_steps_store_and_read_the_same_as_in_hermes() {
    // Without the first chat, most steps would only fail.
    let first = json!({"create": {"session_id": CHATS[0], "source": "cli"}});
    assert_same_as_in_hermes(
        vec(step(), 1..=8),
        |steps| {
            let steps: Vec<_> = iter::once(first.clone()).chain(steps).collect();
            json!({"name": "random", "steps": steps, "read": CHATS})
        },
        |scenario| answer(serde_json::from_value(scenario.clone()).unwrap()),
        |_| {}, // Nothing: the steps leave the open tasks out.
    );
}

fn step() -> impl Strategy<Value = Value> {
    let any_message = || {
        prop_oneof![usual_message(), message()].prop_filter("ferrmes-7th.2 is open", |message| {
            message["role"] != "user"
                || message["display_kind"] != "steer"
                || message.get("api_content").is_none()
        })
    };
    let batch = prop_oneof![vec(any_message(), 0..=5), vec(any_message(), 0..=2)];
    prop_oneof![
        2 => session().prop_map(|session| json!({"create": session})),
        2 => (chat(), any_message())
            .prop_map(|(chat, message)| json!({"append": {"chat": chat, "message": message}})),
        4 => (chat(), batch)
            .prop_map(|(chat, messages)| json!({"append_batch": {"chat": chat, "messages": messages}})),
        3 => change().prop_map(|statement| json!({"sql": statement})),
        1 => Just(json!({"reopen": null})),
    ]
}

fn chat() -> impl Strategy<Value = &'static str> {
    prop_oneof![4 => Just(CHATS[0]), 1 => select(&CHATS[1..])]
}

fn session() -> impl Strategy<Value = Value> {
    let source = prop_oneof![
        select(&["cli", "telegram", "unknown", "local"][..]).prop_map(str::to_owned),
        text().prop_filter("a source has a text", |text| !text.is_empty()),
    ];
    let texts = [
        "user_id",
        "session_key",
        "chat_id",
        "chat_type",
        "thread_id",
        "display_name",
        "model",
        "system_prompt",
        "cwd",
        "git_repo_root",
        "profile_name",
        "transport_profile",
    ];
    let mut fields = vec![
        needed("session_id", chat()),
        needed("source", source),
        optional("origin", given(object())),
        optional("model_config", given(object())),
    ];
    fields.extend(texts.map(|name| optional(name, text())));
    record(fields)
}

/// A message with each value that a caller can give.
fn message() -> impl Strategy<Value = Value> {
    let role = select(
        &[
            "user",
            "assistant",
            "assistant",
            "tool",
            "system",
            "strange",
            "",
        ][..],
    );
    let content = prop_oneof![
        4 => given(quoted_text()),
        4 => given(json()),
        1 => vec(any::<u8>(), 0..=4).prop_map(|bytes| shown_bytes(&bytes)),
    ];
    let time = prop_oneof![
        select(vec![0.0, 1.0, 2.0, 1e9, 1.7e9, 4_233_600_000.0]),
        NORMAL | ZERO
    ];
    let call = {
        let id = |name| option::of(quoted_id()).prop_map(member(name));
        let ids = (id("id"), id("call_id"), id("response_item_id"));
        let call = ids.prop_map(|(one, two, three)| object_of([one, two, three]));
        prop_oneof![call, json()]
    };
    let call_uids = prop_oneof![quoted_id(), list(quoted_id(), 2)];
    let named_id = quoted_id().prop_filter("no part of Hermes gives this", |id| id != "\"\"");
    let call_uids = vec((named_id, call_uids), 0..=2).prop_map(|uids| {
        object_of(
            uids.into_iter()
                .map(|(id, uid)| Some(format!("{id}:{uid}"))),
        )
    });
    let texts = [
        "tool_name",
        "effect_disposition",
        "finish_reason",
        "reasoning",
        "reasoning_content",
        "platform_message_id",
        "api_content",
        "display_kind",
    ];
    let mut fields = vec![
        needed("role", role),
        needed("content", content),
        optional("timestamp", time),
        optional("tool_calls", given(list(call, 3))),
        optional("tool_call_id", given(quoted_id())),
        optional("token_count", any::<i64>()),
        optional("reasoning_details", given(json())),
        optional("codex_reasoning_items", given(provider_items())),
        optional("codex_message_items", given(json())),
        optional("observed", any::<bool>()),
        optional("compressed_summary", any::<bool>()),
        optional("display_metadata", given(object())),
        optional("message_uid", given(quoted_id())),
        optional("data_use", given(list(quoted_text(), 2))),
        optional("absorbed_message_uids", given(list(quoted_id(), 3))),
        optional("tool_call_uids", given(call_uids)),
        optional("tool_call_uid", given(quoted_id())),
    ];
    fields.extend(texts.map(|name| optional(name, text())));
    record(fields)
}

/// A message as a real chat has it. There are few ids, so results find their calls, and checkpoints replace others.
fn usual_message() -> impl Strategy<Value = Value> {
    let id = || select(&["x", "y"][..]);
    let time = || select(vec![1.0, 2.0, 1e9]);
    let call = (id(), option::of(id())).prop_map(|(id, call_id)| match call_id {
        Some(call_id) => json!({"id": id, "call_id": call_id}),
        None => json!({"id": id}),
    });
    let checkpoint = select(&["", " ", "k"][..])
        .prop_map(|content| json!({"type": "compaction", "encrypted_content": content}));
    let of_role = prop_oneof![
        record(vec![needed("role", Just("user"))]),
        record(vec![
            needed("role", Just("assistant")),
            needed("tool_calls", vec(call, 0..=2)),
            optional("codex_reasoning_items", vec(checkpoint, 1..=2)),
        ]),
        record(vec![
            needed("role", Just("tool")),
            optional("tool_call_id", id()),
        ]),
    ];
    let of_all = record(vec![
        needed("content", select(&["", "a", "b"][..])),
        optional("timestamp", time()),
        optional("api_content", text()),
        optional("display_kind", text()),
        optional("message_uid", id()),
        optional("tool_name", text()),
        optional("token_count", 0..9_i64),
    ]);
    (of_role, of_all).prop_map(|(mut message, more)| {
        let fields = message.as_object_mut().unwrap();
        fields.extend(more.as_object().unwrap().clone());
        message
    })
}

/// A change by another program: a value of another type, damaged text, a chat that ended, or a chat that has a parent.
fn change() -> impl Strategy<Value = String> {
    let of_session = select(vec![
        "source",
        "created_source",
        "user_id",
        "session_key",
        "chat_id",
        "chat_type",
        "thread_id",
        "display_name",
        "origin_json",
        "model",
        "model_config",
        "system_prompt",
        "tool_names",
        "started_at",
        "ended_at",
        "end_reason",
        "message_count",
        "tool_call_count",
        "cwd",
        "git_repo_root",
        "profile_name",
        "transport_profile",
        "rewind_count",
        "title",
    ]);
    let of_message = select(vec![
        "role",
        "content",
        "tool_call_id",
        "tool_calls",
        "tool_name",
        "effect_disposition",
        // The identity can come from the time of the run, and nobody sees that without the old time.
        "display_identity = 'x', timestamp",
        "token_count",
        "finish_reason",
        "reasoning",
        "reasoning_content",
        "reasoning_details",
        "codex_reasoning_items",
        "codex_message_items",
        "platform_message_id",
        "observed",
        "_compressed_summary",
        "active",
        "api_content",
        "display_kind",
        "display_metadata",
        "display_identity",
        "message_uid",
        "absorbed_message_uids",
        "tool_call_uids",
        "tool_call_uid",
    ]);
    let source = select(&["NULL", "''", "'unknown'", "'local'", "'cli'", "'telegram'"][..]);
    // The values that a later write reads again.
    let of_write = select(vec![
        "source",
        "created_source",
        "origin_json",
        "model_config",
        "ended_at",
        "end_reason",
        "message_count",
        "tool_call_count",
    ]);
    let of_session = prop_oneof![of_session, of_write];
    prop_oneof![
        3 => (of_session, cell(), chat()).prop_map(|(column, cell, chat)| {
            format!("UPDATE OR IGNORE sessions SET {column} = {cell} WHERE id = '{chat}'")
        }),
        3 => (of_message, cell(), 1..=3).prop_map(|(column, cell, id)| {
            format!("UPDATE OR IGNORE messages SET {column} = {cell} WHERE id = {id}")
        }),
        1 => (chat(), source).prop_map(|(chat, source)| {
            format!(
                "UPDATE sessions SET ended_at = 1.0, end_reason = 'compression', created_source = {source} WHERE id = '{chat}'"
            )
        }),
        1 => (chat(), chat()).prop_map(|(child, parent)| {
            format!(
                "UPDATE sessions SET parent_session_id = (SELECT id FROM sessions WHERE id = '{parent}') WHERE id = '{child}'"
            )
        }),
        1 => (chat(), cell()).prop_map(|(chat, cell)| {
            format!("INSERT OR REPLACE INTO state_meta VALUES ('gateway.retired_session.v1.{chat}', {cell})")
        }),
        1 => cell().prop_map(|cell| format!("UPDATE OR IGNORE system_prompts SET prompt = {cell}")),
    ]
}

/// A value of each type for a cell, as SQL.
fn cell() -> impl Strategy<Value = String> {
    let blob = |bytes: &[u8]| format!("X'{}'", base16ct::lower::encode_string(bytes));
    let text_of = move |bytes: &[u8]| format!("CAST({} AS TEXT)", blob(bytes));
    let bytes = || vec(any::<u8>(), 0..=4);
    prop_oneof![
        Just("NULL".to_owned()),
        // SQL has no form for the smallest number.
        (-i64::MAX..=i64::MAX).prop_map(|number| number.to_string()),
        (-1..=2).prop_map(|number: i32| number.to_string()),
        (NORMAL | ZERO).prop_map(|number| format!("{number:?}")),
        select(&["1e999", "-1e999"][..]).prop_map(str::to_owned),
        bytes().prop_map(move |bytes| blob(&bytes)),
        bytes().prop_map(move |bytes| text_of(&bytes)),
        text().prop_map(move |text| text_of(text.as_bytes())),
        json().prop_map(move |json| text_of(json.as_bytes())),
        provider_items().prop_map(move |json| text_of(json.as_bytes())),
        (json(), any::<prop::sample::Index>()).prop_map(move |(json, end)| {
            // The start of a JSON text.
            text_of(&json.as_bytes()[..end.index(json.len())])
        }),
    ]
    .prop_filter(
        "a newer SQLite than that of Hermes keeps it in a column of whole numbers",
        |cell| !is_negative_zero(cell),
    )
}

/// SQLite makes a number of each text that looks like one, for example of `-0.` too.
fn is_negative_zero(cell: &str) -> bool {
    let digits = cell
        .strip_prefix("CAST(X'")
        .and_then(|rest| rest.strip_suffix("' AS TEXT)"));
    let text = match digits {
        Some(digits) => String::from_utf8(base16ct::lower::decode_vec(digits).unwrap()),
        None => Ok(cell.to_owned()),
    };
    text.is_ok_and(|text| {
        let number = text.trim().parse::<f64>();
        number.is_ok_and(|number| number == 0.0 && number.is_sign_negative())
    })
}

fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        select(WORDS).prop_map(str::to_owned),
        vec(select(WORDS), 0..=3).prop_map(|words| words.concat()),
        vec(any::<char>(), 0..=6).prop_map(String::from_iter),
    ]
}

/// A text as JSON, which can have halves of surrogate pairs.
fn quoted_text() -> impl Strategy<Value = String> {
    let units = prop_oneof![any::<u16>(), 0xD800..0xE000_u16];
    prop_oneof![
        3 => text().prop_map(|text| text.encode_utf16().collect()),
        1 => vec(units, 0..=4),
    ]
    .prop_map(|units| quote(&units))
}

fn quoted_id() -> impl Strategy<Value = String> {
    let id = select(&["x", "y", "x|y", " x ", "", "|"][..]);
    let id = id.prop_map(|id| quote(&id.encode_utf16().collect::<Vec<_>>()));
    prop_oneof![4 => id, 1 => quoted_text()]
}

fn quote(units: &[u16]) -> String {
    let units = units.iter().map(|unit| match u8::try_from(*unit) {
        Ok(byte) if byte.is_ascii_alphanumeric() => char::from(byte).to_string(),
        _ => format!("\\u{unit:04x}"),
    });
    format!("\"{}\"", units.collect::<String>())
}

/// The text of any JSON that Python writes, also with values that JSON does not know.
fn json() -> impl Strategy<Value = String> {
    let special = ["0.0", "-0.0", "1e16", "1E400", "9223372036854775808"];
    let scalar = prop_oneof![
        select(&["null", "true", "false", "NaN", "Infinity", "-Infinity"][..])
            .prop_map(str::to_owned),
        select(special.to_vec()).prop_map(str::to_owned),
        (-2..=2).prop_map(|number: i32| number.to_string()),
        any::<i128>().prop_map(|number| number.to_string()),
        ANY.prop_filter("JSON has other names for these", |number| number
            .is_finite())
            .prop_map(|number| format!("{number:?}")),
        quoted_text(),
    ];
    scalar.prop_recursive(3, 5, 3, |item| {
        prop_oneof![list(item.clone(), 3), members(item)]
    })
}

fn object() -> impl Strategy<Value = String> {
    members(json())
}

fn members(value: impl Strategy<Value = String>) -> impl Strategy<Value = String> {
    let known = [
        "id",
        "call_id",
        "response_item_id",
        "type",
        "text",
        "encrypted_content",
        "_reset_from",
        "_delegate_from",
    ];
    let known = select(known.to_vec()).prop_map(|name| format!("\"{name}\""));
    btree_map(prop_oneof![known, quoted_text()], value, 0..=3).prop_map(|members| {
        object_of(
            members
                .into_iter()
                .map(|(name, value)| Some(format!("{name}:{value}"))),
        )
    })
}

fn list(item: impl Strategy<Value = String>, most: usize) -> impl Strategy<Value = String> {
    vec(item, 0..=most).prop_map(|items| format!("[{}]", items.join(",")))
}

fn member(name: &'static str) -> impl Fn(Option<String>) -> Option<String> {
    move |value| value.map(|value| format!("\"{name}\":{value}"))
}

fn object_of(members: impl IntoIterator<Item = Option<String>>) -> String {
    let members: Vec<_> = members.into_iter().flatten().collect();
    format!("{{{}}}", members.join(","))
}

/// What the Responses API gives back about its thinking, and any other JSON.
fn provider_items() -> impl Strategy<Value = String> {
    let checkpoint = option::of(quoted_text())
        .prop_map(member("encrypted_content"))
        .prop_map(|content| object_of([Some("\"type\":\"compaction\"".to_owned()), content]));
    prop_oneof![list(prop_oneof![checkpoint, json()], 3), json()]
}

/// JSON in the form for a step.
fn given(json: impl Strategy<Value = String>) -> impl Strategy<Value = Value> {
    json.prop_map(|json| json!({"$json": json}))
}

type Field = BoxedStrategy<Option<(&'static str, Value)>>;

fn needed<T: Into<Value> + std::fmt::Debug>(
    name: &'static str,
    value: impl Strategy<Value = T> + 'static,
) -> Field {
    value
        .prop_map(move |value| Some((name, value.into())))
        .boxed()
}

fn optional<T: Into<Value> + std::fmt::Debug + 'static>(
    name: &'static str,
    value: impl Strategy<Value = T> + 'static,
) -> Field {
    option::of(value)
        .prop_map(move |value| Some((name, value?.into())))
        .boxed()
}

fn record(fields: Vec<Field>) -> impl Strategy<Value = Value> {
    fields.prop_map(|fields| {
        let fields = fields.into_iter().flatten();
        fields
            .map(|(name, value)| (name.to_owned(), value))
            .collect()
    })
}
