//! How the bot reaches its mail servers: the settings, and connections with and without TLS.

use serde_json::{Map, Value, json};

use super::{app, file, own, say, secret};
use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{integer, repr, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Dict, Items, Object, Truth, is_true},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    file!("_esecret_int", |any, name: String, default: i64| async {
        number(any, &name, default).await
    }),
    file!("_esecret_bool", |any, name: String, default: Value| async {
        Ok(match secret(any, &name).await? {
            text if strip(&text).is_empty() => default,
            text => json!(is_yes(&text)),
        })
    }),
    file!(
        "_normalize_security",
        |any, value: Value, default: String| async { security(any, &value, default).await }
    ),
    file!("_tls_context", |any, verify: Truth, host: String| async {
        tls(any, verify.0, &host).await
    }),
    file!("check_email_requirements", |any| async {
        for name in [
            "EMAIL_ADDRESS",
            "EMAIL_PASSWORD",
            "EMAIL_IMAP_HOST",
            "EMAIL_SMTP_HOST",
        ] {
            if strip(&secret(any, name).await?).is_empty() {
                return Ok(false);
            }
        }
        Ok(true)
    }),
    flow!(
        "plugins.platforms.email.adapter:_is_connected",
        |call| async {
            let config = Live::argument(call, "config");
            let extra: Option<Value> = config.known_field("extra").await?;
            if extra
                .unwrap_or_default()
                .get("address")
                .is_some_and(is_true)
            {
                return Ok(true);
            }
            let read = config.other("hermes_cli.gateway:get_env_value");
            let address: Option<String> = read.call("", ["EMAIL_ADDRESS"]).await?;
            Ok(!strip(&address.unwrap_or_default()).is_empty())
        }
    ),
    file!(
        "_create_ipv4_connection",
        |any, host: Value, port: Value, timeout: Value, source_address: Value| async {
            connect(any, &host, &port, &timeout, &source_address).await
        }
    ),
    flow!(
        "plugins.platforms.email.adapter:_IPv4SMTP._get_socket",
        |call, host: Value, port: Value, timeout: Value| async {
            socket_of(&Live::argument(call, "self"), &host, &port, &timeout).await
        }
    ),
    flow!(
        "plugins.platforms.email.adapter:_IPv4SMTP_SSL._get_socket",
        |call, host: Value, port: Value, timeout: Value| async {
            let smtp = Live::argument(call, "self");
            let socket = socket_of(&smtp, &host, &port, &timeout).await?;
            let name = smtp.known_field::<Value>("_host").await?.unwrap_or(host);
            let name = json!({"server_hostname": name});
            smtp.part_of_named("context.wrap_socket", [socket], name)
                .await
        }
    ),
    flow!(
        "plugins.platforms.email.adapter:_open_smtp",
        |call, host: Value, port: Value, security: String, kwargs: Dict| async {
            let server = Server {
                host,
                port,
                security,
                tls: Live::argument(call, "ctx"),
            };
            let plain = Live::argument(call, "smtp_cls");
            server
                .open(&plain, &Live::argument(call, "smtp_ssl_cls"), kwargs.0)
                .await
        }
    ),
    app!("_connect_smtp", |bot| to_send(bot)),
];

/// The seconds that the bot waits for its server.
const LONGEST_WAIT: u8 = 30;

/// A whole number of the settings. A text that is none means the `default`.
pub(super) async fn number(any: &Live<'_>, name: &str, default: i64) -> Step<i64> {
    let text = secret(any, name).await?;
    Ok(integer(strip(&text)).unwrap_or(default))
}

/// Whether a text of the settings means yes.
pub(super) fn is_yes(text: &str) -> bool {
    ["1", "true", "yes", "on"].contains(&strip(text).to_lowercase().as_str())
}

/// The kind of a connection: `tls` from the start, `starttls`, or `plain`. A mistake in the setting never means a
/// connection without TLS.
pub(super) async fn security(any: &Live<'_>, value: &Value, default: String) -> Step<String> {
    let text = if is_true(value) {
        say(any, value).await?
    } else {
        String::new()
    };
    let word = strip(&text).to_lowercase().replace(['-', '_'], "");
    Ok(match word.as_str() {
        "tls" | "ssl" | "implicit" => "tls".to_owned(),
        "starttls" => word,
        "plain" | "none" => "plain".to_owned(),
        "" => default,
        _ => {
            let default_name = repr(&json!(default));
            tracing::warn!(
                "Unknown email security mode {}; using {default_name}",
                repr(value)
            );
            default
        }
    })
}

