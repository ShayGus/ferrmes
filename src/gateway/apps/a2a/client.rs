//! The tools with which the agent of this bot asks other agents.

use serde_json::{Map, Value, json};

use super::{
    audit, count,
    messages::{INPUT_REQUIRED, count_in, inside, new_context, new_task, text_in, text_message},
    protocol, security,
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, is_a, read},
    python::{first_letters, is_printable, json_dumps, str_of, strip, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Bytes, Dict, Object, Plain, Tuple, is_true},
    },
};

/// The fields of an object of JSON.
type Fields = Map<String, Value>;

/// How long the bot waits for another agent, in seconds, when the settings do not say it.
const TIMEOUT: i64 = 120;

/// This many agents get a message at the same time.
const MOST_AT_ONCE: usize = 6;

/// A function of the file.
macro_rules! tool {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.a2a.tools:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, "builtins:str");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    tool!("_load_config", |any| async {
        let config: Value = any
            .function("hermes_cli.config:load_config_readonly", ())
            .await?;
        Ok(if is_true(&config) { config } else { json!({}) })
    }),
    tool!("_configured_peers", |any| peers(any)),
    plain!(
        "plugins.platforms.a2a.tools:_peer_from_entry",
        &[],
        |call, entry: Dict, extra: Dict| {
            let mut peer = peer_of(&entry.0)?;
            peer.extend(extra.0);
            peer
        }
    ),
    tool!("_resolve_peer", |any, agent: String| find(any, &agent)),
    plain!(
        "plugins.platforms.a2a.tools:_auth_header",
        &[],
        |call, auth: Value| login(&auth)
    ),
    tool!("_http_json", |any,
                         url: String,
                         timeout: Value,
                         method: String| async {
        let named = json!({"data": Object::argument("data"), "headers": Object::argument("headers"), "method": method});
        let request = any
            .other("urllib.request:Request")
            .part_of_named("", [url], named)
            .await?;
        let open = tools(any, "open_credentialed_url");
        let answer = open
            .open("", [request], json!({"timeout": timeout}))
            .await?;
        let read = async {
            let bytes = answer.object()?.part_of("read", ()).await?;
            let text: String = bytes.call("decode", ["utf-8"]).await?;
            any.other("json:loads").make("", [text]).await
        };
        let read = read.await;
        answer.leave(read).await
    }),
    tool!("_http_get_json", |any, url: String, timeout: Value| async {
        let args = (url, Object::argument("headers"), timeout, "GET");
        tools(any, "_http_json").make("", args).await
    }),
    tool!(
        "_http_post_json",
        |any, url: String, body: Plain, headers: Fields, timeout: Value| async {
            let version: Value = protocol(any, "PROTOCOL_VERSION").field("").await?;
            let mut all = Map::new();
            all.insert("Content-Type".to_owned(), "application/json".into());
            all.insert("A2A-Version".to_owned(), version);
            all.extend(headers);
            let body = json_dumps(&body.0).map_err(|_| for_python())?;
            let args = (url, all, timeout, "POST", Bytes(body.into_bytes()));
            tools(any, "_http_json").make("", args).await
        }
    ),
    tool!(
        "_fetch_card",
        |any, base_url: Value, timeout: Value| async {
            origin(any, &base_url).await?;
            let base = text_of(Some(&base_url));
            let base = base.trim_end_matches('/');
            let get = async |path: &str| {
                let args = (
                    format!("{base}/.well-known/{path}"),
                    Object::argument("headers"),
                    &timeout,
                );
                tools(any, "_http_get_json").make("", args).await
            };
            match get("agent-card.json").await {
                // The name of the file before version 0.3.
                Err(error) if status_of(any, &error).await? == Some(404) => get("agent.json").await,
                card => card,
            }
        }
    ),
    plain!(
        "plugins.platforms.a2a.tools:_select_jsonrpc_interface",
        &[],
        |call, card: Plain| Plain(way_of(&card.0).cloned().unwrap_or_default())
    ),
    tool!("_http_origin", |any, url: Value| async {
        let items = origin(any, &url).await?;
        Ok(Tuple { items })
    }),
    tool!("_rpc_endpoint", |any, base_url: Value, card: Plain| async {
        let items = endpoint(any, &base_url, &card.0).await?;
        Ok(Tuple { items })
    }),
    tool!("_rpc_url", |any, base_url: Value, card: Plain| async {
        let (url, _) = endpoint(any, &base_url, &card.0).await?;
        Ok(url)
    }),
    tool!("_send_task", |any,
                         agent_label: String,
                         peer: Fields,
                         message: String,
                         context_id: String| async {
        let items = send(any, &agent_label, &peer, &message, &context_id).await?;
        Ok(Tuple { items })
    }),
    plain!(
        "plugins.platforms.a2a.tools:_reply_text_from_result",
        &[],
        |call, result: Plain| reply_in(result.0)?
    ),
    tool!("a2a_discover", |any, args: Fields| discover(any, &args)),
    tool!("a2a_call", |any, args: Fields| ask(any, &args)),
    tool!("a2a_list", |any| list(any)),
    tool!("a2a_history", |any, args: Fields| history(any, &args)),
    tool!(
        "_match_peers_by_capability",
        |any, capability: String| async {
            let peers = peers_with(any, &capability).await?;
            Ok(Vec::from_iter(
                peers.into_iter().map(|items| Tuple { items }),
            ))
        }
    ),
    tool!(
        "_call_peer_sync",
        |any, agent_name: String, peer_entry: Fields, message: String, context_id: String| {
            async {
                let ask = async {
                    let peer = peer_of(&peer_entry).ok_or_else(for_python)?;
                    let args = (&agent_name, peer, message, context_id);
                    tools(any, "_send_task").call("", args).await
                };
                let reply = match except(ask.await)? {
                    Ok(Tuple { items }) => {
                        let (reply, _, _): (String, Value, Value) = items;
                        Some(reply)
                            .filter(|reply| !reply.is_empty())
                            .unwrap_or_else(|| "(no reply)".to_owned())
                    }
                    Err(error) => format!("Error: {}", said(any, &error).await?),
                };
                Ok(Tuple {
                    items: (agent_name, reply),
                })
            }
        }
    ),
    tool!("a2a_orchestrate", |any, args: Fields| ask_all(any, &args)),
    plain!(
        "plugins.platforms.a2a.tools:_str",
        &[],
        |call, description: String| json!({"type": "string", "description": description})
    ),
    tool!("_a2a_tools_available", |any| is_used(any)),
    tool!("register_tools", |any| async {
        let all = tools(any, "_TOOLS");
        for name in all.function::<Vec<String>>("builtins:list", [&all]).await? {
            let row = all.part_of("__getitem__", [&name]).await?;
            let (description, properties): (Value, Value) =
                (row.value(1).await?, row.value(2).await?);
            let needed: Value = row.value(3).await?;
            let mut parameters = json!({"type": "object", "properties": properties});
            if is_true(&needed) {
                parameters["required"] = needed;
            }
            let named = json!({
                "name": name,
                "toolset": "a2a",
                "handler": row.item(0).await?,
                "description": description,
                "schema": {"name": name, "description": description, "parameters": parameters},
                "emoji": "\u{1f9e9}",
                "check_fn": tools(any, "_a2a_tools_available"),
            });
            any.given("ctx")
                .call_named::<Value>("register_tool", (), named)
                .await?;
        }
        Ok(())
    }),
];

