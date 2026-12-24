//! The settings of the mail account when the gateway starts, and the entry of this app in the list of the chat apps.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{app, own, secret};
use crate::{
    apps::kit::{begin, fill, plug_in, settings_of, text_for},
    commands::step::{Step, new},
    python::{is_true, strip},
    rules::{Rule, live::Live, macros::flow, values::Tuple},
};

const FOLDER: &str = "plugins.platforms.email";
/// The gateway keeps the numbers of so many messages that it knows.
const KNOWN: i64 = 2000;

pub const RULES: &[Rule] = &[
    app!("__init__", |bot| async {
        begin(bot, bot.other("gateway.config:Platform.EMAIL")).await?;
        let (_, extra) = settings_of(bot).await?;
        let mut fields = servers(bot, &extra).await?;
        let needs_proof = match extra.get("require_authenticated_sender") {
            Some(needs) => is_true(needs),
            None => !is_on(bot, "EMAIL_TRUST_FROM_HEADER", false).await?,
        };
        let judge = match extra.get("authserv_id").filter(|judge| is_true(judge)) {
            Some(judge) => text_for(judge, "strip")?.to_owned(),
            None => secret(bot, "EMAIL_AUTHSERV_ID").await?,
        };
        let more = json!({
            "_password": secret(bot, "EMAIL_PASSWORD").await?,
            "_poll_interval": number(bot, "EMAIL_POLL_INTERVAL", 15).await?,
            "_skip_attachments": extra.get("skip_attachments").unwrap_or(&json!(false)),
            // Without the server that proves who sent a message, the gateway takes no message.
            "_require_authenticated_sender": needs_proof,
            "_authserv_id": strip(&judge).to_lowercase(),
            "_seen_uids": new("builtins:set", (), json!({})),
            "_seen_uids_max": KNOWN,
            "_poll_task": null,
            "_last_fetch_failed": false,
            "_last_fetch_error": "",
            "_thread_context": {},
        });
        if let Value::Object(more) = more {
            fields.extend(more);
        }
        let address = fields
            .get("_address")
            .and_then(Value::as_str)
            .unwrap_or_default();
        tracing::info!("[Email] Adapter initialized for {address}");
        fill(bot, fields.into()).await
    }),
    // The mailbox during some work. The connection ends also after an error.
    flow!(
        "plugins.platforms.email.adapter:EmailAdapter._inbox",
        |call| async {
            let bot = Live::argument(call, "self");
            let mailbox = bot.part_of("_connect_imap", ()).await?;
            let work = async {
                let login = (
                    secret_of(&bot, "_address").await?,
                    secret_of(&bot, "_password").await?,
                );
                mailbox.call::<IgnoredAny>("login", login).await?;
                own(&bot, "_send_imap_id")
                    .call::<IgnoredAny>("", [&mailbox])
                    .await?;
                mailbox.call::<IgnoredAny>("select", ["INBOX"]).await?;
                call.give::<IgnoredAny>(&mailbox).await
            };
            let done = work.await;
            own(&bot, "_close_imap")
                .call::<IgnoredAny>("", [&mailbox])
                .await?;
            done.map(drop)
        }
    ),
    flow!("plugins.platforms.email.adapter:register", |call| async {
        let context = Live::argument(call, "ctx");
        let name = |name: &str| own(&context, name);
        let places = [
            "EMAIL_ADDRESS",
            "EMAIL_PASSWORD",
            "EMAIL_IMAP_HOST",
            "EMAIL_SMTP_HOST",
        ];
        let target = new(
            "plugins.platforms.email.adapter:regex_stripped_parser",
            [name("_SEND_TARGET_RE")],
            json!({}),
        );
        let way = json!({"text_direct": true});
        let about = json!({
            "target_ref_syntax_fn": target,
            "standalone_send": new("plugins.platforms.email.adapter:StandaloneSendPolicy", (), way),
            "name": "email",
            "label": "Email",
            "adapter_factory": name("EmailAdapter"),
            "check_fn": name("check_email_requirements"),
            "is_connected": name("_is_connected"),
            "dashboard_description": "Talk to Hermes through an IMAP/SMTP mailbox.",
            "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/",
            "dashboard_env_vars": Tuple { items: places },
            "dashboard_required_env": Tuple { items: places },
            "required_env": ["EMAIL_ADDRESS", "EMAIL_PASSWORD", "EMAIL_SMTP_HOST"],
            "install_hint": "Email uses the Python stdlib (smtplib/imaplib) — no extra deps",
            "cron_deliver_env_var": "EMAIL_HOME_ADDRESS",
            "standalone_sender_fn": name("_standalone_send"),
            "max_message_length": 50_000,
            "pii_safe": true,
            "emoji": "📧",
            "allow_update_command": true,
            "platform_hint": name("_PLATFORM_HINT"),
            "display_tier": "minimal",
        });
        plug_in(&context, FOLDER, about).await
    }),
];

async fn secret_of(bot: &Live<'_>, field: &str) -> Step<Value> {
    bot.field(field).await
}

async fn is_on(bot: &Live<'_>, variable: &str, usual: bool) -> Step<bool> {
    let read = own(bot, "_esecret_bool");
    Ok(is_true(&read.call("", (variable, usual)).await?))
}

async fn number(bot: &Live<'_>, variable: &str, usual: i64) -> Step<Value> {
    own(bot, "_esecret_int").call("", (variable, usual)).await
}

/// The servers that receive and send the mail, and how the gateway speaks with them.
async fn servers(bot: &Live<'_>, extra: &Map<String, Value>) -> Step<Map<String, Value>> {
    let setting = async |variable: &str, key: &str| {
        let own = secret(bot, variable).await?;
        Step::Ok(match extra.get(key) {
            Some(value) if own.is_empty() => value.clone(),
            _ => own.into(),
        })
    };
    let safety = async |variable: &str, key: &str| {
        let truth = own(bot, "is_truthy_value");
        let usual = truth.call_named("", [extra.get(key)], json!({"default": true}));
        is_on(bot, variable, is_true(&usual.await?)).await
    };
    let form = own(bot, "_normalize_security");
    let mut fields = Map::new();
    for (field, variable, key) in [
        ("_address", "EMAIL_ADDRESS", "address"),
        ("_imap_host", "EMAIL_IMAP_HOST", "imap_host"),
        ("_smtp_host", "EMAIL_SMTP_HOST", "smtp_host"),
    ] {
        // A new line after the name of a server gives an error that nobody understands.
        let value = setting(variable, key).await?;
        fields.insert(field.to_owned(), strip(text_for(&value, "strip")?).into());
    }
    let port = number(bot, "EMAIL_SMTP_PORT", 587).await?;
    let usual = if port == 465 { "tls" } else { "starttls" };
    let receives = setting("EMAIL_IMAP_SECURITY", "imap_security").await?;
    let sends = setting("EMAIL_SMTP_SECURITY", "smtp_security").await?;
    let rest = json!({
        "_imap_port": number(bot, "EMAIL_IMAP_PORT", 993).await?,
        "_imap_security": form.call::<Value>("", [receives]).await?,
        "_imap_tls_verify": safety("EMAIL_IMAP_TLS_VERIFY", "imap_tls_verify").await?,
        "_smtp_port": port,
        "_smtp_security": form.call_named::<Value>("", [sends], json!({"default": usual})).await?,
        "_smtp_tls_verify": safety("EMAIL_SMTP_TLS_VERIFY", "smtp_tls_verify").await?,
    });
    if let Value::Object(rest) = rest {
        fields.extend(rest);
    }
    Ok(fields)
}
