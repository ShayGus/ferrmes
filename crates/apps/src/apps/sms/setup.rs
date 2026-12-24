//! The settings of the app, the start and the end of the bot, the key for Twilio, and what Hermes must know about SMS.

use std::collections::BTreeMap;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde_json::{Value, json};
use sha1::Sha1;

use super::HERE;
use crate::{
    access::app_text::hidden_phone,
    apps::kit::{Fields, constructor, platform, plug_in},
    commands::step::{Step, new},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_true},
    },
    secrets::secrets_match,
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.sms.adapter:_basic_auth",
        |_call, account_sid: String, auth_token: String| async {
            let login = STANDARD.encode(format!("{account_sid}:{auth_token}"));
            Ok(format!("Basic {login}"))
        }
    ),
    flow!(
        "plugins.platforms.sms.adapter:_messages_endpoint",
        |call, account_sid: Value, auth_token: Value| async {
            let base: String = Live::name(call, "plugins.platforms.sms.adapter:TWILIO_API_BASE")
                .field("")
                .await?;
            let url = format!("{base}/{}/Messages.json", str_of(&account_sid));
            let any = Live::name(call, "plugins.platforms.sms.adapter:_basic_auth");
            let login: Value = any.call("", (account_sid, auth_token)).await?;
            Ok(Tuple {
                items: (url, json!({"Authorization": login})),
            })
        }
    ),
    flow!(
        "plugins.platforms.sms.adapter:_twilio_form",
        |call, from_number: Value, to_number: Value, body: Value| async {
            let form = Live::name(call, "aiohttp:FormData").part_of("", ()).await?;
            for (name, value) in [("From", from_number), ("To", to_number), ("Body", body)] {
                form.call::<Value>("add_field", (name, value)).await?;
            }
            Ok(form)
        }
    ),
    flow!(
        "plugins.platforms.sms.adapter:_new_session",
        |call, kwargs: Value| async {
            let any = Live::name(call, "aiohttp:ClientTimeout");
            let mut named = kwargs;
            named["timeout"] = json!(any.part_of_named("", (), json!({"total": 30})).await?);
            any.other("aiohttp:ClientSession")
                .part_of_named("", (), named)
                .await
        }
    ),
    flow!(
        "plugins.platforms.sms.adapter:check_sms_requirements",
        |call| async {
            let read = Live::name(call, READ);
            let account: Value = read.call("", ["TWILIO_ACCOUNT_SID"]).await?;
            let key: String = read.call("", ("TWILIO_AUTH_TOKEN", "")).await?;
            Ok(is_true(&account) && !strip(&key).is_empty())
        }
    ),
    constructor!(
        "plugins.platforms.sms.adapter:SmsAdapter.__init__",
        platform("sms"),
        |me| fields(me)
    ),
    flow!(
        "plugins.platforms.sms.adapter:SmsAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    inner!(HEALTH, |call| async {
        let answer = Live::name(call, "aiohttp.web:Response");
        answer.part_of_named("", (), json!({"text": "ok"})).await
    }),
    flow!(
        "plugins.platforms.sms.adapter:SmsAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.sms.adapter:SmsAdapter._check_signature",
        |call, url: String, post_params: BTreeMap<String, String>, signature: Value| async {
            let me = Live::argument(call, "self");
            let key: String = me.field("_auth_token").await?;
            let signature = signature.as_str().unwrap_or_default();
            Ok(is_from_twilio(&key, &url, &post_params, signature))
        }
    ),
    flow!("plugins.platforms.sms.adapter:register", |call| async {
        plug_in(
            &Live::argument(call, "ctx"),
            "plugins.platforms.sms",
            about(),
        )
        .await
    }),
    flow!("plugins.platforms.sms.gateway_env:_api_key", |call| async {
        let read = Live::name(call, "plugins.platforms.sms.gateway_env:getenv");
        let key: Value = read.call("", ["TWILIO_AUTH_TOKEN"]).await?;
        Live::argument(call, "sms_config").set("api_key", key).await
    }),
];