/// A name of the file with the tools.
fn tools<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("plugins.platforms.a2a.tools:{name}"))
}

/// `str(error)`.
async fn said(any: &Live<'_>, error: &HermesError) -> Step<String> {
    any.function("builtins:str", [error]).await
}

/// The number of an answer that is an error of HTTP.
async fn status_of(any: &Live<'_>, error: &HermesError) -> Step<Option<i64>> {
    if is_a(any, error, &["urllib.error:HTTPError"]).await? {
        return Ok(error.field("code").as_i64());
    }
    Ok(None)
}

async fn config(any: &Live<'_>) -> Step<Fields> {
    let Dict(config) = tools(any, "_load_config").call("", ()).await?;
    Ok(config)
}

/// The other agents in the settings, by their names.
async fn peers(any: &Live<'_>) -> Step<Fields> {
    let mut config = config(any).await?;
    match config.shift_remove("a2a_agents") {
        Some(Value::Object(peers)) => Ok(peers),
        Some(peers) if is_true(&peers) => Err(for_python()),
        _ => Ok(Map::new()),
    }
}

/// `None` is a time that Python refuses with an error.
fn peer_of(entry: &Fields) -> Option<Fields> {
    let or = |name: &str, other: Value| entry.get(name).cloned().unwrap_or(other);
    let peer = json!({
        "url": or("url", "".into()),
        "auth": Some(or("auth", json!({}))).filter(is_true).unwrap_or_else(|| json!({})),
        "timeout": whole_number(&or("timeout", TIMEOUT.into()))?,
        "tenant": or("tenant", "".into()),
    });
    peer.as_object().cloned()
}

