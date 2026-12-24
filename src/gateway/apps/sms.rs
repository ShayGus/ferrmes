//! The chat app SMS, with the service Twilio. The web server, the sessions and the key stay in Python, and Rust decides
//! what the bot does with the messages.

use std::collections::HashMap;

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use crate::gateway::{
    access::app_text::{hidden_phone, plain_text},
    apps::{
        text::{length, text_of},
        things::{failed, result, start},
    },
    commands::{
        function,
        step::{Step, except, read},
    },
    pattern::{Pattern, group},
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Bytes, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    function!("plugins.platforms.sms.adapter:_twiml_response", |call| {
        let status: u16 = call.get("status")?;
        nothing_to_say(&Live::argument(&call, "status"), status).await
    }),
    function!("plugins.platforms.sms.adapter:SmsAdapter.send", |call| {
        let content: Value = call.get("content")?;
        send(&Live::argument(&call, "self"), &content).await
    }),
    function!(SEND_ONE, |call| {
        let part: Value = call.get("chunk")?;
        let me = Live::argument(&call, "self");
        async {
            let to = hidden_phone(&text_of(Some(&me.given("chat_id").field("").await?)));
            let error = match except(send_part(&me, &part, &to).await)? {
                Ok(sent) => return Ok(sent),
                Err(error) => error.text(),
            };
            tracing::error!("[sms] send error to {to}: {error}");
            Step::Ok(failed(&error))
        }
        .await
    })
    .in_step(),
    Rule::plain(
        "plugins.platforms.sms.adapter:SmsAdapter.get_chat_info",
        &[],
        |call| {
            let chat: Value = call.get("chat_id")?;
            Some(json!({"name": chat, "type": "dm"}).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.sms.adapter:SmsAdapter.format_message",
        &[],
        |call| Some(plain_text(&call.get::<String>("content")?, false).into()),
    ),
    function!(
        "plugins.platforms.sms.adapter:SmsAdapter._validate_twilio_signature",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let is_right = async |address: Value| {
                    let args = (address, me.given("post_params"), me.given("signature"));
                    me.call::<bool>("_check_signature", args).await
                };
                let address: Value = me.given("url").field("").await?;
                if is_right(address.clone()).await? {
                    return Ok(true);
                }
                let other: Value = me.call("_port_variant_url", [address]).await?;
                Step::Ok(!other.is_null() && is_right(other).await?)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.sms.adapter:SmsAdapter._port_variant_url",
        |call| { with_other_port(&Live::argument(&call, "url")).await }
    ),
    function!(
        "plugins.platforms.sms.adapter:SmsAdapter._handle_webhook",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let status = receive(&me).await?;
                me.function::<Value>(&format!("{HERE}_twiml_response"), [status])
                    .await
            }
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.sms.adapter:_strip_markdown_for_sms",
        &[],
        |call| Some(without_marks(&call.get::<String>("message")?).into()),
    ),
];

/// The module with the adapter. In a running gateway it has another name, see `rules/rules.py`.
const HERE: &str = "plugins.platforms.sms.adapter:";
/// Sends one part of a long text.
const SEND_ONE: &str = "plugins.platforms.sms.adapter:SmsAdapter.send.<locals>._send_one";
/// The most bytes in a call of Twilio. Its calls are small.
const MOST_BYTES: usize = 65_536;

/// The answer for Twilio without a text. The bot writes its answers as new messages.
async fn nothing_to_say(any: &Live<'_>, status: u16) -> Step<Value> {
    let named = json!({
        "text": r#"<?xml version="1.0" encoding="UTF-8"?><Response></Response>"#,
        "content_type": "application/xml", "status": status,
    });
    any.other(&format!("{HERE}web.Response"))
        .part_of_named("", (), named)
        .await
        .map(|answer| json!(answer))
}

async fn send(me: &Live<'_>, content: &Value) -> Step<Value> {
    // The key goes from Python to Python.
    let login = (me.given("self._account_sid"), me.given("self._auth_token"));
    let place = me
        .other(&format!("{HERE}_messages_endpoint"))
        .part_of("", login)
        .await?;
    let own = match me.child("_http_session").await? {
        Some(session) if session.is_true().await? => None,
        _ => {
            let trusts: Value = me.function(&format!("{HERE}gateway_trust_env"), ()).await?;
            let named = json!({"trust_env": trusts});
            let new = me.other(&format!("{HERE}_new_session"));
            Some(new.part_of_named("", (), named).await?)
        }
    };
    let work = async {
        let session = match &own {
            Some(own) => json!(own),
            None => json!(me.given("self._http_session")),
        };
        let known = json!({
            "self": me, "chat_id": me.given("chat_id"), "session": session, "url": place.item(0).await?,
            "headers": place.item(1).await?,
        });
        let send_one = me.callback(SEND_ONE, known, &["chunk"]).await?;
        let text: Value = me.call("format_message", [content]).await?;
        let most = me.given("self.MAX_MESSAGE_LENGTH");
        let parts: Vec<Value> = me.call("truncate_message", (text, most)).await?;
        me.other(&format!("{HERE}send_chunks"))
            .part_of("", (parts, send_one))
            .await
            .map(|sent| json!(sent))
    };
    let done = work.await;
    if let Some(own) = own {
        // The gateway has no session yet, so this one is only for this message.
        if me.child("_http_session").await?.is_none() {
            own.call::<IgnoredAny>("close", ()).await?;
        }
    }
    done
}

async fn send_part(me: &Live<'_>, part: &Value, to: &str) -> Step<Value> {
    let args = (me.given("self._from_number"), me.given("chat_id"), part);
    let form = me
        .other(&format!("{HERE}_twilio_form"))
        .part_of("", args)
        .await?;
    let named = json!({"data": form, "headers": me.given("headers")});
    let scope = me
        .given("session")
        .open("post", [me.given("url")], named)
        .await?;
    let work = async {
        let answer = scope.object()?;
        let body: Map<String, Value> = answer.call("json", ()).await?;
        let status: u16 = answer.field("status").await?;
        if status >= 400 {
            let problem = body
                .get("message")
                .map_or_else(|| str_of(&body.clone().into()), str_of);
            tracing::error!("[sms] send failed to {to}: {status} {problem}");
            return Ok(failed(&format!("Twilio {status}: {problem}")));
        }
        let id = body.get("sid").cloned().unwrap_or_else(|| "".into());
        Ok(result(json!({"success": true, "message_id": id})))
    };
    let done = work.await;
    scope.leave(done).await
}

/// The same address with the usual port in it, or without it. Twilio can sign each of the two.
async fn with_other_port(address: &Live<'_>) -> Step<Option<String>> {
    let parsed = address
        .other("urllib.parse:urlparse")
        .part_of("", [address])
        .await?;
    let parts: Tuple<(String, Option<String>, Option<u16>)> =
        read(&parsed, &["scheme", "hostname", "port"]).await?;
    let (kind, host, port) = parts.items;
    let usual = match kind.as_str() {
        "https" => 443,
        "http" => 80,
        _ => return Ok(None),
    };
    let place = match port {
        Some(port) if port == usual => host,
        Some(_) => return Ok(None),
        None => Some(format!("{}:{usual}", host.as_deref().unwrap_or("None"))),
    };
    let new = parsed
        .part_of_named("_replace", (), json!({"netloc": place}))
        .await?;
    new.call("geturl", ()).await.map(Some)
}

/// The form in a call of Twilio, or the number of the answer after a problem.
async fn form_in(request: &Live<'_>) -> Step<Result<HashMap<String, Vec<String>>, u16>> {
    let size: Option<usize> = request.field("content_length").await?;
    if size.is_some_and(|size| size > MOST_BYTES) {
        return Ok(Err(413));
    }
    let raw: Bytes = request.call("read", ()).await?;
    if raw.0.len() > MOST_BYTES {
        return Ok(Err(413));
    }
    let text = String::from_utf8(raw.0)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
    request
        .other("urllib.parse:parse_qs")
        .call_named("", [text], json!({"keep_blank_values": true}))
        .await
        .map(Ok)
}

/// Takes a message, and gives the number of the answer.
async fn receive(me: &Live<'_>) -> Step<u16> {
    let request = me.given("request");
    let form = match except(form_in(&request).await)? {
        Ok(Ok(form)) => form,
        Ok(Err(status)) => return Ok(status),
        Err(error) => {
            tracing::error!("[sms] webhook parse error: {}", error.text());
            return Ok(400);
        }
    };
    let address: Value = me.field("_webhook_url").await?;
    if address.as_str().is_some_and(|address| !address.is_empty()) {
        let signature: String = request
            .call("headers.get", ("X-Twilio-Signature", ""))
            .await?;
        let first: Map<String, Value> = form
            .iter()
            .filter_map(|(key, values)| Some((key.clone(), values.first()?.as_str().into())))
            .collect();
        let problem = if signature.is_empty() {
            "missing X-Twilio-Signature header"
        } else if me
            .call("_validate_twilio_signature", (address, first, signature))
            .await?
        {
            ""
        } else {
            "invalid Twilio signature"
        };
        if !problem.is_empty() {
            tracing::warn!("[sms] Rejected: {problem}");
            return Ok(403);
        }
    }
    let part = |key: &str| {
        let value = form.get(key).and_then(|values| values.first());
        value.map_or("", |value| strip(value))
    };
    let (from, to, text, id) = (part("From"), part("To"), part("Body"), part("MessageSid"));
    if from.is_empty() || text.is_empty() {
        return Ok(200);
    }
    let shown = hidden_phone(from);
    if me.field::<String>("_from_number").await? == from {
        tracing::debug!("[sms] ignoring echo from own number {shown}");
        return Ok(200);
    }
    // The signature has no time in it, so only the number of the message finds a copy.
    if me.call("_seen_message_sids.is_duplicate", [id]).await? {
        tracing::info!("[sms] ignoring repeat MessageSid {id}");
        return Ok(200);
    }
    tracing::info!(
        "[sms] inbound from {shown} -> {} ({} chars)",
        hidden_phone(to),
        length(text)
    );
    let named = json!({
        "chat_id": from, "chat_name": from, "chat_type": "dm", "user_id": from, "user_name": from, "message_id": id,
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let named = json!({
        "text": text, "message_type": me.other(&format!("{HERE}MessageType.TEXT")), "source": source,
        "raw_message": form, "message_id": id,
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    // Twilio wants a fast answer.
    start(me, HERE, "handle_message", [event]).await?;
    Ok(200)
}

/// The text without the marks of Markdown. The gateway uses it when it sends without a running app.
fn without_marks(text: &str) -> String {
    static MARKS: [Pattern; 9] = [
        Pattern::new(r"\*\*(.+?)\*\*", "s"),
        Pattern::new(r"\*(.+?)\*", "s"),
        Pattern::new("__(.+?)__", "s"),
        Pattern::new("_(.+?)_", "s"),
        Pattern::new(r"```[a-z]*\n?", ""),
        Pattern::new("`(.+?)`", ""),
        Pattern::new(r"^#{1,6}\s+", "m"),
        Pattern::new(r"\[([^\]]+)\]\([^\)]+\)", ""),
        Pattern::new(r"\n{3,}", ""),
    ];
    let mut text = text.to_owned();
    for (index, mark) in MARKS.iter().enumerate() {
        text = mark.replace(&text, |found| {
            if index == MARKS.len() - 1 {
                "\n\n".to_owned()
            } else {
                group(found, 1).unwrap_or_default().to_owned()
            }
        });
    }
    strip(&text).to_owned()
}
