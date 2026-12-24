//! The ways to the Telegram server.
//!
//! Some networks block the name of the server, or lose what goes to its IPv6 address. So Hermes also knows some IPv4
//! addresses of it, and asks other name servers for more of them.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde_json::{Map, Value, json};

use super::{Done, start::nested, tasks::start};
use crate::gateway::{
    delivery::caught,
    python::{is_exact, is_true, repr, str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Bytes, Object, Set, Tuple, members},
    },
};

const MODULE: &str = "plugins.platforms.telegram.telegram_network";
/// The name of the Telegram server.
pub(super) const HOST: &str = "api.telegram.org";
const SEEDS: &str = ":SEED_FALLBACK_IPS";
const MOST: &str = ":MAX_FALLBACK_IPS";
/// After these errors, Telegram did not get the request. So another try cannot send a message two times.
pub(super) const NOT_SENT: [&str; 3] = [
    "httpx.ConnectTimeout",
    "httpx.ConnectError",
    "httpx.PoolTimeout",
];
/// After these errors, Telegram can have the request. The old connections must not serve another one.
pub(super) const MAY_BE_SENT: [&str; 5] = [
    "httpx.ReadTimeout",
    "httpx.WriteTimeout",
    "httpx.WriteError",
    "httpx.ReadError",
    "httpx.RemoteProtocolError",
];

/// A name of the module, such as a class of the library.
pub(super) fn here(name: &str) -> String {
    format!("{MODULE}:{name}")
}

/// Reads an address as Python does. Python also takes an IPv6 address with a zone, such as `fe80::1%eth0`.
fn address_of(text: &str) -> Option<IpAddr> {
    match text.split_once('%') {
        None => text.parse().ok(),
        Some((address, zone)) => {
            let is_zone = !zone.is_empty() && !zone.contains('%');
            let address: Option<Ipv6Addr> = address.parse().ok();
            address.filter(|_| is_zone).map(IpAddr::V6)
        }
    }
}

/// Whether the address is not one of the public internet: `is_private` of Python.
const fn is_internal(address: Ipv4Addr) -> bool {
    match address.octets() {
        [192, 0, 0, 9 | 10] => false,
        [0 | 10 | 127 | 240..=255, ..]
        | [169, 254, ..]
        | [172, 16..=31, ..]
        | [192, 0, 0 | 2, _]
        | [192, 168, ..]
        | [198, 18 | 19, ..]
        | [198, 51, 100, _]
        | [203, 0, 113, _] => true,
        _ => false,
    }
}

/// The public IPv4 addresses of a list. The others go into the log.
pub(super) fn public<'t>(texts: impl IntoIterator<Item = &'t str>) -> Vec<String> {
    let mut good = Vec::new();
    for text in texts {
        let text = strip(text);
        match address_of(text) {
            _ if text.is_empty() => {}
            None => {
                tracing::warn!(
                    "Ignoring invalid Telegram fallback IP: {}",
                    repr(&text.into())
                );
            }
            Some(IpAddr::V6(_)) => {
                tracing::warn!("Ignoring non-IPv4 Telegram fallback IP: {text}");
            }
            Some(IpAddr::V4(address)) if is_internal(address) => {
                tracing::warn!("Ignoring private/internal Telegram fallback IP: {text}");
            }
            Some(IpAddr::V4(address)) => good.push(address.to_string()),
        }
    }
    good
}

/// The list without what it has twice.
fn once(all: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut list = Vec::new();
    for one in all {
        if !list.contains(&one) {
            list.push(one);
        }
    }
    list
}

/// The addresses that a client may use. Each address needs its own connections, and a program can only have some. The
/// addresses that Hermes always knows do not count.
fn capped(all: &[String], seeds: &[String], most: usize) -> Vec<String> {
    let all = once(public(all.iter().map(String::as_str)));
    let more = all.iter().filter(|one| !seeds.contains(one)).skip(most);
    let left_out: Vec<String> = more.cloned().collect();
    if !left_out.is_empty() {
        let shown = left_out.join(", ");
        tracing::info!(
            "[Telegram] Using the first {most} fallback IPs plus the seed IPs; ignoring {shown}"
        );
    }
    all.into_iter()
        .filter(|one| !left_out.contains(one))
        .collect()
}