/// The agent with this name in the settings, or the one at this address.
async fn find(any: &Live<'_>, agent: &str) -> Step<Option<Fields>> {
    let known = if ["http://", "https://"]
        .iter()
        .any(|start| agent.starts_with(start))
    {
        json!({"url": agent, "auth": {}, "timeout": TIMEOUT, "capabilities": []})
    } else {
        let mut peers = peers(any).await?;
        let Some(entry) = peers.get_mut(agent).map(Value::take).filter(is_true) else {
            return Ok(None);
        };
        let entry = entry.as_object().ok_or_else(for_python)?;
        let mut peer = peer_of(entry).ok_or_else(for_python)?;
        let abilities = entry.get("capabilities").cloned().filter(is_true);
        peer.insert(
            "capabilities".to_owned(),
            abilities.unwrap_or_else(|| json!([])),
        );
        return Ok(Some(peer));
    };
    Ok(known.as_object().cloned())
}

fn login(auth: &Value) -> Value {
    let token = auth.get("token").filter(|token| is_true(token));
    match token.filter(|_| auth["type"] == "bearer") {
        Some(token) => json!({"Authorization": format!("Bearer {}", str_of(token))}),
        None => json!({}),
    }
}

/// The part of a card with the address for JSON-RPC.
fn way_of(card: &Value) -> Option<&Value> {
    let mut ways = card.get("supportedInterfaces")?.as_array()?.iter();
    ways.find(|way| way["protocolBinding"] == "JSONRPC" && way.get("url").is_some_and(is_true))
}

/// The scheme, the host and the port of an address. A login in the address is wrong, because the bot would send it.
async fn origin(any: &Live<'_>, url: &Value) -> Step<(String, String, u16)> {
    let wrong = |why: &str| HermesError::new("builtins:ValueError", why);
    // Python leaves some signs out of an address without a word.
    let is_clean = |url: &&str| {
        url.chars()
            .all(|letter| is_printable(letter) && letter != ' ')
    };
    let url = url
        .as_str()
        .filter(is_clean)
        .ok_or_else(|| wrong("Invalid A2A peer URL"))?;
    let parts = any
        .other("urllib.parse:urlsplit")
        .part_of("", [url])
        .await?;
    let names = [
        "scheme", "hostname", "port", "username", "password", "netloc",
    ];
    let Tuple { items } = read(&parts, &names).await?;
    let (scheme, host, port, user, password, place): (
        String,
        Option<String>,
        Option<u16>,
        Value,
        Value,
        String,
    ) = items;
    let scheme = scheme.to_lowercase();
    let host = host
        .unwrap_or_default()
        .to_lowercase()
        .trim_end_matches('.')
        .to_owned();
    let usual = match scheme.as_str() {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    };
    let is_right =
        !host.is_empty() && user.is_null() && password.is_null() && !place.ends_with(':');
    let usual = usual.filter(|_| is_right);
    let usual = usual.ok_or_else(|| wrong("Expected a valid HTTP(S) peer URL without userinfo"))?;
    Ok((scheme, host, port.unwrap_or(usual)))
}

/// The address for requests and the key of the agent there. Both come from the card, but only when its address is on
/// the same server. Else a wrong card could send the messages and the token to another server.
async fn endpoint(any: &Live<'_>, base: &Value, card: &Value) -> Step<(String, String)> {
    let own = origin(any, base).await?;
    let base = text_of(Some(base));
    let way = way_of(card);
    let Some(address) = way
        .unwrap_or(card)
        .get("url")
        .filter(|address| is_true(address))
    else {
        return Ok((base.trim_end_matches('/').to_owned(), String::new()));
    };
    let compare = async {
        if origin(any, address).await? != own {
            return Ok(None);
        }
        let split = any.other("urllib.parse:urlsplit");
        // The name in the settings stays, because a point at its end can change the way through a proxy.
        let place: String = split.part_of("", [&base]).await?.field("netloc").await?;
        let parts = split.part_of("", [address]).await?;
        let parts = parts
            .part_of_named("_replace", (), json!({"netloc": place, "fragment": ""}))
            .await?;
        parts.call::<String>("geturl", ()).await.map(Some)
    };
    match compare.await {
        Ok(Some(url)) => return Ok((url, text_of(way.and_then(|way| way.get("tenant"))))),
        Err(error) if !is_a(any, &error, &["builtins:ValueError"]).await? => return Err(error),
        _ => {}
    }
    tracing::warn!("a2a: invalid or cross-origin card RPC URL; using base URL instead");
    Ok((base, String::new()))
}

