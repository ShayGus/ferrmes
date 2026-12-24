//! The calls of the bot to its `BlueBubbles` server, and the address that this server calls for each new message.

use std::net::IpAddr;

use serde_json::{Map, Value, json};

use super::{HERE, in_words, quote};
use crate::{
    address::Address,
    apps::text::text_of,
    commands::step::{Step, except, is_a},
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Tuple, is_true},
    },
    secrets::secrets_match,
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.bluebubbles.adapter:_safe_error",
        |call, server_url: Value| async { safe(&Live::argument(call, "exc"), server_url).await }
    ),
    plain!(
        "plugins.platforms.bluebubbles.adapter:_is_plain_http_remote",
        &[],
        |call, url: String| is_open_to_others(&url)
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:_advertised_callback",
        |call, raw: String| async {
            let any = Live::name(call, "urllib.parse:urlencode");
            shown_address(&any, strip(&raw)).await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._api_url",
        |call, path: String| async {
            let me = Live::argument(call, "self");
            let server: String = me.field("server_url").await?;
            let password: String = me.field("password").await?;
            Ok(with_word(&format!("{server}{path}"), &quote(&password)))
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._api_json",
        |call, method: String, path: Value, kwargs: Value| async {
            let me = Live::argument(call, "self");
            // The address has the password.
            let address = me.part_of("_api_url", [path]).await?;
            let method = format!("client.{method}");
            let answer = me.part_of_named(&method, [address], kwargs).await?;
            answer.make("raise_for_status", ()).await?;
            answer.make("json", ()).await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._api_get",
        |call, path: Value| async {
            let me = Live::argument(call, "self");
            me.make("_api_json", ("get", path)).await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._api_post",
        |call, path: Value| async {
            let me = Live::argument(call, "self");
            let named = json!({"json": me.given("payload")});
            me.make_named("_api_json", ("post", path), named).await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._webhook_register_url_with",
        |call, password_param: String| async {
            let me = Live::argument(call, "self");
            let address: String = me.field("_webhook_url").await?;
            let password: Value = me.field("password").await?;
            Ok(if is_true(&password) {
                with_word(&address, &password_param)
            } else {
                address
            })
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._webhook_register_url",
        |call| async {
            let me = Live::argument(call, "self");
            let word = me.given("self._webhook_secret");
            me.call::<Value>("_webhook_register_url_with", [word]).await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._webhook_register_url_for_log",
        |call| async {
            let me = Live::argument(call, "self");
            me.call::<Value>("_webhook_register_url_with", ["***"])
                .await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._find_registered_webhooks",
        |call, url: Option<String>, attempts: u32| async {
            let me = Live::argument(call, "self");
            let all = entries(&me, url.as_deref(), attempts).await?;
            Ok(all.into_iter().map(|entry| entry.0).collect::<Vec<_>>())
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._carries_server_password",
        |call, url: Value| async {
            let me = Live::argument(call, "self");
            let password: String = me.field("password").await?;
            has_password(&me, url.as_str().unwrap_or_default(), &password).await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._remove_password_webhooks",
        |call, registrations: Vec<Dict>| async {
            remove_old(&Live::argument(call, "self"), &registrations).await
        }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._register_webhook",
        |call| async { enter(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._unregister_webhook",
        |call| async { leave(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.bluebubbles.adapter:BlueBubblesAdapter._webhook_token",
        |call| async {
            let request = Live::argument(call, "request");
            for (part, name) in [
                ("query.get", "password"),
                ("query.get", "guid"),
                ("headers.get", "x-password"),
                ("headers.get", "x-guid"),
            ] {
                let word: Value = request.call(part, [name]).await?;
                if is_true(&word) {
                    return Ok(word);
                }
            }
            request.call("headers.get", ["x-bluebubbles-guid"]).await
        }
    ),
];

/// The text of a problem without a secret. Each address of the server has the password, and an error shows its address.
async fn safe(error: &Live<'_>, server: Value) -> Step<Value> {
    let proxy: Value = error
        .function(&format!("{HERE}env_proxy_for_redaction"), [server])
        .await?;
    let args = (error, proxy);
    let text: Value = error
        .function(&format!("{HERE}describe_proxy_error"), args)
        .await?;
    if is_true(&text) {
        return Ok(text);
    }
    let text: String = error.function("builtins:str", [error]).await?;
    let hide = error.other("agent.redact:redact_sensitive_text");
    let named = json!({"force": true, "redact_url_credentials": true});
    let text: Value = hide.call_named("", [text], named).await?;
    if is_true(&text) {
        return Ok(text);
    }
    error.field("__class__.__name__").await
}

/// Whether others can read the calls to this address on their way.
fn is_open_to_others(address: &str) -> bool {
    let Some(address) = Address::parse(address) else {
        return false;
    };
    let host = address.host().unwrap_or_default();
    if address.scheme != "http" || host == "localhost" {
        return false;
    }
    let number = host.split('%').next().unwrap_or_default();
    let number = number.parse::<IpAddr>();
    !number.is_ok_and(|number| number.to_canonical().is_loopback())
}

/// The address with one more field for the secret word.
fn with_word(address: &str, word: &str) -> String {
    let sign = if address.contains('?') { '&' } else { '?' };
    format!("{address}{sign}password={word}")
}

/// The address that a person wrote, without a password in it. The bot puts its own word there.
async fn shown_address(any: &Live<'_>, text: &str) -> Step<String> {
    if text.is_empty() {
        return Ok(String::new());
    }
    let wrong = || HermesError::new("builtins:ValueError", "Invalid IPv6 URL");
    let Address {
        scheme,
        place,
        path,
        query,
        ..
    } = Address::parse(text).ok_or_else(wrong)?;
    let fields: Vec<Tuple<(String, String)>> = any
        .other("urllib.parse:parse_qsl")
        .call_named("", [query], json!({"keep_blank_values": true}))
        .await?;
    let fields = fields
        .into_iter()
        .filter(|field| field.items.0 != "password");
    let query: String = any.call("", [fields.collect::<Vec<_>>()]).await?;
    let mut address = String::new();
    if !scheme.is_empty() {
        address += &format!("{scheme}:");
    }
    if !place.is_empty() {
        address += &format!("//{place}");
    }
    address += &path;
    if !query.is_empty() {
        address += &format!("?{query}");
    }
    Ok(address)
}

/// The entries for this address in the list of the server, or all entries.
async fn entries(me: &Live<'_>, address: Option<&str>, tries: u32) -> Step<Vec<Dict>> {
    for _ in 0..tries {
        let answer = me.call::<Value>("_api_get", ["/api/v1/webhook"]).await;
        let mut answer = match except(answer)? {
            Err(error)
                if is_a(
                    me,
                    &error,
                    &[&format!("{HERE}httpx.HTTPError"), "builtins:ValueError"],
                )
                .await? =>
            {
                continue;
            }
            answer => answer?,
        };
        if let Value::Array(all) = answer["data"].take() {
            let all = all.into_iter().filter_map(|entry| match entry {
                Value::Object(entry) => Some(Dict(entry)),
                _ => None,
            });
            let is_wanted = |entry: &Dict| {
                address.is_none_or(|address| entry.0.get("url") == Some(&json!(address)))
            };
            return Ok(all.filter(is_wanted).collect());
        }
    }
    tracing::warn!("[bluebubbles] could not list webhook registrations; check for stale callbacks");
    Ok(Vec::new())
}

/// Whether the password of the server is in this address.
async fn has_password(any: &Live<'_>, address: &str, password: &str) -> Step<bool> {
    let Some(address) = Address::parse(address) else {
        return Ok(false);
    };
    let fields: Map<String, Value> = any
        .function("urllib.parse:parse_qs", [address.query])
        .await?;
    let values = fields.get("password").and_then(Value::as_array);
    let mut values = values.into_iter().flatten().filter_map(Value::as_str);
    Ok(values.any(|value| secrets_match(value.as_bytes(), password.as_bytes())))
}

/// Takes one entry out of the list of the server.
async fn remove(me: &Live<'_>, number: &Value) -> Step<()> {
    let path = format!("/api/v1/webhook/{}", str_of(number));
    let address = me.part_of("_api_url", [path]).await?;
    let answer = me.part_of("client.delete", [address]).await?;
    answer.make("raise_for_status", ()).await.map(drop)
}

/// Removes entries of older versions. Their address has the password, and the server sends it with each message.
async fn remove_old(me: &Live<'_>, entries: &[Dict]) -> Step<()> {
    let mut old = Vec::new();
    for Dict(entry) in entries {
        let number = entry.get("id").filter(|number| is_true(number));
        if let Some(number) = number
            && me
                .call("_carries_server_password", [entry.get("url")])
                .await?
        {
            old.push(number);
        }
    }
    // Another profile can remove the same entry at the same time.
    for number in old {
        match except(remove(me, number).await)? {
            Ok(()) => tracing::info!(
                "[bluebubbles] removed webhook registration carrying the server password"
            ),
            Err(error) if is_a(me, &error, &[&format!("{HERE}httpx.HTTPError")]).await? => {
                let why = in_words(me, &error).await?;
                tracing::warn!("[bluebubbles] could not remove old webhook registration: {why}");
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

async fn has_client(me: &Live<'_>) -> Step<bool> {
    match me.child("client").await? {
        Some(client) => client.is_true().await,
        None => Ok(false),
    }
}

/// Gives the server the address of the bot, or uses the entry that is there already.
async fn enter(me: &Live<'_>) -> Step<bool> {
    if !has_client(me).await? {
        return Ok(false);
    }
    let find = "_find_registered_webhooks";
    let all = me.part_of_named(find, [Value::Null], json!({"attempts": 2}));
    let all = all.await?;
    me.call::<Value>("_remove_password_webhooks", [&all])
        .await?;
    let bare: String = me.field("_webhook_url").await?;
    let is_open = me.function(&format!("{HERE}_is_plain_http_remote"), [&bare]);
    if is_open.await? {
        tracing::warn!(
            "[bluebubbles] webhook callback {bare} is plain http to a non-loopback host: events and the callback \
             token travel unencrypted; set webhook_url to an https address (TLS proxy or tunnel) or keep the link \
             private"
        );
    }
    let address: String = me.field("_webhook_register_url").await?;
    let shown: String = me.field("_webhook_register_url_for_log").await?;
    let all: Vec<Dict> = all.field("").await?;
    if all
        .iter()
        .any(|entry| entry.0.get("url") == Some(&json!(address)))
    {
        tracing::info!("[bluebubbles] webhook already registered: {shown}");
        return Ok(true);
    }
    let work = async {
        let entry = json!({"url": address, "events": ["new-message", "updated-message"]});
        let answer: Dict = me.call("_api_post", ("/api/v1/webhook", entry)).await?;
        let status = answer.0.get("status").cloned().unwrap_or(json!(0));
        if status
            .as_f64()
            .is_some_and(|status| (200.0..300.0).contains(&status))
        {
            tracing::info!("[bluebubbles] webhook registered with server: {shown}");
            return Ok(true);
        }
        let why = str_of(answer.0.get("message").unwrap_or(&Value::Null));
        let status = str_of(&status);
        tracing::warn!("[bluebubbles] webhook registration returned status {status}: {why}");
        Ok(false)
    };
    match except(work.await)? {
        Ok(is_there) => Ok(is_there),
        Err(error) => {
            let why = in_words(me, &error).await?;
            tracing::warn!("[bluebubbles] failed to register webhook with server: {why}");
            Ok(false)
        }
    }
}

/// Removes all entries of the bot, also copies that stayed after a crash.
async fn leave(me: &Live<'_>) -> Step<bool> {
    if !has_client(me).await? {
        return Ok(false);
    }
    let mut is_removed = false;
    let work = async {
        let address: Value = me.field("_webhook_register_url").await?;
        let all: Vec<Dict> = me.call("_find_registered_webhooks", [address]).await?;
        for Dict(entry) in &all {
            if let Some(number) = entry.get("id").filter(|number| is_true(number)) {
                remove(me, number).await?;
                is_removed = true;
            }
        }
        if is_removed {
            let shown: Value = me.field("_webhook_register_url_for_log").await?;
            let shown = text_of(Some(&shown));
            tracing::info!("[bluebubbles] webhook unregistered: {shown}");
        }
        Ok(())
    };
    if let Err(error) = except(work.await)? {
        let why = in_words(me, &error).await?;
        tracing::debug!("[bluebubbles] failed to unregister webhook (non-critical): {why}");
    }
    Ok(is_removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_call_to_this_computer_is_safe_without_a_key() {
        for safe in [
            "https://example.com/x",
            "http://localhost:8645/x",
            "http://127.0.0.1/x",
            "http://[::1]:8645/x",
            "HTTP://LOCALHOST/x",
        ] {
            assert!(!is_open_to_others(safe), "{safe}");
        }
        for open in [
            "http://example.com/x",
            "http://192.168.1.2:8645/x",
            "http://[fe80::1]/x",
        ] {
            assert!(is_open_to_others(open), "{open}");
        }
    }

    #[test]
    fn the_word_is_one_more_field() {
        assert_eq!(with_word("http://a/b", "x"), "http://a/b?password=x");
        assert_eq!(
            with_word("http://a/b?c=1", "x"),
            "http://a/b?c=1&password=x"
        );
    }
}