/// The hosts that a request really reaches. The rules about the proxy need them.
async fn targets(near: &Live<'_>, server: &str, addresses: Vec<Value>) -> Done<Vec<Value>> {
    let whole = if server.contains("//") {
        server
    } else {
        &format!("//{server}")
    };
    let parts = near
        .other("urllib.parse:urlsplit")
        .part_of("", [whole])
        .await?;
    let port = match parts.field::<Option<u16>>("port").await {
        Err(error) if error.is("builtins:ValueError") => None,
        port => {
            let is_open = parts.field::<String>("scheme").await? == "http";
            let usual = if is_open { 80 } else { 443 };
            Some(port?.filter(|port| *port > 0).unwrap_or(usual))
        }
    };
    let host: Option<String> = parts.field("hostname").await?;
    let Some(host) = host.filter(|host| !host.is_empty()) else {
        return Ok([Value::from(HOST)].into_iter().chain(addresses).collect());
    };
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    Ok(vec![match port {
        Some(port) => format!("{host}:{port}").into(),
        None => host.into(),
    }])
}

/// The check of the certificate, with the older and smaller first message when the settings ask for it. Some networks
/// break the new one, which is larger.
async fn check_of(call: &Call) -> Done<Option<Live<'_>>> {
    let usual = Live::optional(call, "default");
    let extra: Option<Value> = call.get("extra");
    let extra = extra.unwrap_or_default();
    let value = extra
        .get("tls_classic_key_exchange")
        .cloned()
        .unwrap_or_else(|| false.into());
    let is_wanted = match &value {
        Value::Bool(is_wanted) => Some(*is_wanted),
        Value::String(text) => match strip(text).to_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Some(true),
            "false" | "0" | "no" | "off" | "" => Some(false),
            _ => None,
        },
        _ => None,
    };
    match is_wanted {
        Some(true) => {
            tracing::info!(
                "[Telegram] TLS: classic X25519 key exchange (tls_classic_key_exchange)"
            );
            let make = Live::name(call, &here("_classic_key_exchange_context"));
            make.make("", ()).await
        }
        Some(false) => Ok(usual),
        None => {
            tracing::warn!(
                "[Telegram] Ignoring platforms.telegram.extra.tls_classic_key_exchange={}: expected true or false",
                repr(&value)
            );
            Ok(usual)
        }
    }
}

/// The check with the older first message. It trusts what the usual one trusts, and Hermes makes it only once.
async fn classic_check<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    let usual = near
        .other(&here("platform_ssl_context"))
        .part_of("", ())
        .await?;
    let id: Value = near.function("builtins:id", [&usual]).await?;
    let known = near.other(&here("_CLASSIC_CONTEXTS"));
    if let Some(check) = known.make("get", [&id]).await? {
        return Ok(check);
    }
    let class = near.other("builtins:type").part_of("", [usual]).await?;
    let check = class
        .part_of("", [Object::name(&here("ssl.PROTOCOL_TLS_CLIENT"))])
        .await?;
    check.call::<()>("load_default_certs", ()).await?;
    let own: Value = near
        .function(&here("os.environ.get"), ("SSL_CERT_FILE", ""))
        .await?;
    let own = strip(own.as_str().unwrap_or_default()).to_owned();
    if !own.is_empty()
        && tokio::fs::metadata(&own)
            .await
            .is_ok_and(|file| file.is_file())
    {
        let named = json!({"cafile": own});
        check
            .call_named::<()>("load_verify_locations", (), named)
            .await?;
    }
    let inner = check.child("_ctx").await?;
    let inner = inner.as_ref().unwrap_or(&check);
    inner.call::<()>("set_ecdh_curve", ["X25519"]).await?;
    known.put("", &id, &check).await?;
    Ok(check)
}