/// Sends a message to another agent. It gives the answer, the conversation and the state.
async fn send(
    any: &Live<'_>,
    name: &str,
    peer: &Fields,
    message: &str,
    context: &str,
) -> Step<(String, Value, Value)> {
    let wrong = |why: String| HermesError::new("builtins:ValueError", why);
    let base = peer.get("url").cloned().unwrap_or_else(|| "".into());
    let headers = tools(any, "_auth_header");
    let headers: Value = headers
        .call("", [peer.get("auth").cloned().unwrap_or_else(|| json!({}))])
        .await?;
    let timeout = peer
        .get("timeout")
        .map_or(Some(TIMEOUT), whole_number)
        .ok_or_else(for_python)?;
    // The card only tells the address for requests, so the bot goes on without it.
    let card = tools(any, "_fetch_card")
        .call("", (&base, &headers, timeout.min(30)))
        .await;
    let Plain(card) = except(card)?.unwrap_or_default();
    // But when the owner wants a signature, no card is a wrong card too.
    let check: Tuple<(bool, String)> = security(any, "verify_peer_card")
        .call("", [Plain(card.clone())])
        .await?;
    if let (false, why) = check.items {
        return Err(wrong(format!("Peer '{name}' Agent Card rejected: {why}")));
    }
    let context = if context.is_empty() {
        new_context()
    } else {
        context.to_owned()
    };
    let safe: String = security(any, "redact_outbound").call("", [message]).await?;
    let id = new_task();
    let mut params = json!({"message": text_message("ROLE_USER", &safe, &context.as_str().into())});
    let endpoint: Tuple<(String, String)> = tools(any, "_rpc_endpoint")
        .call("", (&base, Plain(card)))
        .await?;
    let (url, tenant) = endpoint.items;
    let tenant = if tenant.is_empty() {
        text_of(peer.get("tenant"))
    } else {
        tenant
    };
    if !tenant.is_empty() {
        params["tenant"] = tenant.into();
    }
    audit(any, "outbound", name, &id, &safe).await?;
    protocol(any, "persist_message")
        .call::<Value>("", (&context, "user", &safe, &id))
        .await?;
    count(any, "outbound_total", 1).await?;
    let body = json!({"jsonrpc": "2.0", "id": id, "method": "SendMessage", "params": params});
    let args = (url, body, headers, timeout);
    let Plain(mut answer) = tools(any, "_http_post_json").call("", args).await?;
    if let Some(error) = answer.get("error") {
        let why = str_of(error.get("message").unwrap_or(error));
        return Err(wrong(format!("Peer '{name}' returned an error: {why}")));
    }
    let result = answer
        .get_mut("result")
        .map_or_else(|| json!({}), Value::take);
    let result = inside(result);
    let context = result
        .get("contextId")
        .cloned()
        .unwrap_or_else(|| context.into());
    let state = result.get("status").and_then(|status| status.get("state"));
    let state = state.cloned().unwrap_or_else(|| "".into());
    let reply = reply_in(result).ok_or_else(for_python)?;
    protocol(any, "persist_message")
        .call::<Value>("", (&context, "agent", &reply, &id))
        .await?;
    count(any, "inbound_total", 1).await?;
    Ok((reply, context, state))
}

/// The text of an answer: the first result of the task, or else the message with its state.
fn reply_in(result: Value) -> Option<String> {
    let result = inside(result);
    if !result.is_object() {
        return Some(str_of(&result));
    }
    let results = result.get("artifacts").and_then(Value::as_array);
    for part in results.into_iter().flatten() {
        let text = text_in(part)?;
        if !text.is_empty() {
            return Some(text);
        }
    }
    let message = result
        .get("status")
        .and_then(|status| status.get("message"));
    text_in(
        message
            .filter(|message| is_true(message))
            .unwrap_or(&result),
    )
}

