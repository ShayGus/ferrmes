//! What the lines of the connector mean: a message of a person, and a request of a chat app that the connector passes
//! on.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Map, Value, json};

use crate::gateway::{
    apps::kit::is_set,
    commands::step::{Step, except, is_a},
    python::{is_space, is_true, str_of, strip, words},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Dict, Object, Tuple},
    },
};

macro_rules! wire {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.ws_transport:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, "gateway.relay.ws_transport:logger");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "gateway.relay.ws_transport:_ws_dial_url",
        &[],
        |call, url: Option<String>| dial_url(&url.unwrap_or_default())
    ),
    plain!(
        "gateway.relay.ws_transport:_render_relay_context",
        &[],
        |call, context: Value| around(&context)
    ),
    wire!(
        "_normalize_slack_parent_command",
        |any, text: String| async {
            let kind = any.given("message_type");
            let mut parts = strip(&text).splitn(2, is_space);
            if parts.next() != Some("/hermes") {
                return Ok(Tuple {
                    items: (text, json!(kind)),
                });
            }
            let order = strip(parts.next().unwrap_or_default());
            let order = slack_command(any, order).await?;
            let kind = Object::name(if order.starts_with('/') {
                "gateway.platforms.event:MessageType.COMMAND"
            } else {
                "gateway.platforms.event:MessageType.TEXT"
            });
            Ok(Tuple {
                items: (order, json!(kind)),
            })
        }
    ),
    plain!(
        "gateway.relay.ws_transport:_per_url_from_wire",
        &[],
        |call, raw: Dict, key: String| of_each_file(&raw.0, &key)
    ),
    plain!(
        "gateway.relay.ws_transport:_media_types_from_wire",
        &[],
        |call, raw: Dict| types(&raw.0)
    ),
    wire!("_media_filenames_from_wire", |any, raw: Dict| async {
        file_names(any, &raw.0).await
    }),
    wire!("_event_from_wire", |any, raw: Dict| async {
        event(any, &raw.0).await
    }),
    wire!("_passthrough_from_wire", |any, raw: Dict| async {
        passed_on(any, &raw.0).await
    }),
    flow!("gateway.relay.ws_transport:_await_bounded", |call| async {
        let work = Live::argument(call, "aw");
        wait_a_little(&work).await
    }),
];

/// The address for the line: `https://name` becomes `wss://name/relay`.
pub(super) fn dial_url(url: &str) -> String {
    let url = strip(url);
    let url = if let Some(place) = url.strip_prefix("https://") {
        format!("wss://{place}")
    } else if let Some(place) = url.strip_prefix("http://") {
        format!("ws://{place}")
    } else {
        url.to_owned()
    };
    let url = url.trim_end_matches('/');
    if url.ends_with("/relay") {
        url.to_owned()
    } else {
        format!("{url}/relay")
    }
}

/// The last messages of the channel before this one, as one text.
fn around(context: &Value) -> Option<String> {
    let mut lines = Vec::new();
    for item in context.as_array()?.iter().filter_map(Value::as_object) {
        let Some(text) = item.get("text").filter(|text| is_true(text)) else {
            continue;
        };
        let source = item.get("source");
        let name = |key| source?.get(key).filter(|name| is_true(name));
        let text = str_of(text);
        lines.push(match name("user_name").or_else(|| name("user_id")) {
            Some(name) => format!("{}: {text}", str_of(name)),
            None => text,
        });
    }
    (!lines.is_empty()).then(|| format!("[Recent channel messages]\n{}", lines.join("\n")))
}