/// The proxy for a client. An `https://` proxy has its own first message, so it needs the same check.
async fn proxy_with_check(call: &Call) -> Done<Value> {
    let as_given = json!(Object::argument("proxy_url"));
    let (Some(Value::String(proxy)), Some(check)) =
        (call.get("proxy_url"), Live::optional(call, "verify"))
    else {
        return Ok(as_given);
    };
    if !strip(&proxy).to_lowercase().starts_with("https://") {
        return Ok(as_given);
    }
    let all = json!([Object::name(&here("_CLASSIC_CONTEXTS.values"))]);
    let all = json!([nested("operator:call", &all)]);
    let all = check.other("builtins:list").part_of("", all).await?;
    for number in 0..all.length().await? {
        if let Some(classic) = all.item(number).await?
            && classic.same(&check).await?
        {
            let named = json!({"ssl_context": check});
            let proxy = check.other(&here("httpx.Proxy"));
            let proxy = proxy.part_of_named("", [&as_given], named).await?;
            return Ok(json!(proxy));
        }
    }
    Ok(as_given)
}

/// A number of the settings of the computer. A text that is no number does not count.
async fn number_in(near: &Live<'_>, name: &str, usual: Value) -> Done<Value> {
    let text: Value = near.function(&here("os.getenv"), (name, "")).await?;
    let text = strip(text.as_str().unwrap_or_default()).to_owned();
    if text.is_empty() {
        return Ok(usual);
    }
    let kind = if usual.is_f64() {
        "builtins:float"
    } else {
        "builtins:int"
    };
    match near.function(kind, [text]).await {
        Err(error) if error.is("builtins:ValueError") => Ok(usual),
        number => number,
    }
}

/// How many connections the library of the bot may have, and how long it may wait.
async fn limits_of_library(near: &Live<'_>) -> Done<Map<String, Value>> {
    let mut named = Map::new();
    for (field, name, usual) in [
        ("connection_pool_size", "POOL_SIZE", json!(512)),
        ("pool_timeout", "POOL_TIMEOUT", json!(8.0)),
        ("connect_timeout", "CONNECT_TIMEOUT", json!(10.0)),
        ("read_timeout", "READ_TIMEOUT", json!(20.0)),
        ("write_timeout", "WRITE_TIMEOUT", json!(20.0)),
    ] {
        let name = format!("HERMES_TELEGRAM_HTTP_{name}");
        named.insert(field.to_owned(), number_in(near, &name, usual).await?);
    }
    named.insert("media_write_timeout".to_owned(), 60.0.into());
    Ok(named)
}

