//! Sends a mail without a bot, for example from a timed job.

use serde_json::{Map, Value, json};

use super::{own, said, secret, servers};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except},
    python::strip,
    rules::{HermesError, Rule, live::Live, macros::flow, values::is_true},
};

pub(in crate::gateway) const RULES: &[Rule] = &[flow!(
    "plugins.platforms.email.adapter:_standalone_send",
    |call, chat_id: Value, message: Value| async {
        send(&Live::argument(call, "pconfig"), chat_id, message).await
    }
)];

async fn send(config: &Live<'_>, chat: Value, message: Value) -> Step<Value> {
    let extra: Option<Value> = config.known_field("extra").await?;
    let extra = extra.unwrap_or_default();
    let setting = async |name: &str, variable: &str| {
        let text = text_of(extra.get(name));
        if text.is_empty() {
            secret(config, variable).await
        } else {
            Ok(text)
        }
    };
    let address = setting("address", "EMAIL_ADDRESS").await?;
    let password = secret(config, "EMAIL_PASSWORD").await?;
    let host = setting("smtp_host", "EMAIL_SMTP_HOST").await?;
    let port = servers::number(config, "EMAIL_SMTP_PORT", 587).await?;
    let default = if port == 465 { "tls" } else { "starttls" };
    let security = match secret(config, "EMAIL_SMTP_SECURITY").await? {
        text if text.is_empty() => extra.get("smtp_security").cloned().unwrap_or_default(),
        text => json!(text),
    };
    let security = servers::security(config, &security, default.to_owned()).await?;
    let is_checked = match secret(config, "EMAIL_SMTP_TLS_VERIFY").await? {
        text if strip(&text).is_empty() => match extra.get("smtp_tls_verify") {
            None | Some(Value::Null) => true,
            Some(Value::String(word)) => servers::is_yes(word),
            Some(value) => is_true(value),
        },
        text => servers::is_yes(&text),
    };
    if [&address, &password, &host]
        .iter()
        .any(|setting| setting.is_empty())
    {
        let text = "Email not configured (EMAIL_ADDRESS, EMAIL_PASSWORD, EMAIL_SMTP_HOST required)";
        return own(config, "send_error").call("", [text]).await;
    }
    let work = async {
        let mail = own(config, "MIMEText");
        let mail = mail.part_of("", (message, "plain", "utf-8")).await?;
        let subject = own(config, "t");
        let subject: Value = subject
            .call("", ["platform.email.standalone_subject"])
            .await?;
        let date = own(config, "formatdate");
        let date: Value = date.call_named("", (), json!({"localtime": true})).await?;
        let to = ("To", chat.clone());
        for header in [
            ("From", json!(address)),
            to,
            ("Subject", subject),
            ("Date", date),
        ] {
            mail.call::<Value>("__setitem__", header).await?;
        }
        let server = servers::Server {
            tls: servers::tls(config, is_checked, &host).await?,
            host: json!(host),
            port: json!(port),
            security,
        };
        let (plain, safe) = (
            config.other("smtplib:SMTP"),
            config.other("smtplib:SMTP_SSL"),
        );
        let smtp = server.open(&plain, &safe, Map::new()).await?;
        smtp.call::<Value>("login", (&address, password)).await?;
        smtp.call::<Value>("send_message", [mail]).await?;
        smtp.call::<Value>("quit", ()).await?;
        Ok::<_, HermesError>(())
    };
    let Err(error) = except(work.await)? else {
        return Ok(json!({"success": true, "platform": "email", "chat_id": chat}));
    };
    let text = format!("Email send failed: {}", said(config, &error).await?);
    let tell = config.other("gateway.outbound.send:_error");
    match except(tell.call("", [&text]).await)? {
        Ok(answer) => Ok(answer),
        Err(_) => own(config, "send_error").call("", [text]).await,
    }
}