/// The first of these arguments with a text. Models sometimes use another name for one.
fn first(args: &Fields, names: &[&str]) -> String {
    let texts = names.iter().map(|name| text_of(args.get(*name)));
    let text = texts
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or_default();
    strip(&text).to_owned()
}

/// What another agent can do, from its card.
async fn discover(any: &Live<'_>, args: &Fields) -> Step<String> {
    let url = first(args, &["url"]);
    if url.is_empty() {
        return Ok("Error: 'url' is required (e.g. http://localhost:9999).".to_owned());
    }
    let card = tools(any, "_fetch_card")
        .call("", (&url, json!({}), TIMEOUT))
        .await;
    let Plain(card) = match except(card)? {
        Ok(card) => card,
        Err(error) => {
            return Ok(match status_of(any, &error).await? {
                Some(status) => format!("Error: discovery failed — HTTP {status} from {url}."),
                None => format!(
                    "Error: could not reach {url} — {}.",
                    said(any, &error).await?
                ),
            });
        }
    };
    let check: Tuple<(bool, String)> = security(any, "verify_peer_card")
        .call("", [Plain(card.clone())])
        .await?;
    if let (false, why) = check.items {
        return Ok(format!(
            "Error: refusing the Agent Card at {url} — {why}. Its endpoints and skills are not shown."
        ));
    }
    let word =
        |on: &Value, name: &str, other: &str| on.get(name).map_or_else(|| other.to_owned(), str_of);
    let list = |name: &str| {
        card.get(name)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let can = |name: &str| {
        let is_on = card
            .get("capabilities")
            .and_then(|can| can.get(name))
            .is_some_and(is_true);
        if is_on { "True" } else { "False" }
    };
    let ways = list("supportedInterfaces");
    let ways = ways.iter().filter(|way| way.is_object());
    let ways = ways.map(|way| {
        format!(
            "{} v{}",
            word(way, "protocolBinding", "?"),
            word(way, "protocolVersion", "?")
        )
    });
    let mut ways = ways.collect::<Vec<_>>().join(", ");
    if ways.is_empty() {
        ways = format!("v{} (pre-1.0 card)", word(&card, "protocolVersion", "?"));
    }
    let needs_login = if card.get("security").is_some_and(is_true) {
        "yes"
    } else {
        "no"
    };
    let skills = list("skills");
    let mut lines = vec![
        format!("Agent: {}", word(&card, "name", "?")),
        format!("Description: {}", word(&card, "description", "")),
        format!(
            "URL: {}",
            tools(any, "_rpc_url")
                .call::<String>("", (&url, Plain(card.clone())))
                .await?
        ),
        format!("Protocol: {ways}"),
        format!(
            "Streaming: {}  Push: {}  Auth required: {needs_login}",
            can("streaming"),
            can("pushNotifications")
        ),
        format!("Skills ({}):", skills.len()),
    ];
    lines.extend(skills.iter().take(20).map(|skill| {
        let name = skill
            .get("name")
            .or_else(|| skill.get("id"))
            .map_or_else(|| "?".to_owned(), str_of);
        format!("  - {name}: {}", word(skill, "description", ""))
    }));
    Ok(lines.join("\n"))
}

/// Sends a task to one agent.
async fn ask(any: &Live<'_>, args: &Fields) -> Step<String> {
    let agent = first(args, &["agent", "agent_name", "name"]);
    let message = first(args, &["message", "text", "task"]);
    let context = first(args, &["context_id", "contextId"]);
    if agent.is_empty() || message.is_empty() {
        return Ok("Error: both 'agent' and 'message' are required.".to_owned());
    }
    let peer: Option<Fields> = tools(any, "_resolve_peer").call("", [&agent]).await?;
    let Some(peer) = peer.filter(|peer| peer.get("url").is_some_and(is_true)) else {
        return Ok(format!(
            "Error: unknown agent '{agent}'. Configure it under 'a2a_agents' in config.yaml or pass a full \
             http(s):// URL."
        ));
    };
    let reply = tools(any, "_send_task")
        .call("", (&agent, peer, message, context))
        .await;
    let Tuple { items } = match except(reply)? {
        Ok(reply) => reply,
        Err(error) => {
            if let Some(status) = status_of(any, &error).await? {
                return Ok(match status {
                    401 | 403 => {
                        format!(
                            "Error: peer '{agent}' rejected auth (HTTP {status}). Check the configured token."
                        )
                    }
                    429 => {
                        format!("Error: peer '{agent}' rate limited us (HTTP 429). Retry later.")
                    }
                    _ => format!("Error: call to '{agent}' failed — HTTP {status}."),
                });
            }
            let text = said(any, &error).await?;
            return Ok(if is_a(any, &error, &["builtins:ValueError"]).await? {
                text
            } else {
                format!("Error: call to '{agent}' failed — {text}.")
            });
        }
    };
    let (reply, context, state): (String, Value, Value) = items;
    let (context, state) = (str_of(&context), text_of(Some(&state)));
    let short = state
        .replace("TASK_STATE_", "")
        .replace('_', "-")
        .to_lowercase();
    let short = if state.is_empty() {
        String::new()
    } else {
        format!(" · {short}")
    };
    let mut text = format!("[{agent} · context {context}{short}]\n");
    text.push_str(if reply.is_empty() {
        "(no text reply)"
    } else {
        &reply
    });
    if state == INPUT_REQUIRED {
        text +=
            "\n\n(The peer needs more input — answer by calling a2a_call again with context_id '";
        text += &context;
        text += "'.)";
    }
    Ok(text)
}

/// The agents in the settings, the saved conversations and the numbers.
async fn list(any: &Live<'_>) -> Step<String> {
    let peers: Fields = tools(any, "_configured_peers").call("", ()).await?;
    let mut lines = Vec::new();
    if peers.is_empty() {
        lines.push("No peers configured. Add them under 'a2a_agents' in config.yaml.".to_owned());
    } else {
        lines.push(format!("Configured peers ({}):", peers.len()));
    }
    for (name, entry) in &peers {
        let url = entry.get("url").map_or_else(|| "?".to_owned(), str_of);
        let login = entry.get("auth").and_then(|auth| auth.get("type"));
        let login = login.map_or_else(|| "none".to_owned(), str_of);
        let abilities = entry
            .get("capabilities")
            .filter(|abilities| is_true(abilities));
        let abilities = match abilities {
            None => String::new(),
            Some(Value::Array(all)) => format!(
                " caps: {}",
                all.iter().map(str_of).collect::<Vec<_>>().join(", ")
            ),
            Some(_) => return Err(for_python()),
        };
        lines.push(format!("  - {name}: {url} (auth: {login}){abilities}"));
    }
    let talks: Vec<String> = protocol(any, "list_conversations").call("", ()).await?;
    if !talks.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "Persisted conversations ({}) — recall with a2a_history:",
            talks.len()
        ));
        lines.extend(talks.iter().take(25).map(|talk| format!("  - {talk}")));
    }
    let numbers: Fields = protocol(any, "metrics").call("snapshot", ()).await?;
    let number = |name: &str| numbers.get(name).map_or_default(str_of);
    lines.push(String::new());
    lines.push(format!(
        "Metrics: {} in / {} out, {} completed, {} failed, {} streams, {} push sent, {} anti-loop, {} rate-limited, \
         avg {}ms",
        number("inbound_total"),
        number("outbound_total"),
        number("tasks_completed"),
        number("tasks_failed"),
        number("streams_started"),
        number("push_sent"),
        number("anti_loop_triggers"),
        number("rate_limit_triggers"),
        number("avg_latency_ms"),
    ));
    Ok(lines.join("\n"))
}