/// Makes the two clients of the bot: one for the questions to Telegram, and one that waits for new messages.
async fn clients(call: &Call) -> Done<Value> {
    let near = Live::argument(call, "request_cls");
    let check = match Live::optional(call, "verify") {
        Some(check) => check,
        None => {
            near.other(&here("platform_ssl_context"))
                .part_of("", ())
                .await?
        }
    };
    let library = limits_of_library(&near).await?;
    let has_proxy = call
        .get::<Value>("proxy_url")
        .is_some_and(|proxy| is_true(&proxy));
    let addresses = if has_proxy {
        Vec::new()
    } else {
        let all: Vec<String> = call.get("fallback_ips").ok_or_else(for_python)?;
        let seeds: Vec<String> = call.need(SEEDS).ok_or_else(for_python)?;
        let most = call.need(MOST).ok_or_else(for_python)?;
        capped(&all, &seeds, most)
    };
    let usual = near.other("gateway.platforms._http_client_limits:platform_httpx_limits");
    let (mut general, mut updates) = (None, None);
    if let Some(usual) = usual.make("", ()).await? {
        let limits = near.other(&here("httpx.Limits"));
        let life: Value = usual.field("keepalive_expiry").await?;
        let named = json!({
            "max_connections": library["connection_pool_size"], "keepalive_expiry": life,
            "max_keepalive_connections": usual.field::<Value>("max_keepalive_connections").await?,
        });
        let wished = limits.part_of_named("", (), named).await?;
        let paths = json!({"paths": addresses.len() + 1});
        let bounded = near.other(&here("fd_bounded_limits"));
        let bounded = bounded.part_of_named("", [wished], paths).await?;
        let named = json!({
            "max_connections": bounded.field::<Value>("max_connections").await?, "keepalive_expiry": life,
            "max_keepalive_connections": nested(&here("getupdates_keepalive_connections"), &json!([])),
        });
        updates = Some(limits.part_of_named("", (), named).await?);
        general = Some(bounded);
    }
    let proxy = nested(
        &here("classic_proxy"),
        &json!([Object::argument("proxy_url"), check]),
    );
    let way = json!({
        "socket_options": nested(&here("tcp_keepalive_socket_options"), &json!([])), "verify": check,
        "connect_budget": Object::name(&here("_WALK_CONNECT_BUDGET_S")), "proxy": proxy,
    });
    let mut both = Vec::new();
    for limits in [general, updates] {
        let (mut way, mut client) = (way.clone(), json!({"verify": check}));
        if let Some(limits) = &limits {
            way["limits"] = json!(limits);
            client["limits"] = json!(limits);
        }
        let transport = near.other(&here("TelegramFallbackTransport"));
        let transport = transport.part_of_named("", [&addresses], way).await?;
        if addresses.is_empty() {
            // Hermes chose the proxy before. The client must not look for another one.
            client["mounts"] = json!({"all://": transport});
            client["trust_env"] = false.into();
        } else {
            client["transport"] = json!(transport);
        }
        let mut named = library.clone();
        if has_proxy {
            named.insert("proxy".to_owned(), json!(Object::argument("proxy_url")));
        }
        named.insert("httpx_kwargs".to_owned(), client);
        both.push(near.part_of_named("", (), named.into()).await?);
    }
    Ok(json!(Tuple { items: both }))
}

/// Asks one name server over HTTPS for the addresses of Telegram.
async fn ask_server(client: &Live<'_>, server: &Value) -> Done<Vec<String>> {
    let mut headers = server["headers"].as_object().cloned().unwrap_or_default();
    // An answer in a small form could be very large, so the server must send it as it is.
    headers.insert("Accept-Encoding".to_owned(), "identity".into());
    let most = client.other(&here("_DOH_MAX_BODY_BYTES"));
    let most: usize = most.field("").await?;
    let named = json!({"params": server["params"], "headers": headers});
    let answer = client
        .open("stream", ("GET", &server["url"]), named)
        .await?;
    let object = answer.object()?;
    let read = async {
        object.call::<()>("raise_for_status", ()).await?;
        let parts = object.part_of("aiter_raw", ()).await?;
        let mut body = Vec::new();
        loop {
            match parts.call::<Bytes>("__anext__", ()).await {
                Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(body),
                part => body.extend(part?.0),
            }
            if body.len() > most {
                let text = format!("DoH response exceeds {most} bytes");
                return Err(HermesError::new("builtins:ValueError", text));
            }
        }
    };
    let body = answer.leave(read.await).await?;
    let wrong = |text: &str| HermesError::new("builtins:ValueError", text);
    let body: Value = serde_json::from_slice(&body).map_err(|error| wrong(&error.to_string()))?;
    let body = body.as_object().ok_or_else(|| wrong("no object"))?;
    let Some(answers) = body.get("Answer") else {
        return Ok(Vec::new());
    };
    let mut addresses = Vec::new();
    for answer in answers.as_array().ok_or_else(|| wrong("no list"))? {
        let answer = answer.as_object().ok_or_else(|| wrong("no object"))?;
        // Kind 1 is an IPv4 address.
        if answer.get("type").and_then(Value::as_f64) != Some(1.0) {
            continue;
        }
        let text = answer.get("data").map_or(Some(""), Value::as_str);
        let text = strip(text.ok_or_else(|| wrong("no text"))?);
        if address_of(text).is_some() {
            addresses.push(text.to_owned());
        }
    }
    Ok(addresses)
}