/// Reads a variable of the profile that this bot belongs to.
const READ: &str = "plugins.platforms.sms.adapter:_get_scoped_secret";
/// Answers a program that asks if the bot runs.
const HEALTH: &str = "plugins.platforms.sms.adapter:SmsAdapter.connect.<locals>.<lambda>";

/// Whether a call has the signature of Twilio. Only Twilio and this gateway know the key.
fn is_from_twilio(key: &str, url: &str, form: &BTreeMap<String, String>, signature: &str) -> bool {
    // Everybody can sign with an empty key.
    if key.is_empty() {
        return false;
    }
    let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(key.as_bytes()) else {
        return false;
    };
    mac.update(url.as_bytes());
    for (name, value) in form {
        mac.update(name.as_bytes());
        mac.update(value.as_bytes());
    }
    let right = STANDARD.encode(mac.finalize().into_bytes());
    secrets_match(signature.as_bytes(), right.as_bytes())
}

async fn fields(me: &Live<'_>) -> Step<Fields> {
    let read = async |name: &str, usual: &str| me.function::<String>(READ, (name, usual)).await;
    let stripped = async |name: &str| Step::Ok(strip(&read(name, "").await?).to_owned());
    let mut all = Fields::default();
    all.set("_account_sid", read("TWILIO_ACCOUNT_SID", "").await?);
    // A key of spaces is no key.
    all.set("_auth_token", stripped("TWILIO_AUTH_TOKEN").await?);
    all.set("_from_number", read("TWILIO_PHONE_NUMBER", "").await?);
    let port = read("SMS_WEBHOOK_PORT", "8080").await?;
    all.set(
        "_webhook_port",
        me.function::<Value>("builtins:int", [port]).await?,
    );
    all.set(
        "_webhook_host",
        read("SMS_WEBHOOK_HOST", "127.0.0.1").await?,
    );
    all.set("_webhook_url", stripped("SMS_WEBHOOK_URL").await?);
    all.all(["_runner", "_http_session"], &Value::Null);
    // The signature has no time in it. So the bot knows the numbers of the messages of one day.
    let seen = format!("{HERE}MessageDeduplicator");
    all.set(
        "_seen_message_sids",
        new(&seen, (), json!({"ttl_seconds": 86_400})),
    );
    Ok(all)
}

/// Starts the web server that gets the messages of Twilio.
async fn connect(me: &Live<'_>) -> Step<bool> {
    let setting: String = me.function(READ, ("SMS_INSECURE_NO_SIGNATURE", "")).await?;
    let is_open = setting.to_lowercase() == "true";
    let from: String = me.field("_from_number").await?;
    let address: String = me.field("_webhook_url").await?;
    let port: Value = me.field("_webhook_port").await?;
    let problem = if from.is_empty() {
        Some((
            "sms_missing_phone_number",
            "[sms] TWILIO_PHONE_NUMBER not set — cannot send replies",
        ))
    } else if address.is_empty() && !is_open {
        Some((
            "sms_missing_webhook_url",
            "[sms] Refusing to start: SMS_WEBHOOK_URL is required for Twilio signature validation. Set it to the \
             public URL configured in your Twilio console (e.g. https://example.com/webhooks/twilio). For local \
             development without validation, set SMS_INSECURE_NO_SIGNATURE=true (NOT recommended for production).",
        ))
    } else {
        None
    };
    if let Some((code, problem)) = problem {
        tracing::error!("{problem}");
        me.call_named::<Value>(
            "_set_fatal_error",
            (code, problem),
            json!({"retryable": false}),
        )
        .await?;
        return Ok(false);
    }
    if is_open && address.is_empty() {
        tracing::warn!(
            "[sms] SMS_INSECURE_NO_SIGNATURE=true — Twilio signature validation is DISABLED. Any client that can \
             reach port {} can inject messages. Do NOT use this in production.",
            str_of(&port)
        );
    }
    let app = me.other("aiohttp.web:Application");
    let app = app
        .part_of_named("", (), json!({"client_max_size": super::MOST_BYTES}))
        .await?;
    let path = "/webhooks/twilio";
    let take = me.part("_handle_webhook").await?;
    app.make("router.add_post", (path, take)).await?;
    let health = me.callback(HEALTH, json!({}), &["_"]).await?;
    app.make("router.add_get", ("/health", health)).await?;
    let host: Value = me.field("_webhook_host").await?;
    // The bot of a second profile has no own server. The server of the first profile gives it its calls.
    let server = me
        .other("gateway.platforms.shared_ingress:bind_listener")
        .make("", (me, app, &host, &port, path))
        .await?;
    let is_own = server.is_some();
    me.set("_runner", server).await?;
    let trusts: Value = me.function(&format!("{HERE}gateway_trust_env"), ()).await?;
    let web = me
        .other(&format!("{HERE}_new_session"))
        .part_of_named("", (), json!({"trust_env": trusts}))
        .await?;
    me.set("_http_session", web).await?;
    me.set("_running", true).await?;
    if is_own {
        tracing::info!(
            "[sms] Twilio webhook server listening on {}:{}, from: {}",
            str_of(&host),
            str_of(&port),
            hidden_phone(&from)
        );
    }
    me.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    for (field, close) in [("_http_session", "close"), ("_runner", "cleanup")] {
        let Some(part) = me.child(field).await? else {
            continue;
        };
        if part.is_true().await? {
            part.call::<Value>(close, ()).await?;
            me.set(field, Value::Null).await?;
        }
    }
    me.set("_running", false).await?;
    tracing::info!("[sms] Disconnected");
    Ok(())
}

