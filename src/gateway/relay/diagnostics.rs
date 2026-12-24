//! What the log says about an answer of the connector that is not good. A proxy on the way answers with its own
//! numbers, so the line names the computer that answered.

use serde_json::{Value, json};

use crate::gateway::{
    commands::step::{Step, except, is_a},
    python::{NoValue, first_letters, parse, quoted, str_of, strip, words},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Items, is_true},
    },
};

/// The header lines that name the computer that answered.
const NAMES: [&str; 4] = ["Server", "Via", "Proxy-Status", "X-Squid-Error"];
/// The programs that answer on the way with their own text.
const PROXIES: [&str; 8] = [
    "squid",
    "envoy",
    "cloudflare",
    "zscaler",
    "bluecoat",
    "proxysg",
    "netskope",
    "forcepoint",
];
const MOST_LETTERS: usize = 200;
const MOST_BYTES: usize = 4096;

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!("gateway.relay.http_diagnostics:read_error_body", |call| {
        async {
            let error = Live::argument(call, "exc");
            let body = error.call::<Option<Bytes>>("read", [MOST_BYTES]).await;
            let classes = [
                "builtins:OSError",
                "builtins:ValueError",
                "http.client:HTTPException",
            ];
            match except(body)? {
                Ok(body) => Ok(body.unwrap_or(Bytes(Vec::new()))),
                Err(error) if is_a(&Live::argument(call, "exc"), &error, &classes).await? => {
                    Ok(Bytes(Vec::new()))
                }
                Err(error) => Err(error),
            }
        }
    }),
    plain!(
        "gateway.relay.http_diagnostics:connector_reason",
        &[],
        |call, body: Bytes| {
            let text = String::from_utf8(body.0).unwrap_or_default();
            match parse(&text) {
                Ok(answer) => {
                    let reason = answer.get("error").and_then(Value::as_str);
                    strip(reason.unwrap_or_default()).to_owned()
                }
                Err(NoValue::Broken) => String::new(),
                Err(NoValue::OnlyPython) => return None,
            }
        }
    ),
    flow!("gateway.relay.http_diagnostics:answered_by_proxy", |call| {
        async {
            let error = Live::argument(call, "exc");
            let Some(headers) = error.child("headers").await? else {
                return Ok(false);
            };
            let [server, others @ ..] = NAMES;
            for name in others {
                if is_true(&headers.call("get", [name]).await?) {
                    return Ok(true);
                }
            }
            let server: Option<Value> = headers.call("get", [server]).await?;
            let server = server.filter(is_true).as_ref().map(str_of);
            let server = server.unwrap_or_default().to_lowercase();
            Ok(PROXIES.iter().any(|name| server.contains(name)))
        }
    }),
    flow!(
        "gateway.relay.http_diagnostics:redact_excerpt",
        |call, text: String, secrets: Items<Option<String>>| async {
            let any = Live::name(call, "gateway.relay.http_diagnostics:_scrub");
            hide(&any, &without(text, &secrets.0)).await
        }
    ),
    plain!(
        "gateway.relay.http_diagnostics:_scrub",
        &[],
        |call, text: String, secrets: Items<Option<String>>| without(text, &secrets.0)
    ),
    flow!(
        "gateway.relay.http_diagnostics:describe_http_error",
        |call, body: Bytes, secrets: Items<Option<String>>| async {
            let error = Live::argument(call, "exc");
            describe(&error, &body.0, &secrets.0).await
        }
    ),
];

fn without(mut text: String, secrets: &[Option<String>]) -> String {
    for secret in secrets.iter().flatten().filter(|secret| !secret.is_empty()) {
        text = text.replace(secret, "***");
    }
    text
}

async fn hide(any: &Live<'_>, text: &str) -> Step<String> {
    let hide = any.other("gateway.relay.http_diagnostics:redact_sensitive_text");
    hide.call_named("", [text], json!({"force": true})).await
}

/// `HTTP 403 (server=squid/6.10 body='<html>…')`. No part of a secret stays in it.
async fn describe(error: &Live<'_>, body: &[u8], secrets: &[Option<String>]) -> Step<String> {
    let mut parts = Vec::new();
    if let Some(headers) = error.child("headers").await? {
        for name in NAMES {
            let value: Option<Value> = headers.call("get", [name]).await?;
            if let Some(value) = value.filter(is_true) {
                let value = words(&str_of(&value)).collect::<Vec<_>>().join(" ");
                let value = hide(error, &without(value, secrets)).await?;
                let value = first_letters(&value, 120);
                parts.push(format!("{}={value}", name.to_lowercase()));
            }
        }
    }
    let text = String::from_utf8_lossy(body);
    let text = without(words(&text).collect::<Vec<_>>().join(" "), secrets);
    if !text.is_empty() {
        let mut part = first_letters(&text, MOST_LETTERS).to_owned();
        if part.len() < text.len() {
            part.push('…');
        }
        parts.push(format!("body={}", quoted(&hide(error, &part).await?)));
    }
    let code: Value = error.field("code").await?;
    let parts = parts.join(" ");
    let parts = if parts.is_empty() {
        parts
    } else {
        format!(" ({parts})")
    };
    Ok(format!("HTTP {}{parts}", str_of(&code)))
}