/// Asks the name servers of Google and Cloudflare for the addresses of Telegram.
async fn discover(call: &Call) -> Done<Vec<String>> {
    let near = Live::name(call, MODULE);
    let check = match Live::optional(call, "verify") {
        Some(check) => check,
        None => {
            near.other(&here("platform_ssl_context"))
                .part_of("", ())
                .await?
        }
    };
    let limit: f64 = near.other(&here("_DOH_TIMEOUT")).field("").await?;
    let time = nested(&here("httpx.Timeout"), &json!([limit]));
    let named = json!({"timeout": time, "verify": check});
    let client = near.other(&here("httpx.AsyncClient"));
    let client = client.open("", (), named).await?;
    let object = client.object()?;
    let ask = async {
        let look = Object::name(&here("_resolve_system_dns"));
        let own = near.other("asyncio:to_thread").later("", [look]).await?;
        let own = start(&near, own).await?;
        let servers: Vec<Value> = near.other(&here("_DOH_PROVIDERS")).field("").await?;
        let mut questions = Vec::new();
        for server in servers {
            let question = near.other(&here("_query_doh_provider"));
            questions.extend(question.later("", (&object, server)).await?);
        }
        let named = json!({"return_exceptions": true});
        let all = near.other("asyncio:gather");
        let answers: Vec<Vec<String>> = all.call_named("", questions, named).await?;
        Ok((own, answers))
    };
    let (own, answers) = client.leave(ask.await).await?;
    // The name server of the computer can hang for minutes, and only the log needs its answer.
    let own = near.function::<Value>("asyncio:wait_for", (own, limit));
    let own = if let Ok(own) = caught(own.await)? {
        serde_json::from_value::<Set<String>>(own).map_or_else(|_| Vec::new(), |own| own.items)
    } else {
        tracing::debug!("System-DNS resolution for {HOST} did not complete in time");
        Vec::new()
    };
    let seeds: Vec<String> = call.need(SEEDS).ok_or_else(for_python)?;
    let found = once(answers.into_iter().flatten());
    let found = public(found.iter().map(String::as_str));
    if found.is_empty() {
        let own = if own.is_empty() {
            "unknown".to_owned()
        } else {
            own.join(", ")
        };
        tracing::info!(
            "DoH discovery yielded no usable IPs (system DNS: {own}); using seed fallback IPs {}",
            seeds.join(", ")
        );
        return Ok(seeds);
    }
    let all = once(found.into_iter().chain(seeds));
    let shown = all.join(", ");
    tracing::debug!("Discovered Telegram fallback IPs via DoH; effective fallback pool: {shown}");
    Ok(all)
}

/// The addresses of an own server for the library, which puts the token directly after them.
async fn own_server(near: &Live<'_>, extra: &Value) -> Done<Map<String, Value>> {
    let mut named = Map::new();
    let filled = |name: &str| extra.get(name).filter(|value| is_true(value));
    let Some(server) = filled("base_url") else {
        return Ok(named);
    };
    let files = filled("base_file_url").unwrap_or(server);
    for (field, address, end) in [
        ("base_url", server, "/bot"),
        ("base_file_url", files, "/file/bot"),
    ] {
        let address = str_of(address);
        let address = strip(&address);
        let parts = near.other("urllib.parse:urlsplit").part_of("", [address]);
        let path: String = parts.await?.field("path").await?;
        let whole = if matches!(path.as_str(), "" | "/") {
            format!("{}{end}", address.trim_end_matches('/'))
        } else {
            address.to_owned()
        };
        named.insert(field.to_owned(), whole.into());
    }
    Ok(named)
}