/// The messages of a saved conversation.
async fn history(any: &Live<'_>, args: &Fields) -> Step<String> {
    let context = first(args, &["context_id", "contextId"]);
    if context.is_empty() {
        return Ok(
            "Error: 'context_id' is required (see a2a_list for known conversations).".to_owned(),
        );
    }
    let limit = json!({"limit": count_in(args.get("limit"), 50).clamp(1, 200)});
    let messages: Vec<Plain> = protocol(any, "load_conversation")
        .call_named("", [&context], limit)
        .await?;
    if messages.is_empty() {
        return Ok(format!(
            "No persisted conversation for context '{context}'."
        ));
    }
    let mut lines = vec![format!(
        "Conversation {context} (last {} messages):",
        messages.len()
    )];
    lines.extend(messages.iter().map(|Plain(message)| {
        let role = message.get("role").map_or_else(|| "?".to_owned(), str_of);
        let text = text_of(message.get("text"));
        let text = strip(&text);
        let short = first_letters(text, 1000);
        let mark = if short.len() < text.len() {
            " …[truncated]"
        } else {
            ""
        };
        format!("[{role}] {short}{mark}")
    }));
    Ok(lines.join("\n"))
}

/// The agents in the settings with this ability. `*` means all of them.
async fn peers_with(any: &Live<'_>, ability: &str) -> Step<Vec<(String, Value)>> {
    let mut peers = peers(any).await?;
    peers.retain(|_, entry| {
        let abilities = entry.get("capabilities").and_then(Value::as_array);
        ability == "*" || abilities.is_some_and(|all| all.iter().any(|other| other == ability))
    });
    Ok(peers.into_iter().collect())
}

