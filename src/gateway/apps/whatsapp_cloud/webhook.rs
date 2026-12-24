//! The requests that Meta sends to the gateway: the check of the address, and the messages of people.

use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Map, Value, json};
use sha2::Sha256;
use subtle::ConstantTimeEq;

use super::MODULE;
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    apps::kit::{is_set, text_of, word_of},
    commands::step::{Step, except, log_error},
    python::{NoValue, parse, repr, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Bytes, Dict, Object, Plain, Truth, is_true},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.whatsapp_cloud.adapter:_read_limited_request_body",
        |call, max_bytes: usize| async {
            let Some(body) = read(&Live::argument(call, "request"), max_bytes).await? else {
                return Err(HermesError::new("builtins:ValueError", "payload too large"));
            };
            Ok(body)
        }
    ),
    app!("_handle_health", |bot| async {
        let field = async |name: &str| bot.field::<Value>(name).await;
        let program = bot.other("plugins.platforms.whatsapp_cloud.adapter:_FFMPEG_PATH");
        let state = json!({
            "status": "ok", "platform": field("platform.value").await?,
            "phone_number_id": field("_phone_number_id").await?, "webhook_path": field("_webhook_path").await?,
            "verify_token_configured": is_true(&field("_verify_token").await?),
            "app_secret_configured": is_true(&field("_app_secret").await?),
            "ffmpeg_present": !program.field::<Value>("").await?.is_null(),
            "accepted": field("_accepted_count").await?, "duplicates": field("_duplicate_count").await?,
            "rejected_signature": field("_rejected_signature_count").await?,
        });
        let new = "plugins.platforms.whatsapp_cloud.adapter:web.json_response";
        Ok(json!({(NEW.as_str()): new, "args": [state], "named": {}}))
    }),
    app!("_handle_verify", |bot| check_address(bot)),
    app!("_handle_webhook", |bot| take(bot)),
    plain!(
        "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._verify_signature",
        &["_app_secret"],
        |call, raw_body: Bytes, header: String| {
            is_from_meta(
                &call
                    .need::<Option<String>>("_app_secret")?
                    .unwrap_or_default(),
                &raw_body.0,
                &header,
            )
        }
    ),
    app!("_dedup_wamid", |bot, wamid: String| is_new(bot, wamid)),
    app!("_dispatch_payload", |bot, payload: Plain| async {
        let Value::Object(payload) = payload.0 else {
            return Err(HermesError::new(
                "builtins:AttributeError",
                "the payload is no dictionary",
            ));
        };
        share_out(bot, &payload).await
    }),
    app!("_ingest_message", |bot, raw_message: Dict| async {
        let id = word_of(&raw_message.0, "id");
        if !bot.call::<Truth>("_dedup_wamid", [&id]).await?.0 {
            tracing::debug!("[whatsapp_cloud] duplicate wamid {id}, skipping");
            return Ok(());
        }
        // Meta sends a group of messages again after an error, and then each of them is an old one.
        let args = ["raw_message", "contacts_by_waid", "metadata"].map(Object::argument);
        let event = match except(bot.make("_build_message_event_from_cloud", args).await)? {
            Ok(Some(event)) => event,
            Ok(None) => return Ok(()),
            Err(error) => {
                let line = format!("[whatsapp_cloud] failed to build event for wamid {id}");
                return log_error(bot, MODULE, "error", &line, &error).await;
            }
        };
        count(bot, "_accepted_count").await?;
        match except(bot.call::<Value>("handle_message", [event]).await)? {
            Ok(_) => Ok(()),
            Err(error) => {
                let line = format!("[whatsapp_cloud] handle_message raised for wamid {id}");
                log_error(bot, MODULE, "error", &line, &error).await
            }
        }
    }),
];

/// The most bytes of one request. Meta sends at most 3 MB.
const MOST_BYTES: usize = 3 * 1024 * 1024;
/// The gateway knows the numbers of so many messages. Meta sends one again within minutes.
const MOST_KNOWN: usize = 5000;

async fn count(bot: &Live<'_>, field: &str) -> Step<()> {
    let number: u64 = bot.field(field).await?;
    bot.set(field, number + 1).await
}

/// The body of a request, or `None` when it has more than `most` bytes.
async fn read(request: &Live<'_>, most: usize) -> Step<Option<Bytes>> {
    let body = match request.make("content.readexactly", [most + 1]).await {
        Err(error) if error.class_name() == "IncompleteReadError" => {
            let body: Result<Bytes, _> = serde_json::from_value(error.field("partial").clone());
            body.map_err(|_| for_python())?
        }
        Err(error) => return Err(error),
        Ok(None) => return Ok(None),
        Ok(Some(body)) if body.length().await? > most => return Ok(None),
        Ok(Some(body)) => body.field("").await?,
    };
    Ok(Some(body).filter(|body| body.0.len() <= most))
}