/// The command after `/hermes` in Slack: `/hermes compact now` is `/compress now`.
async fn slack_command(any: &Live<'_>, order: &str) -> Step<String> {
    let map = "hermes_cli.commands_platforms:slack_subcommand_map";
    let map: Map<String, Value> = any.function(map, ()).await?;
    let first = words(order).next().unwrap_or_default();
    let known = if first == "compact" {
        Some("/compress".to_owned())
    } else {
        map.get(first).filter(|_| !first.is_empty()).map(str_of)
    };
    Ok(match known {
        Some(known) => {
            let rest = strip(order.strip_prefix(first).unwrap_or_default());
            strip(&format!("{known} {rest}")).to_owned()
        }
        None if order.is_empty() => "/help".to_owned(),
        None => order.to_owned(),
    })
}

/// One field for each address in `media_urls`, found by the address. The two lists can have another order.
fn of_each_file(raw: &Map<String, Value>, key: &str) -> Vec<String> {
    let Some(urls) = raw.get("media_urls").and_then(Value::as_array) else {
        return Vec::new();
    };
    let files = raw.get("media").and_then(Value::as_array);
    let files = files.map_or_default(Vec::as_slice);
    let field = |url: &Value| {
        let url = url.as_str().filter(|url| !url.is_empty())?;
        let file = files
            .iter()
            .rev()
            .find(|file| file.is_object() && file.get("url").and_then(Value::as_str) == Some(url));
        file?.get(key)?.as_str().map(str::to_owned)
    };
    urls.iter()
        .map(|url| field(url).unwrap_or_default())
        .collect()
}

fn types(raw: &Map<String, Value>) -> Vec<String> {
    let types = of_each_file(raw, "mime");
    let missing = types.iter().filter(|kind| kind.is_empty()).count();
    let has_files = raw
        .get("media")
        .is_some_and(|media| media.is_array() && is_true(media));
    if missing > 0 && has_files {
        tracing::debug!(
            "relay inbound: {missing}/{} media_urls had no matching media[] mime",
            types.len()
        );
    }
    types
}

async fn file_names(any: &Live<'_>, raw: &Map<String, Value>) -> Step<Vec<String>> {
    let clean = any.other("gateway.relay.ws_transport:clean_attachment_filename");
    let mut names = of_each_file(raw, "filename");
    for name in names.iter_mut().filter(|name| !name.is_empty()) {
        *name = clean.call("", [&*name]).await?;
    }
    Ok(names)
}

/// A word of the connector as a part of an enumeration, or the usual one when Hermes does not know the word.
async fn known_word<'a>(any: &Live<'a>, class: &str, word: &Value, usual: &str) -> Step<Live<'a>> {
    match any.other(class).part_of("", [word]).await {
        Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => {
            Ok(any.other(&format!("{class}.{usual}")))
        }
        found => found,
    }
}