/// The same request to an address. The server and its certificate still see the name.
pub(super) async fn to_address<'a>(request: &Live<'a>, address: &str) -> Done<Live<'a>> {
    let host: Value = request.field("url.host").await?;
    let host = host
        .as_str()
        .filter(|host| !host.is_empty())
        .unwrap_or(HOST);
    let named = json!({"host": address});
    let url = request.part_of_named("url.copy_with", (), named).await?;
    let headers = request.part_of("headers.copy", ()).await?;
    headers.call::<()>("__setitem__", ("host", host)).await?;
    let more = request.other("builtins:dict");
    let more = more.part_of_named(
        "",
        [request.part("extensions").await?],
        json!({"sni_hostname": host}),
    );
    let named = json!({"url": url, "headers": headers, "extensions": more.await?});
    again(request, named).await
}

/// The same request with a shorter wait for the connection.
pub(super) async fn with_wait<'a>(request: &Live<'a>, wait: f64) -> Done<Live<'a>> {
    let limits = request.call::<Value>("extensions.get", ["timeout"]).await?;
    let Value::Object(mut limits) = limits else {
        return Ok(request.clone());
    };
    if !is_exact(&Value::Object(limits.clone())) {
        return Err(for_python());
    }
    let now = limits.get("connect").and_then(Value::as_f64);
    if now.is_some_and(|now| now <= wait) {
        return Ok(request.clone());
    }
    limits.insert("connect".to_owned(), wait.max(0.0).into());
    let more = request.other("builtins:dict");
    let more = more.part_of_named(
        "",
        [request.part("extensions").await?],
        json!({"timeout": limits}),
    );
    let named = json!({
        "url": request.part("url").await?, "headers": request.part("headers").await?, "extensions": more.await?,
    });
    again(request, named).await
}

async fn again<'a>(request: &Live<'a>, mut named: Value) -> Done<Live<'a>> {
    named["method"] = request.field("method").await?;
    named["stream"] = json!(request.part("stream").await?);
    let class = request.other(&here("httpx.Request"));
    class.part_of_named("", (), named).await
}

/// The IPv4 addresses that the computer itself finds for the name of the server.
async fn system_addresses(near: &Live<'_>) -> Done<Vec<String>> {
    let kind = Object::name(&here("socket.AF_INET"));
    let found = near.function::<Vec<Value>>(&here("socket.getaddrinfo"), (HOST, 443, kind));
    let Ok(found) = caught(found.await)? else {
        return Ok(Vec::new());
    };
    let first = |row: &Value| Some(str_of(members(members(row)?.get(4)?)?.first()?));
    let all: Option<Vec<String>> = found.iter().map(first).collect();
    Ok(once(all.unwrap_or_default()))
}