fn response(status: u16, text: Option<&str>) -> Value {
    let mut named = json!({"status": status});
    if let Some(text) = text {
        named["text"] = json!(text);
    }
    let new = "plugins.platforms.whatsapp_cloud.adapter:web.Response";
    json!({(NEW.as_str()): new, "args": [], "named": named})
}

/// Meta asks one time whether this address wants its messages. It must know the word that the person chose.
async fn check_address(bot: &Live<'_>) -> Step<Value> {
    let own: Value = bot.field("_verify_token").await?;
    if !is_true(&own) {
        return Ok(response(503, Some("verify_token not configured")));
    }
    let request = bot.given("request");
    let ask = async |name: &str| request.call::<Value>("query.get", (name, "")).await;
    if ask("hub.mode").await? != "subscribe" {
        return Ok(response(400, Some("bad mode")));
    }
    let same = "plugins.platforms.whatsapp_cloud.adapter:secrets_match";
    let given = ask("hub.verify_token").await?;
    if !bot.function::<Truth>(same, (given, own)).await?.0 {
        return Ok(response(403, Some("verify_token mismatch")));
    }
    let question = ask("hub.challenge").await?;
    if !is_true(&question) {
        return Ok(response(400, Some("missing challenge")));
    }
    let new = "plugins.platforms.whatsapp_cloud.adapter:web.Response";
    let named = json!({"text": question, "content_type": "text/plain"});
    Ok(json!({(NEW.as_str()): new, "args": [], "named": named}))
}

/// Whether the request has the sign of Meta. Only Meta and this gateway know the secret.
fn is_from_meta(secret: &str, body: &[u8], header: &str) -> bool {
    let Some(sign) = header.strip_prefix("sha256=") else {
        return false;
    };
    let sign = strip(sign).to_lowercase();
    if secret.is_empty() || sign.is_empty() {
        return false;
    }
    let Ok(mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    let own = base16ct::lower::encode_string(&mac.chain_update(body).finalize().into_bytes());
    own.as_bytes().ct_eq(sign.as_bytes()).into()
}

/// Takes a request with messages. After its check the answer is always good, because Meta sends all of it again for
/// some days after another answer.
async fn take(bot: &Live<'_>) -> Step<Value> {
    let request = bot.given("request");
    let body = match except(read(&request, MOST_BYTES).await)? {
        Ok(Some(body)) => body.0,
        Ok(None) => return Ok(response(413, None)),
        Err(error) if error.is("builtins:ValueError") => return Ok(response(413, None)),
        Err(_) => return Ok(response(400, None)),
    };
    let secret: Option<String> = bot.field("_app_secret").await?;
    let secret = secret.unwrap_or_default();
    if secret.is_empty() {
        tracing::error!(
            "[whatsapp_cloud] webhook POST refused: app_secret unset. Set WHATSAPP_CLOUD_APP_SECRET to enable inbound \
             delivery."
        );
        return Ok(response(503, Some("app_secret not configured")));
    }
    let name = "X-Hub-Signature-256";
    let sign: Value = request.call("headers.get", (name, "")).await?;
    if !sign
        .as_str()
        .is_some_and(|sign| is_from_meta(&secret, &body, sign))
    {
        count(bot, "_rejected_signature_count").await?;
        tracing::warn!(
            "[whatsapp_cloud] rejected webhook: invalid {name} (header={}, body_len={})",
            repr(&sign),
            body.len()
        );
        return Ok(response(401, None));
    }
    let content = String::from_utf8(body.clone()).map_err(|_| NoValue::OnlyPython);
    let content = if let Ok(content) = content.and_then(|content| parse(&content)) {
        json!(Plain(content))
    } else {
        let Ok(content) = except(python_parse(bot, body).await)? else {
            tracing::warn!("[whatsapp_cloud] webhook body is not valid JSON");
            return Ok(response(400, None));
        };
        content
    };
    if !content.is_object() {
        return Ok(response(400, None));
    }
    bot.call::<Value>("_dispatch_payload", [content]).await?;
    Ok(response(200, None))
}

/// Python can read more texts, such as one with half of an emoji. Its value stays in Python.
async fn python_parse(bot: &Live<'_>, body: Vec<u8>) -> Step<Value> {
    let load = bot.other("plugins.platforms.whatsapp_cloud.adapter:json.loads");
    let content = load.make("", [Bytes(body)]).await?;
    let dict = bot.other("builtins:dict");
    let is_dict = bot
        .function::<bool>("builtins:isinstance", (&content, dict))
        .await?;
    Ok(content
        .filter(|_| is_dict)
        .map_or(Value::Null, |content| json!(content)))
}

/// Notes the number of a message. `false` says that the gateway had it before.
async fn is_new(bot: &Live<'_>, id: String) -> Step<bool> {
    let known = bot.part("_seen_wamids").await?;
    if known.call::<Truth>("__contains__", [&id]).await?.0 {
        count(bot, "_duplicate_count").await?;
        return Ok(false);
    }
    if !id.is_empty() {
        let put = "plugins.platforms.whatsapp_cloud.adapter:bounded_put";
        bot.function::<()>(put, (known, id, true, MOST_KNOWN))
            .await?;
    }
    Ok(true)
}

/// Gives each message of a request to the gateway.
async fn share_out(bot: &Live<'_>, payload: &Map<String, Value>) -> Step<()> {
    let kind = payload.get("object").unwrap_or(&Value::Null);
    if kind != "whatsapp_business_account" {
        tracing::debug!(
            "[whatsapp_cloud] ignoring non-WABA payload (object={})",
            repr(kind)
        );
        return Ok(());
    }
    for entry in items(payload, "entry").filter_map(Value::as_object) {
        for change in items(entry, "changes").filter_map(Value::as_object) {
            if change.get("field").is_none_or(|field| field != "messages") {
                continue;
            }
            let Some(value) = change.get("value").and_then(Value::as_object) else {
                continue;
            };
            let about = value.get("metadata").filter(|about| is_true(about));
            let about = about.cloned().unwrap_or_else(|| json!({}));
            let account = entry.get("id").unwrap_or(&Value::Null);
            let args = (Plain(account.clone()), Plain(about.clone()));
            if bot
                .call::<Truth>("_webhook_identity_matches", args)
                .await?
                .0
            {
                give(bot, value, &about).await?;
            } else {
                leave_out(bot, value, account, &about).await?;
            }
        }
    }
    Ok(())
}

/// `map.get(key) or []`.
fn items<'a>(map: &'a Map<String, Value>, key: &str) -> impl Iterator<Item = &'a Value> {
    map.get(key).and_then(Value::as_array).into_iter().flatten()
}