/// Sends a task to all agents with an ability, at the same time.
async fn ask_all(any: &Live<'_>, args: &Fields) -> Step<String> {
    let ability = first(args, &["capability"]);
    let message = first(args, &["message", "task"]);
    let mode = Some(first(args, &["mode"]).to_lowercase());
    let mode = mode
        .filter(|mode| ["first", "best"].contains(&mode.as_str()))
        .unwrap_or_else(|| "all".to_owned());
    let context = first(args, &["context_id"]);
    if message.is_empty() {
        return Ok("Error: 'message' is required.".to_owned());
    }
    if ability.is_empty() {
        return Ok("Error: 'capability' is required (or use '*' for all peers).".to_owned());
    }
    let peers = peers_with(any, &ability).await?;
    if peers.is_empty() {
        return Ok(format!(
            "Error: no configured peers advertise capability '{ability}'."
        ));
    }
    let count = peers.len();
    let workers = json!({"max_workers": count.min(MOST_AT_ONCE)});
    let pool = any
        .other("concurrent.futures:ThreadPoolExecutor")
        .part_of_named("", (), workers)
        .await?;
    let work = async {
        let ask = tools(any, "_call_peer_sync");
        let mut works = Vec::new();
        for (name, entry) in &peers {
            works.push(
                pool.part_of("submit", (&ask, name, entry, &message, &context))
                    .await?,
            );
        }
        let ends = any
            .other("concurrent.futures:as_completed")
            .part_of("", [&works])
            .await?;
        let mut replies: Vec<(String, String)> = Vec::new();
        while let Some(end) = any
            .other("builtins:next")
            .later("", (&ends, Value::Null))
            .await?
        {
            // `_call_peer_sync` gives each error as a text.
            let reply: Tuple<(String, String)> = end.call("result", ()).await?;
            let is_good = !is_problem(&reply.items);
            replies.push(reply.items);
            if mode == "first" && is_good {
                for work in &works {
                    work.call::<bool>("cancel", ()).await?;
                }
                break;
            }
        }
        Ok(replies)
    };
    let mut replies = pool.hold("", work).await?;
    replies.sort_by(|(a, _), (b, _)| a.cmp(b));
    if mode == "all" {
        let head = format!("Orchestrated '{ability}' to {count} peer(s):");
        let lines = replies
            .iter()
            .map(|(name, reply)| format!("\n--- {name} ---\n{reply}"));
        return Ok([head]
            .into_iter()
            .chain(lines)
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let mut good = replies.iter().filter(|reply| !is_problem(reply));
    let chosen = if mode == "first" {
        good.next()
    } else {
        // Of two answers with the same length, the first one wins.
        good.rev().max_by_key(|(_, reply)| reply.chars().count())
    };
    if let Some((name, reply)) = chosen {
        return Ok(format!("[{mode}: {name}]\n{reply}"));
    }
    let lines = replies
        .iter()
        .map(|(name, reply)| format!("  {name}: {reply}"));
    let lines = ["All peers failed:".to_owned()].into_iter().chain(lines);
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

fn is_problem((_, reply): &(String, String)) -> bool {
    reply.starts_with("Error:")
}

/// Whether the owner uses A2A. Else the agent does not get the tools, because their text costs money in each request.
async fn is_used(any: &Live<'_>) -> Step<bool> {
    let config = except(config(any).await)?.unwrap_or_default();
    if config.get("a2a_agents").is_some_and(is_true) {
        return Ok(true);
    }
    let port = except(
        tools(any, "_get_scoped_secret")
            .call::<Value>("", ["A2A_PORT"])
            .await,
    )?;
    let app = config.get("platforms").and_then(|apps| apps.get("a2a"));
    Ok(port.is_ok_and(|port| {
        is_true(&port) || app.is_some_and(|app| app.get("enabled").is_some_and(is_true))
    }))
}