/// The message of a person, as the gateway knows it from its own chat apps.
pub(super) async fn event<'a>(any: &Live<'a>, raw: &Map<String, Value>) -> Step<Live<'a>> {
    let empty = Map::new();
    let from = raw
        .get("source")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let from_or = |key: &str, usual: &str| from.get(key).cloned().unwrap_or_else(|| json!(usual));
    let field = |key: &str| from.get(key).unwrap_or(&Value::Null);
    let app = "gateway.config:Platform";
    let app = known_word(any, app, &from_or("platform", "relay"), "RELAY").await?;
    let name = ["user_display_name", "user_name", "user_handle"].map(field);
    // Python gives the last one when all are empty.
    let name = name.iter().find(|name| is_true(name)).or(name.last());
    let mut named = json!({
        "platform": app, "chat_id": from_or("chat_id", ""), "chat_type": from_or("chat_type", "dm"),
        "user_name": name, "auto_thread_created": is_set(from, "auto_thread_created"),
        // The line to the connector has its own proof, so this comes from here and not from the message.
        "delivered_via_upstream_relay": true,
    });
    let same = [
        "chat_name",
        "user_id",
        "thread_id",
        "chat_topic",
        "user_id_alt",
        "chat_id_alt",
        "scope_id",
        "parent_chat_id",
        "message_id",
        "profile",
        "auto_thread_initial_name",
        "prospective_thread_id",
    ];
    for key in same {
        named[key] = field(key).clone();
    }
    let source = any.other("gateway.relay.ws_transport:SessionSource");
    let source = source.part_of_named("", (), named).await?;
    let kind = raw.get("message_type").cloned();
    let kind = kind.unwrap_or_else(|| json!("text"));
    let class = "gateway.platforms.event:MessageType";
    let mut kind = json!(known_word(any, class, &kind, "TEXT").await?);
    let mut text = raw.get("text").cloned().unwrap_or_else(|| json!(""));
    if field("platform") == "slack" {
        let order = any.other("gateway.relay.ws_transport:_normalize_slack_parent_command");
        let order: Tuple<(Value, Value)> = order.call("", (text, kind)).await?;
        (text, kind) = order.items;
    }
    let answered = raw.get("reply_to").and_then(Value::as_object);
    let answered = answered.unwrap_or(&empty);
    let known = |key: &str| raw.get(key).unwrap_or(&Value::Null);
    let files = Some(known("media_urls")).filter(|files| is_true(files));
    let choice = Some(known("prompt_response")).filter(|choice| choice.is_object());
    let own = |name: &str| any.other(&format!("gateway.relay.ws_transport:{name}"));
    let types: Vec<String> = own("_media_types_from_wire").call("", [raw]).await?;
    let titles: Vec<String> = own("_media_filenames_from_wire").call("", [raw]).await?;
    let named = json!({
        "text": text, "message_type": kind, "source": source, "message_id": known("message_id"),
        "reply_to_message_id": known("reply_to_message_id"), "reply_to_text": answered.get("text"),
        "reply_to_author_name": answered.get("author"), "reply_to_is_own_message": is_set(answered, "is_own"),
        "media_urls": files.unwrap_or(&json!([])), "media_types": types, "media_filenames": titles,
        "channel_context": around(known("context")), "prompt_response": choice,
    });
    own("MessageEvent").part_of_named("", (), named).await
}

/// A request of a chat app, for example a press of a button in Discord. The connector has checked who sent it.
pub(super) async fn passed_on<'a>(any: &Live<'a>, raw: &Map<String, Value>) -> Step<Live<'a>> {
    let word = |key: &str| raw.get(key).map_or_default(str_of);
    let body = raw.get("bodyB64").filter(|body| is_true(body));
    let body = match body.map(str_of) {
        Some(body) => {
            if let Ok(body) = STANDARD.decode(&body) {
                Bytes(body)
            } else {
                let read = any.function("base64:b64decode", [body]).await;
                except(read)?.unwrap_or(Bytes(Vec::new()))
            }
        }
        None => Bytes(Vec::new()),
    };
    let headers = raw.get("headers").and_then(Value::as_array);
    let headers = headers.into_iter().flatten().filter_map(|pair| {
        let [name, value] = pair.as_array()?.as_slice() else {
            return None;
        };
        Some(Tuple {
            items: (str_of(name), str_of(value)),
        })
    });
    let named = json!({
        "platform": word("platform"), "bot_id": word("botId"), "method": word("method"), "path": word("path"),
        "headers": headers.collect::<Vec<_>>(), "body": body, "profile": raw.get("profile"),
    });
    let class = any.other("gateway.relay.ws_transport:PassthroughForward");
    class.part_of_named("", (), named).await
}

/// Waits for the end of something, but not longer than the limit. No error of it matters.
pub(super) async fn wait_a_little(work: &Live<'_>) -> Step<()> {
    let limit = "gateway.relay.ws_transport:_TEARDOWN_AWAIT_TIMEOUT_S";
    let limit: f64 = work.other(limit).field("").await?;
    let wait = work.other("asyncio:wait_for");
    // Also a cancel ends here, as in Python.
    wait.call_named::<Value>("", [work], json!({"timeout": limit}))
        .await
        .ok();
    Ok(())
}
