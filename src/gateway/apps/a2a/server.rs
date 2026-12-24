//! The requests of other agents. The web server of Python has one thread for each connection.

use serde_json::{Value, json};

use super::{
    count,
    messages::{
        ERR_INVALID_PARAMS, ERR_METHOD_NOT_FOUND, ERR_PARSE, ERR_RATE_LIMITED, ERR_UNAUTHORIZED,
        ERR_UNTRUSTED_PEER, error_of,
    },
    protocol, security,
    security::Context,
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except},
    python::{json_dumps, str_of, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Bytes, Plain, Tuple, is_true},
    },
};

/// A method of the handler of one connection.
macro_rules! handler {
    ($name:literal, |$own:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.a2a.adapter:A2ARequestHandler.", $name),
            |call $(, $param: $type)*| async move {
                let $own = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    handler!("adapter", |own| own.part("server.adapter")),
    handler!("parse_request", |own| may_go_on(own)),
    handler!("log_message", |own, format: String, args: Value| async {
        let args: Tuple<Vec<Value>> = serde_json::from_value(args).map_err(|_| for_python())?;
        let mut line = vec![Value::from(format!("A2A http: {format}"))];
        line.extend(args.items);
        own.other("plugins.platforms.a2a.adapter:logger")
            .call::<Value>("debug", line)
            .await
    }),
    handler!("_json", |own, code: u16, payload: Plain| async {
        answer(own, code, &payload.0).await
    }),
    handler!("_error", |own,
                        http_code: u16,
                        req_id: Plain,
                        code: i64,
                        message: String| async {
        answer(own, http_code, &error_of(&req_id.0, code, &message)).await
    }),
    handler!("_client_ip", |own| address_of(own)),
    handler!("_request_public_url", |own| async {
        let bot = own.part("adapter").await?;
        public_url(own, &bot).await
    }),
    handler!("do_GET", |own| get(own)),
    handler!("do_POST", |own| post(own)),
];

/// The largest request. A larger one could fill the memory.
const MOST_BYTES: i64 = 1_048_576;

/// The functions for the methods of the protocol. The second word is the name since version 1.0, and the others are
/// old names.
const METHODS: [&[&str]; 10] = [
    &["_rpc_message_send", "SendMessage", "message/send"],
    &[
        "_rpc_message_stream",
        "SendStreamingMessage",
        "message/stream",
    ],
    &["_rpc_tasks_get", "GetTask", "tasks/get"],
    &["_rpc_tasks_list", "ListTasks", "tasks/list"],
    &["_rpc_tasks_cancel", "CancelTask", "tasks/cancel"],
    &["_rpc_tasks_subscribe", "SubscribeToTask", "tasks/subscribe"],
    &[
        "_rpc_push_config_create",
        "CreateTaskPushNotificationConfig",
        "tasks/pushNotificationConfig/create",
        "tasks/pushNotificationConfig/set",
        "tasks/pushNotification/set",
    ],
    &[
        "_rpc_push_config_get",
        "GetTaskPushNotificationConfig",
        "tasks/pushNotificationConfig/get",
    ],
    &[
        "_rpc_push_config_list",
        "ListTaskPushNotificationConfigs",
        "tasks/pushNotificationConfig/list",
    ],
    &[
        "_rpc_push_config_delete",
        "DeleteTaskPushNotificationConfig",
        "tasks/pushNotificationConfig/delete",
    ],
];

/// The function for a method, and whether the method has its new name.
fn function_of(method: &str) -> Option<(&'static str, bool)> {
    let mut rows = METHODS.iter().filter_map(|row| row.split_first());
    let (function, names) = rows.find(|(_, names)| names.contains(&method))?;
    Some((function, names.first() == Some(&method)))
}

async fn header(own: &Live<'_>, name: &str) -> Step<Option<String>> {
    own.call("headers.get", [name]).await
}

async fn answer(own: &Live<'_>, code: u16, payload: &Value) -> Step<()> {
    let body = json_dumps(payload).map_err(|_| for_python())?.into_bytes();
    own.call::<Value>("send_response", [code]).await?;
    for (name, value) in [
        ("Content-Type", "application/json"),
        ("Content-Length", &body.len().to_string()),
    ] {
        own.call::<Value>("send_header", (name, value)).await?;
    }
    own.call::<Value>("end_headers", ()).await?;
    own.call::<Value>("wfile.write", [Bytes(body)]).await?;
    Ok(())
}

async fn refuse(own: &Live<'_>, status: u16, code: i64, why: &str) -> Step<()> {
    own.call("_error", (status, Value::Null, code, why)).await
}

/// Reads the first lines of a request. Without a token, only a program of this user may go on, and no web page.
async fn may_go_on(own: &Live<'_>) -> Step<bool> {
    if !own
        .function("http.server:BaseHTTPRequestHandler.parse_request", [own])
        .await?
    {
        return Ok(false);
    }
    let bot = own.part("adapter").await?;
    if !Context::of_bot(&bot).await?.is_local() {
        return Ok(true);
    }
    let args = (
        header(own, "Host").await?,
        bot.field::<Value>("_public_url").await?,
    );
    if !security(own, "is_loopback_host_header")
        .call("", args)
        .await?
    {
        let why =
            "Host must be a loopback name or the A2A_PUBLIC_URL host (no A2A token configured)";
        refuse(own, 403, ERR_UNAUTHORIZED, why).await?;
        return Ok(false);
    }
    let ends: (Value, Value) = (
        own.field("client_address").await?,
        own.field("server.server_address").await?,
    );
    let refusal: Option<String> = security(own, "other_user_refusal").call("", ends).await?;
    if let Some(refusal) = &refusal {
        refuse(own, 403, ERR_UNAUTHORIZED, refusal).await?;
    }
    Ok(refusal.is_none())
}

/// The address of the other agent. An address of version 4 can come in the form of version 6.
async fn address_of(own: &Live<'_>) -> Step<String> {
    if !own
        .function::<bool>("operator:truth", [own.part("client_address").await?])
        .await?
    {
        return Ok(String::new());
    }
    let address: String = own.call("client_address.__getitem__", [0]).await?;
    let short = address
        .strip_prefix("::ffff:")
        .filter(|short| short.contains('.'));
    Ok(short.unwrap_or(&address).to_owned())
}

/// The address under which other computers know the bot. A server before this one tells it in a header.
async fn public_url(own: &Live<'_>, bot: &Live<'_>) -> Step<String> {
    let explicit: String = bot.field("_public_url").await?;
    if !explicit.is_empty() {
        return Ok(explicit);
    }
    let first = |text: String| strip(text.split(',').next().unwrap_or_default()).to_owned();
    let filled = |text: Option<String>| text.filter(|text| !text.is_empty());
    let host = match filled(header(own, "X-Forwarded-Host").await?) {
        Some(host) => host,
        None => header(own, "Host").await?.unwrap_or_default(),
    };
    let host = first(host);
    let scheme = filled(header(own, "X-Forwarded-Proto").await?);
    let scheme = first(scheme.unwrap_or_else(|| "http".to_owned()));
    Ok(if host.is_empty() {
        String::new()
    } else {
        format!("{scheme}://{host}/")
    })
}

async fn get(own: &Live<'_>) -> Step<()> {
    let bot = own.part("adapter").await?;
    let route: Value = bot
        .call("_route_for_path", [own.field::<Value>("path").await?])
        .await?;
    let agent = &route["agent"];
    let public = Some(public_url(own, &bot).await?).filter(|url| !url.is_empty());
    let path = text_of(route.get("subpath"));
    let payload = match path.trim_end_matches('/') {
        "/.well-known/agent.json" | "/.well-known/agent-card.json" => {
            let card = bot
                .part_of_named("_build_card", [&public], json!({"agent": agent}))
                .await?;
            return own.call("_json", (200, card)).await;
        }
        "/metrics" => protocol(own, "metrics").call("snapshot", ()).await?,
        "" | "/health" => {
            let name = agent.get("name").cloned().filter(is_true);
            let name = match name {
                Some(name) => name,
                None => bot.field("agent_name").await?,
            };
            let mut payload = json!({"status": "ok", "agent": name});
            // Everybody may see a card. The names of the profiles are only for an agent with a token.
            if Context::of_bot(&bot).await?.is_local() || who(own, &bot).await?.is_some() {
                let named = json!({"public_url": public});
                payload["served_agents"] =
                    bot.call_named("_served_agent_summary", (), named).await?;
            }
            payload
        }
        _ => {
            return own
                .call("_json", (404, json!({"error": "not found"})))
                .await;
        }
    };
    own.call("_json", (200, payload)).await
}

/// The name of the other agent, from its token or its address. The text of a request never says who sends it.
async fn who(own: &Live<'_>, bot: &Live<'_>) -> Step<Option<String>> {
    let args = (header(own, "Authorization").await?, address_of(own).await?);
    bot.call("_security_context.authenticate", args).await
}

async fn post(own: &Live<'_>) -> Step<()> {
    let bot = &own.part("adapter").await?;
    let Some(peer) = who(own, bot).await? else {
        return refuse(own, 401, ERR_UNAUTHORIZED, "unauthorized").await;
    };
    if Context::of_bot(bot).await?.is_local() {
        let headers = own.part("headers").await?;
        let refusal: Option<String> = security(own, "browser_post_refusal")
            .call("", [headers])
            .await?;
        if let Some(refusal) = refusal {
            return refuse(own, 403, ERR_UNAUTHORIZED, &refusal).await;
        }
    }
    let length = header(own, "Content-Length").await?;
    let length = length.map_or(Some(0), |length| whole_number(&length.into()));
    let length = match length {
        None => return refuse(own, 400, ERR_PARSE, "parse error").await,
        Some(..0) => return refuse(own, 400, ERR_PARSE, "invalid Content-Length").await,
        Some(length) if length > MOST_BYTES => {
            return refuse(own, 413, ERR_PARSE, "payload too large").await;
        }
        Some(length) => length,
    };
    let read = async {
        let text = if length == 0 {
            "{}".to_owned()
        } else {
            let bytes = own.part_of("rfile.read", [length]).await?;
            bytes.call("decode", ["utf-8"]).await?
        };
        own.other("json:loads").make("", [text]).await
    };
    let Ok(request) = except(read.await)? else {
        return refuse(own, 400, ERR_PARSE, "parse error").await;
    };
    let request = match request {
        Some(request) if request.is_one_of(&["builtins:dict"]).await? => request,
        _ => {
            return refuse(
                own,
                400,
                ERR_INVALID_PARAMS,
                "JSON-RPC request must be an object",
            )
            .await;
        }
    };
    dispatch(own, bot, &request, &peer).await
}

/// Checks a request and calls the function for its method.
async fn dispatch(own: &Live<'_>, bot: &Live<'_>, request: &Live<'_>, peer: &str) -> Step<()> {
    let id = request.make("get", ["id"]).await?;
    let method = str_of(&request.call::<Value>("get", ("method", "")).await?);
    let refuse = async |status: u16, code: i64, why: &str| {
        own.call::<()>("_error", (status, &id, code, why)).await
    };
    let params = match request.make("get", ["params"]).await? {
        Some(params) => params,
        None => own.other("builtins:dict").part_of("", ()).await?,
    };
    if !params.is_one_of(&["builtins:dict"]).await? {
        return refuse(200, ERR_INVALID_PARAMS, "params must be an object").await;
    }
    let path: Value = own.field("path").await?;
    let route: Value = bot.call("_route_for_request", (path, &params)).await?;
    let version = header(own, "A2A-Version").await?.unwrap_or_default();
    let version = strip(&version);
    // The first check that fails gives the answer. A refused request must not count for the limit.
    if !["", "1.0", "1.0.0"].contains(&version) {
        return refuse(
            200,
            ERR_INVALID_PARAMS,
            &format!("unsupported A2A-Version: {version}"),
        )
        .await;
    }
    let problem = text_of(route.get("error"));
    if !problem.is_empty() {
        return refuse(400, ERR_INVALID_PARAMS, &problem).await;
    }
    if !bot.call("_rate_limiter.allow", [peer]).await? {
        count(bot, "rate_limit_triggers", 1).await?;
        return refuse(429, ERR_RATE_LIMITED, "rate limit exceeded").await;
    }
    if !bot
        .call("_security_context.is_trusted_peer", [peer])
        .await?
    {
        return refuse(
            403,
            ERR_UNTRUSTED_PEER,
            &format!("peer '{peer}' not trusted"),
        )
        .await;
    }
    let Some((function, is_new)) = function_of(&method) else {
        return refuse(
            200,
            ERR_METHOD_NOT_FOUND,
            &format!("method not found: {method}"),
        )
        .await;
    };
    let mut named = json!({"agent": route["agent"]});
    let work = bot.part(function).await?;
    // A message reads and writes the files of its profile, and this thread does not know the profile.
    let scope = async || bot.part_of("_scope_ctx.copy", ()).await;
    match function {
        "_rpc_message_send" => {
            named["v1_response"] = is_new.into();
            let done = scope()
                .await?
                .part_of_named("run", (work, &id, &params, peer), named)
                .await?;
            own.call("_json", (200, done)).await
        }
        "_rpc_message_stream" => {
            scope()
                .await?
                .call_named("run", (work, own, &id, &params, peer), named)
                .await
        }
        "_rpc_tasks_subscribe" => {
            named["peer"] = peer.into();
            work.call_named("", (own, &id, &params), named).await
        }
        _ => {
            named["peer"] = peer.into();
            let done = work.part_of_named("", (&id, &params), named).await?;
            own.call("_json", (200, done)).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::function_of;

    #[test]
    fn a_method_has_a_new_and_old_names() {
        assert_eq!(function_of("GetTask"), Some(("_rpc_tasks_get", true)));
        assert_eq!(function_of("tasks/get"), Some(("_rpc_tasks_get", false)));
        assert_eq!(
            function_of("tasks/pushNotification/set"),
            Some(("_rpc_push_config_create", false))
        );
        assert_eq!(function_of("_rpc_tasks_get"), None);
        assert_eq!(function_of(""), None);
    }
}