async fn give(bot: &Live<'_>, value: &Map<String, Value>, about: &Value) -> Step<()> {
    let people = items(value, "contacts").filter_map(Value::as_object);
    let people = people.filter_map(|person| {
        let id = word_of(person, "wa_id");
        let name = person
            .get("profile")
            .and_then(|profile| profile.get("name"));
        (!id.is_empty()).then(|| (id, json!(strip(&text_of(name)))))
    });
    let people: Map<_, _> = people.collect();
    for message in items(value, "messages").filter(|message| message.is_object()) {
        let args = (Plain(message.clone()), &people, Plain(about.clone()));
        bot.call::<Value>("_ingest_message", args).await?;
    }
    for status in items(value, "statuses").filter_map(Value::as_object) {
        let word = |key| str_of(status.get(key).unwrap_or(&Value::Null));
        tracing::debug!(
            "[whatsapp_cloud] status {} for {}",
            word("status"),
            word("id")
        );
    }
    Ok(())
}

/// One company can have more than one phone number. A message for another one is a wrong setting, but news about its
/// own messages are normal.
async fn leave_out(
    bot: &Live<'_>,
    value: &Map<String, Value>,
    account: &Value,
    about: &Value,
) -> Step<()> {
    let own: Value = bot.field("_waba_id").await?;
    let own = if is_true(&own) {
        str_of(&own)
    } else {
        "<any>".to_owned()
    };
    let number: Value = bot.field("_phone_number_id").await?;
    let line = format!(
        "[whatsapp_cloud] ignoring signed webhook for waba={} phone_number_id={} (configured waba={own} \
         phone_number_id={})",
        repr(account),
        repr(about.get("phone_number_id").unwrap_or(&Value::Null)),
        repr(&number)
    );
    if is_set(value, "messages") {
        tracing::warn!("{line}");
    } else {
        tracing::debug!("{line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sign comes from `hmac.new(b"secret", b"{}", "sha256")` of Python.
    #[test]
    fn only_the_sign_of_the_secret_is_right() {
        let sign = "sha256=77325902caca812dc259733aacd046b73817372c777b8d95b402647474516e13";
        assert!(is_from_meta("secret", b"{}", sign));
        assert!(is_from_meta(
            "secret",
            b"{}",
            &sign.to_uppercase().replace("SHA", "sha")
        ));
        assert!(!is_from_meta("other", b"{}", sign));
        assert!(!is_from_meta("secret", b"{ }", sign));
        assert!(!is_from_meta("", b"{}", sign));
        assert!(!is_from_meta("secret", b"{}", "sha256="));
        assert!(!is_from_meta("secret", b"{}", ""));
    }
}
