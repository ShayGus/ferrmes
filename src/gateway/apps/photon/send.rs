//! What the bot writes in iMessage.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE,
    content::{for_the_app, has_marks, key_of, only_a_link},
};
use crate::gateway::{
    access::app_text::plain_text,
    apps::{
        text::length,
        things::{failed, result},
    },
    commands::{
        function,
        step::{Step, except, is_a, new},
    },
    python::{NoValue, first_letters, is_true, parse, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{AnyText, Object, Plain, members},
    },
};

macro_rules! bot {
    ($name:literal, |$call:ident, $me:ident| $work:expr) => {
        function!(
            concat!("plugins.platforms.photon.adapter:PhotonAdapter.", $name),
            |$call| {
                let $me = Live::argument(&$call, "self");
                $work
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.photon.adapter:_sidecar_error_from_response",
        &[],
        |call| {
            let (text, data): (String, Option<Plain>) = (call.get("text")?, call.get("data")?);
            let data = match data {
                Some(Plain(data)) => data,
                None => match parse(&text) {
                    Ok(data) => data,
                    Err(NoValue::Broken) => Value::Null,
                    Err(NoValue::OnlyPython) => return None,
                },
            };
            Some(problem_in(&call.get("path")?, &call.get("status_code")?, &text, &data).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.photon.adapter:_attachment_body",
        &[],
        |call| {
            let kind: Value = call.get("kind")?;
            let kind = if kind == "voice" {
                "voice"
            } else {
                "attachment"
            };
            let mut body = json!({
                "spaceId": call.get::<Value>("space_id")?, "path": call.get::<Value>("safe_path")?, "kind": kind,
            });
            for (name, given) in [
                ("name", "name"),
                ("mimeType", "mime_type"),
                ("caption", "caption"),
            ] {
                let value: Value = call.get(given)?;
                if is_true(&value) {
                    body[name] = value;
                }
            }
            Some(body.into())
        },
    ),
    function!(
        "plugins.platforms.photon.adapter:_record_sent_text_async",
        |call| {
            let chat: Option<String> = call.get("chat_id")?;
            let (id, text): (Value, Value) = (call.get("message_id")?, call.get("text")?);
            remember(&Live::name(&call, HERE), chat.as_deref(), &id, &text).await
        }
    ),
    function!(
        "plugins.platforms.photon.adapter:_lookup_sent_text",
        |call| {
            let chat: Option<String> = call.get("chat_id")?;
            let any = Live::argument(&call, "message_id");
            async {
                let args = (key(chat.as_deref()), &any);
                let known = any
                    .function::<Value>("gateway.rich_sent_store:lookup", args)
                    .await;
                Step::Ok(except(known)?.unwrap_or_else(|error| {
                    tracing::debug!("[photon] sent-text index lookup failed: {}", error.text());
                    Value::Null
                }))
            }
            .await
        }
    ),
    bot!("send", |_call, me| {
        async {
            let text: Value = me.call("format_message", [me.given("content")]).await?;
            me.call::<Value>("_sidecar_send", (me.given("chat_id"), text))
                .await
        }
        .await
    }),
    bot!("send_clarify", |_call, me| ask(&me).await),
    bot!("send_image", |_call, me| {
        async {
            let load = "gateway.platforms.base:cache_image_from_url";
            let path = me.function::<Value>(load, [me.given("image_url")]).await;
            let named = json!({"caption": me.given("caption")});
            if let Ok(path) = except(path)? {
                let args = (me.given("chat_id"), path);
                return me.call_named("_sidecar_send_attachment", args, named).await;
            }
            let args = ["chat_id", "image_url", "caption", "reply_to"].map(|name| me.given(name));
            base(&me, "send_image", &args).await
        }
        .await
    }),
    bot!("send_image_file", |_call, me| {
        pass_on(&me, "image_path", json!({})).await
    }),
    bot!("send_voice", |_call, me| {
        pass_on(&me, "audio_path", json!({"kind": "voice"})).await
    }),
    bot!("send_video", |_call, me| {
        pass_on(&me, "video_path", json!({})).await
    }),
    bot!("send_document", |_call, me| {
        pass_on(&me, "file_path", json!({"name": me.given("file_name")})).await
    }),
    Rule::plain(
        "plugins.platforms.photon.adapter:PhotonAdapter.get_chat_info",
        &[],
        |call| {
            let chat: Value = call.get("chat_id")?;
            Some(json!({"name": chat, "type": "dm", "id": chat}).into())
        },
    ),
    bot!("format_message", |call, me| {
        let text: String = call.get("content")?;
        async {
            Step::Ok(if has_marks(&me).await? {
                text
            } else {
                plain_text(&text, true)
            })
        }
        .await
    }),
    function!(
        "plugins.platforms.photon.adapter:PhotonAdapter._is_retryable_error",
        |call| {
            let error: Option<String> = call.get("error")?;
            let any = Live::argument(&call, "error");
            async {
                let usual = format!("{HERE}BasePlatformAdapter._is_retryable_error");
                Step::Ok(
                    any.function::<bool>(&usual, [&any]).await?
                        || can_pass(&error.unwrap_or_default().to_lowercase()),
                )
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.photon.adapter:PhotonAdapter._is_permanent_sidecar_failure",
        |call| { is_final(&Live::argument(&call, "result")).await }
    ),
    bot!("_send_retry_is_final", |_call, me| {
        me.call::<bool>("_is_permanent_sidecar_failure", [me.given("result")])
            .await
    }),
    bot!("_send_plain_fallback", |_call, me| {
        async {
            let text: String = me.call("format_message", [me.given("content")]).await?;
            let most: usize = me.field("MAX_MESSAGE_LENGTH").await?;
            let args = (me.given("chat_id"), first_letters(&text, most));
            let named = json!({"richlink": false, "markdown": false});
            me.call_named::<Value>("_sidecar_send", args, named).await
        }
        .await
    }),
    bot!("_post_send", |call, me| {
        let body: Map<String, Value> = call.get("body")?;
        let (all, text): (Value, Value) = (call.get("structured")?, call.get("sent_text")?);
        post(&me, &body, is_true(&all), &text).await
    }),
    bot!("_sidecar_send", |call, me| {
        let text: String = call.get("text")?;
        let (link, marks): (Value, Value) = (call.get("richlink")?, call.get("markdown")?);
        write(&me, text, is_true(&link), is_true(&marks)).await
    }),
    bot!("_sidecar_send_poll", |call, me| {
        let title: Option<String> = call.get("title")?;
        let options: Value = call.get("options")?;
        poll(&me, strip(&title.unwrap_or_default()), &options).await
    }),
    bot!("_sidecar_send_attachment", |call, me| {
        let AnyText(path) = call.get("path")?;
        let (name, caption): (Value, Value) = (call.get("name")?, call.get("caption")?);
        let (kind, mime): (String, Value) = (call.get("kind")?, call.get("mime_type")?);
        send_file(
            &me,
            &path,
            File {
                name,
                caption,
                kind,
                mime,
            },
        )
        .await
    }),
];

/// The name under which the bot remembers what it wrote.
fn key(chat: Option<&str>) -> Option<&str> {
    chat.filter(|chat| !chat.is_empty()).map(key_of)
}

/// The error of the program of Photon.
fn problem_in(path: &Value, status: &Value, text: &str, data: &Value) -> Value {
    let read = |name: &str| data.get(name).filter(|value| is_true(value)).map(str_of);
    let start = Some(first_letters(text, 200)).filter(|text| !text.is_empty());
    let problem = read("error").or_else(|| start.map(str::to_owned));
    let class = read("error_class").unwrap_or_else(|| "sidecar_error".to_owned());
    let is_refused = class == "target_not_allowed";
    let problem = if is_refused {
        // A person can do something with this text, unlike with the one of the server.
        json!(Object::name(&format!("{HERE}_TARGET_NOT_ALLOWED_MESSAGE")))
    } else {
        problem.unwrap_or_else(|| "sidecar error".to_owned()).into()
    };
    let can_pass = !is_refused && data.get("retryable").is_some_and(is_true);
    let named = json!({
        "path": path, "status_code": status, "error": problem, "error_class": class, "retryable": can_pass,
    });
    new(&format!("{HERE}PhotonSidecarError"), (), named)
}

/// Remembers a text of the bot. An answer to it later has only its number.
async fn remember(any: &Live<'_>, chat: Option<&str>, id: &Value, text: &Value) -> Step<()> {
    let args = (key(chat), id, text);
    let save = "gateway.rich_sent_store:record_async";
    if let Err(error) = except(any.function::<IgnoredAny>(save, args).await)? {
        tracing::debug!("[photon] sent-text index record failed: {}", error.text());
    }
    Ok(())
}

/// The way of all chat apps to send something.
async fn base(me: &Live<'_>, method: &str, args: &[Live<'_>]) -> Step<Value> {
    let method = format!("{HERE}BasePlatformAdapter.{method}");
    let mut all = vec![json!(me)];
    all.extend(args.iter().map(|arg| json!(arg)));
    me.function(&method, all).await
}

/// Gives a file to the common step for all files.
async fn pass_on(me: &Live<'_>, path: &str, mut more: Value) -> Step<Value> {
    more["caption"] = json!(me.given("caption"));
    let args = (me.given("chat_id"), me.given(path));
    me.call_named("_sidecar_send_attachment", args, more).await
}

/// Asks the person. Several answers become a poll, and a vote comes back as a text.
async fn ask(me: &Live<'_>) -> Step<Value> {
    let names = [
        "chat_id",
        "question",
        "choices",
        "clarify_id",
        "session_key",
        "metadata",
    ];
    let args = names.map(|name| me.given(name));
    let choices = me.given_or_none("choices");
    let choices = match choices {
        Some(choices) if choices.is_true().await? => choices,
        _ => return base(me, "send_clarify", &args).await,
    };
    let wait = "approval.clarify_gateway:mark_awaiting_text";
    me.function::<IgnoredAny>(wait, [me.given("clarify_id")])
        .await?;
    let choices = new("builtins:list", [choices], json!({}));
    let args_of_poll = (me.given("chat_id"), me.given("question"), choices);
    let sent = me.part_of("_sidecar_send_poll", args_of_poll).await?;
    if sent.field("success").await? {
        return Ok(json!(sent));
    }
    let problem: Value = sent.field("error").await?;
    tracing::warn!(
        "[photon] poll clarify failed ({}); falling back to text list",
        str_of(&problem)
    );
    base(me, "send_clarify", &args).await
}

/// Whether a later try can help, from the text of the error in small letters.
fn can_pass(error: &str) -> bool {
    const PASSING: [&str; 7] = [
        "internal sidecar error",
        "upstream connect error",
        "upstream unavailable",
        "connection dropped",
        "reset reason: overflow",
        "upstream_overflow",
        "upstream_unavailable",
    ];
    !["retryable=false", "auth_or_config"]
        .iter()
        .any(|word| error.contains(word))
        && PASSING.iter().any(|word| error.contains(word))
}

/// Whether no other try can help, so that the person does not get the same twice.
async fn is_final(result: &Live<'_>) -> Step<bool> {
    let raw: Value = result.field("raw_response").await?;
    let class = raw.get("error_class").and_then(Value::as_str);
    Ok(raw.get("retryable") == Some(&Value::Bool(false))
        && matches!(class, Some("auth_or_config" | "target_not_allowed")))
}

/// Gives a message to the program of Photon.
async fn post(
    me: &Live<'_>,
    body: &Map<String, Value>,
    has_all: bool,
    text: &Value,
) -> Step<Value> {
    let sent = me
        .call::<Map<String, Value>>("_sidecar_call", (me.given("path"), me.given("body")))
        .await;
    let sent = match except(sent)? {
        Ok(sent) => sent,
        Err(error) => return after(me, &error, has_all).await,
    };
    let id = sent.get("messageId").unwrap_or(&Value::Null);
    me.call::<Value>("_record_sent_message", [id]).await?;
    if is_true(text) {
        let chat = body.get("spaceId").and_then(Value::as_str);
        remember(me, chat, id, text).await?;
    }
    Ok(result(json!({"success": true, "message_id": id})))
}

async fn after(me: &Live<'_>, error: &HermesError, has_all: bool) -> Step<Value> {
    if !has_all || !is_a(me, error, &[&format!("{HERE}PhotonSidecarError")]).await? {
        return Ok(failed(&error.text()));
    }
    let can_pass = error.field("retryable");
    Ok(result(json!({
        "success": false, "error": error.text(), "retryable": can_pass,
        "raw_response": {"error_class": error.field("error_class"), "retryable": can_pass},
    })))
}

async fn write(
    me: &Live<'_>,
    text: String,
    may_be_link: bool,
    mut may_have_marks: bool,
) -> Step<Value> {
    let chat = me.given("space_id");
    if may_be_link && let Some(address) = only_a_link(me, &text).await? {
        let body = json!({"spaceId": chat, "url": address});
        let sent = me
            .part_of_named(
                "_post_send",
                ("/send-richlink", body),
                json!({"sent_text": text}),
            )
            .await?;
        if sent.field("success").await? {
            return Ok(json!(sent));
        }
        let problem: Value = sent.field("error").await?;
        tracing::warn!(
            "[photon] rich-link send failed, falling back to plain text: {}",
            str_of(&problem)
        );
        may_have_marks = false;
    }
    let may_have_marks = may_have_marks && has_marks(me).await?;
    let shown = for_the_app(&text, may_have_marks);
    let most: usize = me.field("MAX_MESSAGE_LENGTH").await?;
    let size = length(&shown);
    if size > most {
        tracing::warn!("[photon] truncating outbound from {size} to {most} chars");
    }
    let mut body = json!({"spaceId": chat, "text": first_letters(&shown, most)});
    if may_have_marks {
        // An older program does not know this field, so it is only there when it says something.
        body["format"] = "markdown".into();
    }
    let named = json!({"structured": true, "sent_text": text});
    me.call_named("_post_send", ("/send", body), named).await
}

async fn poll(me: &Live<'_>, title: &str, options: &Value) -> Step<Value> {
    let options = members(options).map_or(&[][..], Vec::as_slice).iter();
    let options = options.map(|option| strip(&str_of(option)).to_owned());
    let options: Vec<_> = options.filter(|option| !option.is_empty()).collect();
    if title.is_empty() {
        return Ok(failed("poll title is required"));
    }
    if options.len() < 2 {
        return Ok(failed("poll needs at least two options"));
    }
    let most: usize = me.field("MAX_MESSAGE_LENGTH").await?;
    let title = first_letters(title, most);
    let body = json!({"spaceId": me.given("space_id"), "title": title, "options": options});
    me.call_named(
        "_post_send",
        ("/send-poll", body),
        json!({"sent_text": title}),
    )
    .await
}

struct File {
    name: Value,
    caption: Value,
    kind: String,
    mime: Value,
}

async fn send_file(me: &Live<'_>, path: &str, file: File) -> Step<Value> {
    // The gateway checked its own copies of files before.
    let known = me.part_of("staged_media_paths.get", ()).await?;
    let safe: Option<String> = if known.call("__contains__", [path]).await? {
        Some(path.to_owned())
    } else {
        me.call("validate_media_delivery_path", [path]).await?
    };
    let Some(safe) = safe.filter(|safe| !safe.is_empty()) else {
        return Ok(failed(&format!(
            "unsafe or missing attachment path: {path}"
        )));
    };
    let mime = if is_true(&file.mime) {
        file.mime
    } else {
        me.function(&format!("{HERE}_guess_mime"), [&safe]).await?
    };
    let named = json!({
        "kind": file.kind, "name": file.name, "mime_type": mime, "caption": file.caption,
    });
    let body: Value = me
        .other(&format!("{HERE}_attachment_body"))
        .call_named("", (me.given("space_id"), &safe), named)
        .await?;
    let label = if is_true(&file.caption) {
        file.caption
    } else {
        let name = if is_true(&file.name) {
            str_of(&file.name)
        } else {
            safe.rsplit('/').next().unwrap_or_default().to_owned()
        };
        format!("[{}: {name}]", file.kind).into()
    };
    let named = json!({"structured": true, "sent_text": label});
    me.call_named("_post_send", ("/send-attachment", body), named)
        .await
}
