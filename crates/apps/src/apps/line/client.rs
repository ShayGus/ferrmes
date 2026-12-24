//! The calls to LINE, and the check that an event comes from LINE.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde_json::{Value, json};
use sha2::Sha256;

use super::HERE;
use crate::{
    apps::kit::with,
    commands::step::{Step, except},
    python::first_letters,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Bytes,
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.line.adapter:verify_line_signature",
        &[],
        |call, body: Option<Bytes>, signature: Value, channel_secret: Value| {
            match (body, signature.as_str(), channel_secret.as_str()) {
                (Some(body), Some(sign), Some(secret)) => is_from_line(secret, &body.0, sign),
                _ => false,
            }
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_LineClient.__init__",
        |call, channel_access_token: String, timeout: Value| async {
            let me = Live::argument(call, "self");
            let key = format!("Bearer {channel_access_token}");
            let headers = json!({"Authorization": key, "Content-Type": "application/json"});
            me.set("_token", channel_access_token).await?;
            me.set("_timeout", timeout).await?;
            me.set("_headers", headers).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_LineClient._session",
        |call, timeout: Value| async {
            let any = Live::name(call, "aiohttp:ClientTimeout");
            let limits = any.part_of_named("", (), json!({"total": timeout})).await?;
            let trusts: Value = any
                .function(&format!("{HERE}gateway_trust_env"), ())
                .await?;
            any.other("aiohttp:ClientSession")
                .part_of_named("", (), json!({"timeout": limits, "trust_env": trusts}))
                .await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_LineClient._post_messages",
        |call, url: Value, label: String, payload: Value| async {
            let me = Live::argument(call, "self");
            let named = json!({"headers": me.given("self._headers"), "json": payload});
            let wait = [me.given("self._timeout")];
            with!(me, "_session", wait, json!({}), |web| {
                with!(web, "post", [url], named, |answer| {
                    let status: u16 = answer.field("status").await?;
                    if status < 400 {
                        return Ok(());
                    }
                    let body: String = answer.call("text", ()).await?;
                    let problem = format!("LINE {label} {status}: {}", first_letters(&body, 200));
                    Err(HermesError::new("builtins:RuntimeError", problem))
                })
            })
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_LineClient.reply",
        |call, reply_token: Value, messages: Value| async {
            let me = Live::argument(call, "self");
            let body = json!({"replyToken": reply_token, "messages": messages});
            send(&me, "LINE_REPLY_URL", "reply", body).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_LineClient.push",
        |call, chat_id: Value, messages: Value| async {
            let me = Live::argument(call, "self");
            let body = json!({"to": chat_id, "messages": messages});
            send(&me, "LINE_PUSH_URL", "push", body).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_LineClient.loading",
        |call, chat_id: Option<String>, seconds: i64| async {
            // LINE shows this only in a chat with one person.
            let chat = chat_id.filter(|chat| chat.starts_with('U'));
            let Some(chat) = chat else {
                return Ok(());
            };
            let me = Live::argument(call, "self");
            // LINE takes steps of five seconds.
            let seconds = (seconds.div_euclid(5) * 5).clamp(5, 60);
            let body = json!({"chatId": chat, "loadingSeconds": seconds});
            let named = json!({"headers": me.given("self._headers"), "json": body});
            let url = me.other(&format!("{HERE}LINE_LOADING_URL"));
            let work = async {
                with!(me, "_session", [5.0], json!({}), |web| {
                    web.make_named("post", [url], named).await.map(drop)
                })
            };
            if let Err(error) = except(work.await)? {
                tracing::debug!("LINE loading indicator failed: {}", error.text());
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_LineClient.fetch_content",
        |call, message_id: Value| async {
            let id = message_id.as_str().filter(|id| is_number(id));
            // Another text could change the address of a request that has the token.
            let id = id.ok_or_else(|| {
                HermesError::new("builtins:ValueError", "LINE content: invalid message id")
            })?;
            let me = Live::argument(call, "self");
            let key = format!("Bearer {}", me.field::<String>("_token").await?);
            let named = json!({"headers": {"Authorization": key}});
            let url = format!("https://api-data.line.me/v2/bot/message/{id}/content");
            with!(me, "_session", [30.0], json!({}), |web| {
                with!(web, "get", [url], named, |answer| {
                    let status: u16 = answer.field("status").await?;
                    if status >= 400 {
                        let problem = format!("LINE content {status}");
                        return Err(HermesError::new("builtins:RuntimeError", problem));
                    }
                    answer.part_of("read", ()).await
                })
            })
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:_LineClient.get_bot_user_id",
        |call| async {
            let me = Live::argument(call, "self");
            let named = json!({"headers": me.given("self._headers")});
            let url = me.other(&format!("{HERE}LINE_BOT_INFO_URL"));
            let work = async {
                with!(me, "_session", [10.0], json!({}), |web| {
                    with!(web, "get", [url], named, |answer| {
                        if answer.field::<u16>("status").await? >= 400 {
                            return Ok(Value::Null);
                        }
                        let facts = answer.part_of("json", ()).await?;
                        facts.call("get", ["userId"]).await
                    })
                })
            };
            Ok(except(work.await)?.unwrap_or_default())
        }
    ),
];

async fn send(me: &Live<'_>, url: &str, label: &str, body: Value) -> Step<()> {
    let url = me.other(&format!("{HERE}{url}"));
    me.call("_post_messages", (url, label, body)).await
}

/// Whether the text is a number in its usual form, without zeros in front.
fn is_number(text: &str) -> bool {
    let is_usual = !text.starts_with('0') || text == "0";
    is_usual && !text.is_empty() && text.bytes().all(|sign| sign.is_ascii_digit())
}

/// Whether a request has the sign of LINE. Only LINE and this gateway know the secret.
fn is_from_line(secret: &str, body: &[u8], sign: &str) -> bool {
    if secret.is_empty() {
        return false;
    }
    let Ok(sign) = STANDARD.decode(sign) else {
        return false;
    };
    let mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes());
    // This comparison takes the same time for each wrong sign.
    mac.is_ok_and(|mac| mac.chain_update(body).verify_slice(&sign).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sign comes from the function of Hermes with the same body and secret.
    #[test]
    fn only_the_sign_of_line_is_good() {
        let (secret, body) = ("secret", b"{\"events\":[]}".as_slice());
        let sign = "pkK1lVPJPiJ+wPLziRD79xIxohl8AImYM8AEeM7IbzQ=";
        assert!(is_from_line(secret, body, sign));
        assert!(!is_from_line("other", body, sign));
        assert!(!is_from_line("", body, sign));
        assert!(!is_from_line(secret, b"{}", sign));
        for wrong in ["", "x", &sign[..sign.len() - 1], &format!("{sign} ")] {
            assert!(!is_from_line(secret, body, wrong), "{wrong}");
        }
    }

    #[test]
    fn the_number_of_a_message_has_only_digits() {
        assert!(is_number("0") && is_number("5250"));
        for wrong in ["", "01", "1/..", "٣", " 1"] {
            assert!(!is_number(wrong), "{wrong}");
        }
    }
}