/// The rules for TLS. They check the name and the signature of the server, if the person did not switch that off.
pub(super) async fn tls<'a>(any: &Live<'a>, is_checked: bool, host: &str) -> Step<Live<'a>> {
    if is_checked {
        return any
            .other("ssl:create_default_context")
            .part_of("", ())
            .await;
    }
    if !["127.0.0.1", "::1", "localhost"].contains(&host) {
        tracing::warn!("TLS verification disabled for non-loopback host {host}");
    }
    any.other("ssl:_create_unverified_context")
        .part_of("", ())
        .await
}

/// A server that takes mails.
pub(super) struct Server<'a> {
    pub(super) host: Value,
    pub(super) port: Value,
    pub(super) security: String,
    pub(super) tls: Live<'a>,
}

impl<'a> Server<'a> {
    /// Opens a connection. The two classes are those for a start without and with TLS.
    pub(super) async fn open(
        &self,
        plain: &Live<'a>,
        safe: &Live<'a>,
        mut named: Map<String, Value>,
    ) -> Step<Live<'a>> {
        let place = (&self.host, &self.port);
        if self.security == "tls" {
            named.insert("context".to_owned(), json!(self.tls));
            return safe.part_of_named("", place, json!(named)).await;
        }
        let smtp = plain.part_of_named("", place, json!(named)).await?;
        if self.security == "starttls" {
            let tls = json!({"context": self.tls});
            let start = smtp.call_named::<Value>("starttls", (), tls).await;
            if let Err(error) = except(start)? {
                smtp.call::<Value>("close", ()).await?;
                return Err(error);
            }
        }
        Ok(smtp)
    }
}

/// A connection for mails that the bot sends. Python tries the newer kind of address (IPv6) first. Without a way there
/// it can hang until the end of the wait, so the second try takes only the older kind.
pub(super) async fn to_send<'a>(bot: &Live<'a>) -> Step<Live<'a>> {
    let host: Value = bot.field("_smtp_host").await?;
    let is_checked: Truth = bot.field("_smtp_tls_verify").await?;
    let server = Server {
        port: bot.field("_smtp_port").await?,
        security: bot.field("_smtp_security").await?,
        tls: tls(bot, is_checked.0, host.as_str().unwrap_or_default()).await?,
        host,
    };
    let wait = Map::from_iter([("timeout".to_owned(), json!(LONGEST_WAIT))]);
    let (plain, safe) = (bot.other("smtplib:SMTP"), bot.other("smtplib:SMTP_SSL"));
    match server.open(&plain, &safe, wait.clone()).await {
        Err(error)
            if is_a(bot, &error, &["builtins:OSError"]).await?
                && !is_a(bot, &error, &["ssl:SSLError"]).await? =>
        {
            let (plain, safe) = (own(bot, "_IPv4SMTP"), own(bot, "_IPv4SMTP_SSL"));
            server.open(&plain, &safe, wait).await
        }
        smtp => smtp,
    }
}

async fn socket_of<'a>(
    smtp: &Live<'a>,
    host: &Value,
    port: &Value,
    timeout: &Value,
) -> Step<Live<'a>> {
    let from: Value = smtp.field("source_address").await?;
    connect(smtp, host, port, timeout, &from).await
}

/// A connection to the first of the older addresses (IPv4) that answers.
async fn connect<'a>(
    any: &Live<'a>,
    host: &Value,
    port: &Value,
    timeout: &Value,
    from: &Value,
) -> Step<Live<'a>> {
    let (family, kind) = (
        Object::name("socket:AF_INET"),
        Object::name("socket:SOCK_STREAM"),
    );
    let places: Vec<Items<Value>> = any
        .function("socket:getaddrinfo", (host, port, family, kind))
        .await?;
    let mut last = None;
    for Items(place) in places {
        // The kind of the address, the kind of the connection, the protocol, a name, and the address.
        let [family, kind, protocol, _, address] = place.as_slice() else {
            continue;
        };
        let socket = any.other("socket:socket");
        let socket = socket.part_of("", (family, kind, protocol)).await?;
        socket.call::<Value>("settimeout", [timeout]).await?;
        let work = async {
            if is_true(from) {
                socket.call::<Value>("bind", [from]).await?;
            }
            socket.call::<Value>("connect", [address]).await
        };
        match work.await {
            Ok(_) => return Ok(socket),
            Err(error) if is_a(any, &error, &["builtins:OSError"]).await? => {
                last = Some(error);
                socket.call::<Value>("close", ()).await?;
            }
            Err(error) => return Err(error),
        }
    }
    Err(last.unwrap_or_else(|| {
        let text = format!(
            "No IPv4 address found for {}:{}",
            str_of(host),
            str_of(port)
        );
        HermesError::new("builtins:OSError", text)
    }))
}