fn about() -> Value {
    let own = |name: &str| Object::name(&format!("{HERE}{name}"));
    let keys = || Tuple {
        items: ["TWILIO_ACCOUNT_SID", "TWILIO_AUTH_TOKEN"],
    };
    let policy = "gateway.platforms.send_targets:StandaloneSendPolicy";
    json!({
        "standalone_send": new(policy, (), json!({"text_direct": true})),
        "name": "sms",
        "label": "SMS (Twilio)",
        "adapter_factory": own("SmsAdapter"),
        "dashboard_description": "Send and receive text messages via Twilio.",
        "docs_url": "https://www.twilio.com/console",
        "dashboard_env_vars": keys(),
        "dashboard_required_env": keys(),
        "check_fn": own("check_sms_requirements"),
        "is_connected": own("_is_connected"),
        "required_env": ["TWILIO_ACCOUNT_SID", "TWILIO_AUTH_TOKEN", "TWILIO_PHONE_NUMBER"],
        "install_hint": "pip install aiohttp",
        "cron_deliver_env_var": "SMS_HOME_CHANNEL",
        "standalone_sender_fn": own("_standalone_send"),
        "max_message_length": own("MAX_SMS_LENGTH"),
        "pii_safe": true,
        "emoji": "📱",
        "allow_update_command": true,
        "platform_hint": "You are communicating via SMS. Keep responses concise and use plain text only — no markdown, \
             no formatting. SMS messages are limited to ~1600 characters, so be brief and direct.",
        "display_tier": "minimal",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The signature comes from the function of Hermes with the same key and call.
    #[test]
    fn only_the_signature_of_twilio_is_good() {
        let url = "https://example.com/webhooks/twilio";
        let form = |body: &str| {
            [("To", "+15550002"), ("From", "+15550001"), ("Body", body)]
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .into()
        };
        let sign = "mFw8EloHoeedKrQCxKJovVsru1A=";
        assert!(is_from_twilio("key", url, &form("Grüße"), sign));
        assert!(!is_from_twilio("other", url, &form("Grüße"), sign));
        assert!(!is_from_twilio("key", url, &form("Gruesse"), sign));
        assert!(!is_from_twilio(
            "key",
            "https://example.com/",
            &form("Grüße"),
            sign
        ));
        assert!(!is_from_twilio("key", url, &form("Grüße"), ""));
        assert!(!is_from_twilio("", url, &form("Grüße"), sign));
    }
}