/// These functions also do the work of `plugins.platforms.telegram.telegram_network:_env_number` of Hermes.
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.telegram_network:_describe_transport_error",
        |call| async {
            let near = Live::argument(call, "error");
            let text = nested("builtins:repr", &json!([near]));
            let hide = near.other("agent.redact:redact_sensitive_text");
            let shown = hide.call_named::<Value>("", [text], json!({"force": true}));
            match caught(shown.await)? {
                Ok(shown) => Ok(shown),
                Err(_) => near.field("__class__.__name__").await,
            }
        }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_network:_warn_walk_failed",
        &[],
        |call, reason: String, failures: Vec<Tuple<(String, String)>>| {
            let shown = failures.into_iter().map(
                |Tuple {
                     items: (path, failure),
                 }| format!("{path} ({failure})"),
            );
            let shown: Vec<String> = shown.collect();
            tracing::warn!("[Telegram] Telegram API {reason}: {}", shown.join("; "));
        }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_network:tcp_keepalive_socket_options",
        &[
            "socket:SOL_SOCKET",
            "socket:SO_KEEPALIVE",
            "socket:IPPROTO_TCP",
            "socket:TCP_KEEPIDLE",
            "socket:TCP_KEEPALIVE",
            "socket:TCP_KEEPINTVL",
            "socket:TCP_KEEPCNT",
        ],
        |call| {
            // A connection that broke without a word must end. Else the bot waits for new messages without an end.
            let get = |name: &str| call.need::<i64>(name);
            let level = get("socket:IPPROTO_TCP")?;
            let idle = get("socket:TCP_KEEPIDLE")
                .filter(|name| *name != 0)
                .or_else(|| get("socket:TCP_KEEPALIVE"));
            let more = [
                (idle, 30),
                (get("socket:TCP_KEEPINTVL"), 10),
                (get("socket:TCP_KEEPCNT"), 3),
            ];
            let more = more
                .into_iter()
                .filter_map(|(name, value)| Some((level, name?, value)));
            let first = (get("socket:SOL_SOCKET")?, get("socket:SO_KEEPALIVE")?, 1);
            Some(
                [first]
                    .into_iter()
                    .chain(more)
                    .map(|items| Tuple { items })
                    .collect::<Vec<_>>(),
            )
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:ptb_request_kwargs",
        |call| async { limits_of_library(&Live::name(call, MODULE)).await }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_network:getupdates_keepalive_connections",
        &[":sys.platform"],
        |call| {
            // Windows can give a closed connection to the next question, and then the bot hears nothing.
            i64::from(call.need::<String>(":sys.platform")? != "win32")
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:build_ptb_requests",
        &[SEEDS, MOST],
        |call| async { clients(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:proxy_target_hosts",
        |call, base_url: Value, fallback_ips: Vec<Value>| async {
            if is_true(&base_url) {
                targets(&Live::name(call, MODULE), &str_of(&base_url), fallback_ips).await
            } else {
                Ok([Value::from(HOST)]
                    .into_iter()
                    .chain(fallback_ips)
                    .collect())
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:telegram_verify",
        |call| async { check_of(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:classic_proxy",
        |call| async { proxy_with_check(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:_classic_key_exchange_context",
        |call| async { classic_check(&Live::name(call, MODULE)).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:_resolve_proxy_url",
        |call| async {
            let named = json!({"target_hosts": Object::argument("target_hosts")});
            let find = Live::name(call, "gateway.platforms.base:resolve_proxy_url");
            find.make_named("", ["TELEGRAM_PROXY"], named).await
        }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_network:_normalize_fallback_ips",
        &[],
        |call, values: Vec<String>| public(values.iter().map(String::as_str))
    ),
    plain!(
        "plugins.platforms.telegram.telegram_network:_cap_fallback_ips",
        &[SEEDS, MOST],
        |call, values: Vec<String>| capped(
            &values,
            &call.need::<Vec<String>>(SEEDS)?,
            call.need(MOST)?
        )
    ),
    plain!(
        "plugins.platforms.telegram.telegram_network:parse_fallback_ip_env",
        &[],
        |call, value: Option<String>| public(value.unwrap_or_default().split(','))
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:_resolve_system_dns",
        |call| async {
            let items = system_addresses(&Live::name(call, MODULE)).await?;
            Ok::<_, HermesError>(Set {
                items,
                is_frozen: false,
            })
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:_query_doh_provider",
        |call, provider: Value| async {
            match caught(ask_server(&Live::argument(call, "client"), &provider).await)? {
                Ok(addresses) => Ok::<_, HermesError>(addresses),
                Err(error) => {
                    tracing::debug!("DoH query to {} failed: {error}", str_of(&provider["url"]));
                    Ok(Vec::new())
                }
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:discover_fallback_ips",
        &[SEEDS],
        |call| async { discover(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:_rewrite_request_for_ip",
        |call, ip: String| async { to_address(&Live::argument(call, "request"), &ip).await }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:_request_with_connect_budget",
        |call, connect_budget: f64| async {
            with_wait(&Live::argument(call, "request"), connect_budget).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:_is_retryable_connect_error",
        |call| async {
            let classes = NOT_SENT.map(here);
            Live::argument(call, "exc")
                .is_one_of(&classes.each_ref().map(String::as_str))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_network:bot_api_urls",
        |call, extra: Value| async { own_server(&Live::name(call, MODULE), &extra).await }
    ),
];
