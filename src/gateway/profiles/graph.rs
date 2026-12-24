//! The notifications of Microsoft Graph, for example about a meeting in Teams.
//!
//! Three things guard this door: the address of the sender, the size of the request, and a secret that Microsoft sends
//! back in each notification. The start of the listener and the way into the queue of a chat stay in Python.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Value, json};

use super::{
    http::{Halt, Made, ask, finish, is_a, made, or_python, part_of},
    secrets::secrets_match,
    served::{is_set, path},
};
use crate::gateway::{
    python::{
        NoValue, first_letters, is_true, json_dumps, json_dumps_pretty, parse, pattern, quoted,
        sorted, str_of, strip,
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Bytes, Object, Plain, PlainRef, Truth, Tuple, members},
    },
};

macro_rules! graph {
    ($name:literal) => {
        concat!("gateway.platforms.msgraph_webhook:", $name)
    };
}
macro_rules! door {
    ($name:literal) => {
        concat!(
            "gateway.platforms.msgraph_webhook:MSGraphWebhookAdapter.",
            $name
        )
    };
}

const LARGEST: &str = "_max_body_bytes";
const NETWORKS: &str = "_allowed_source_networks";
const SCHEDULER: &str = "_notification_scheduler";
const SEEN: &str = "_seen_receipts";
const SELECTED: &str = "_pipeline_selected";
const TOKEN: &str = "validationToken";
const VALUE_ERROR: &str = "builtins:ValueError";
const RUNNER: &str = "_runner";

pub(super) const RULES: &[Rule] = &[
    Rule::plain(graph!("_string_or_none"), &[], |call| {
        Some(json!(text(&call.get("value")?)).into())
    }),
    Rule::plain(graph!("_normalize_path"), &[], |call| {
        let path = Some(call.get::<Value>("path")?).filter(is_true);
        let path = path.as_ref().map_or_else(String::new, str_of);
        let path = strip(&path);
        Some(if path.starts_with('/') {
            path.into()
        } else {
            format!("/{path}").into()
        })
    }),
    Rule::flow(graph!("_parse_allowed_source_cidrs"), &[], |call| {
        Box::pin(async move { Some(Answer::result(networks(&call).await)) })
    }),
    Rule::plain(graph!("_prefix_match"), &[], |call| {
        let (resource, prefix): (String, String) = (call.get("resource")?, call.get("prefix")?);
        Some(is_below(&resource, &prefix).into())
    }),
    Rule::plain(graph!("_render_template"), &[], |call| {
        let Plain(values) = call.get("payload")?;
        Some(fill(&call.get::<String>("template")?, &values).into())
    }),
    Rule::flow(
        door!("_source_allowlist_required_but_missing"),
        &[],
        |call| Box::pin(async move { Some(Answer::result(is_open(&call).await)) }),
    ),
    Rule::flow(door!("connect"), &[], |call| {
        Box::pin(async move { Some(Answer::result(connect(&call).await)) })
    }),
    Rule::flow(door!("disconnect"), &[], |call| {
        Box::pin(async move { Some(Answer::result(disconnect(&call).await)) })
    }),
    Rule::plain(door!("send"), &[], |call| {
        let (chat, content): (String, String) = (call.get("chat_id")?, call.get("content")?);
        let count = content.chars().count();
        tracing::info!("[msgraph_webhook] Response for {chat} ({count} chars)");
        tracing::debug!("[msgraph_webhook] Response text for {chat}: {content}");
        let sent = json!({"success": true});
        Some(json!(Made::by(graph!("SendResult"), json!([]), sent)).into())
    }),
    Rule::plain(door!("get_chat_info"), &[], |call| {
        let chat: String = call.get("chat_id")?;
        Some(json!({"name": chat, "type": "webhook"}).into())
    }),
    Rule::flow(door!("_handle_health"), &[], |call| {
        Box::pin(async move { Some(Answer::result(health(&call).await)) })
    }),
    Rule::flow(door!("_handle_validation"), &[], |call| {
        Box::pin(async move { Some(Answer::result(validate(&call).await)) })
    }),
    Rule::flow(door!("_ingest_notification"), &[], |call| {
        Box::pin(async move { finish(take(&call).await) })
    }),
    Rule::flow(door!("_handle_notification"), &[], |call| {
        Box::pin(async move { Some(Answer::result(notify(&call).await)) })
    }),
    Rule::flow(door!("_read_notifications"), &[], |call| {
        Box::pin(async move { finish(read(&call).await) })
    }),
    Rule::flow(door!("_source_ip_allowed"), &[], |call| {
        Box::pin(async move { Some(Answer::result(may_send(&call).await)) })
    }),
    Rule::plain(
        door!("_resource_accepted"),
        &["_accepted_resources"],
        |call| {
            let wanted: Vec<String> = call.need("_accepted_resources")?;
            Some(is_wanted(&call.get::<String>("resource")?, &wanted).into())
        },
    ),
    Rule::plain(door!("_verify_client_state"), &["_client_state"], |call| {
        let Plain(note) = call.get("notification")?;
        let given = note.get("clientState").and_then(text).unwrap_or_default();
        let expected: Option<String> = call.need("_client_state")?;
        let expected = expected.unwrap_or_default();
        Some(secrets_match(given.as_bytes(), expected.as_bytes()).into())
    }),
    Rule::flow(door!("_remember_receipt"), &[], |call| {
        Box::pin(async move { Some(Answer::result(remember(&call).await)) })
    }),
    Rule::flow(door!("_build_message_event"), &[], |call| {
        Box::pin(async move { finish(event(&call).await) })
    }),
    Rule::flow(door!("_render_prompt"), &[], |call| {
        Box::pin(async move { finish(prompt(&call).await) })
    }),
    Rule::flow(door!("_schedule_notification"), &[], |call| {
        Box::pin(async move { Some(Answer::result(schedule(&call).await)) })
    }),
    Rule::flow(door!("_pipeline_expected"), &[], |call| {
        Box::pin(async move { Some(Answer::result(has_pipeline(&call).await)) })
    }),
];

/// The text of a value without white space around it. An empty one is no text.
fn text(value: &Value) -> Option<String> {
    let text = (!value.is_null()).then(|| str_of(value))?;
    let text = strip(&text);
    (!text.is_empty()).then(|| text.to_owned())
}

/// The networks from which notifications may come. A text that is no network is left out.
async fn networks(call: &Call) -> Result<Value, HermesError> {
    let given: Value = call.get("raw").unwrap_or_default();
    let parts: Vec<String> = match (given.as_str(), members(&given)) {
        (Some(text), _) => text.split(',').map(str::to_owned).collect(),
        (None, Some(items)) => items.iter().map(str_of).collect(),
        (None, None) => Vec::new(),
    };
    let make = Live::name(call, "ipaddress:ip_network");
    let mut networks = Vec::new();
    for part in parts.iter().map(|part| strip(part)) {
        if part.is_empty() {
            continue;
        }
        let network = make.part_of_named("", [part], json!({"strict": false}));
        match network.await {
            Err(error) if is_value_error(call, &error).await => {
                let part = quoted(part);
                tracing::warn!(
                    "[msgraph_webhook] Ignoring invalid allowed_source_cidrs entry: {part}"
                );
            }
            network => networks.push(network?),
        }
    }
    Ok(json!(networks))
}

async fn is_value_error(call: &Call, error: &HermesError) -> bool {
    is_a(call, error, Object::name(VALUE_ERROR)).await
}

fn is_below(resource: &str, prefix: &str) -> bool {
    let rest = resource.strip_prefix(prefix);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether somebody wants the notifications of this resource. `*` at the end of a pattern means all below it.
fn is_wanted(resource: &str, wanted: &[String]) -> bool {
    let resource = strip(resource).trim_matches('/');
    let is_match = |wanted: &String| {
        let wanted = strip(wanted).trim_matches('/');
        let wanted = match wanted.strip_suffix('*') {
            Some(wanted) => wanted.trim_end_matches('/'),
            None => wanted,
        };
        !wanted.is_empty() && is_below(resource, wanted)
    };
    wanted.is_empty() || wanted.iter().any(is_match)
}

/// Puts the values into the places such as `{notification.id}` of a text. A place without a value stays.
fn fill(template: &str, values: &Value) -> String {
    static PLACE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\{([a-zA-Z0-9_.]+)\}"));
    let value = |place: &Captures<'_>| {
        let value = place[1]
            .split('.')
            .try_fold(values, |value, name| value.get(name));
        match value {
            None => place[0].to_owned(),
            Some(value @ (Value::Object(_) | Value::Array(_))) => {
                let text = json_dumps(&sorted(value.clone())).unwrap_or_default();
                first_letters(&text, 2000).to_owned()
            }
            Some(value) => str_of(value),
        }
    };
    PLACE.replace_all(template, value).into_owned()
}

/// Whether other computers can reach the listener, but nobody said which ones may.
async fn is_open(call: &Call) -> Result<bool, HermesError> {
    let own = Live::argument(call, "self");
    let host: Value = own.field("_host").await?;
    let is_public = host.is_null()
        || ask::<Truth>(call, graph!("is_network_accessible"), json!([host]))
            .await?
            .0;
    Ok(is_public && !is_set(&own, NETWORKS).await?)
}

/// Starts the listener. Without a secret, or open for all computers, it does not start.
async fn connect(call: &Call) -> Result<bool, HermesError> {
    let own = Live::argument(call, "self");
    if own.child("_client_state").await?.is_none() {
        tracing::error!(
            "[msgraph_webhook] Refusing to start without extra.client_state configured"
        );
        return Ok(false);
    }
    let host = str_of(&own.field("_host").await?);
    let Truth(is_open) = own
        .call("_source_allowlist_required_but_missing", ())
        .await?;
    if is_open {
        tracing::error!(
            "[msgraph_webhook] Refusing to start: binding to {host} requires extra.allowed_source_cidrs. Configure the \
             Microsoft Graph source CIDRs or bind to loopback (127.0.0.1/::1) behind a tunnel or reverse proxy."
        );
        return Ok(false);
    }
    let home = made("hermes_constants:get_hermes_home", json!([]));
    own.set("_profile_home", path(home)).await?;
    own.call::<Value>("_pipeline_expected", ()).await?;
    let largest = json!({"client_max_size": part_of(&own, LARGEST)});
    let app = Live::name(call, graph!("web.Application"))
        .part_of_named("", (), largest)
        .await?;
    let doors = [
        ("add_get", "_health_path", "_handle_health"),
        ("add_get", "_webhook_path", "_handle_validation"),
        ("add_post", "_webhook_path", "_handle_notification"),
    ];
    let router = app.part("router").await?;
    for (add, path, handler) in doors {
        let door = json!([part_of(&own, path), part_of(&own, handler)]);
        router.make(add, door).await?;
    }
    // The routes of plugins must be there before the listener starts.
    own.call::<Value>("_wire_plugin_handlers", [&app]).await?;
    let bind = Live::name(call, "gateway.platforms.shared_ingress:bind_listener");
    let place = ["_host", "_port", "_webhook_path"].map(|name| part_of(&own, name));
    let runner = bind
        .make("", json!([own, app, place[0], place[1], place[2]]))
        .await?;
    own.set(RUNNER, &runner).await?;
    own.call::<Value>("_mark_connected", ()).await?;
    // A profile without a listener of its own has its place on the one of the first profile.
    if runner.is_some() {
        let port: Value = own.field("_port").await?;
        let place: String = own.field("_webhook_path").await?;
        tracing::info!("[msgraph_webhook] Listening on {host}:{port}{place}");
    }
    Ok(true)
}

async fn disconnect(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    if let Some(runner) = own.child(RUNNER).await? {
        runner.call::<Value>("cleanup", ()).await?;
        own.set(RUNNER, Value::Null).await?;
    }
    own.call("_mark_disconnected", ()).await
}

/// An answer without a text. The sender gets no reason.
fn status(status: u16) -> Value {
    let named = json!({"status": status});
    json!(Made::by(graph!("web.Response"), json!([]), named))
}

async fn is_sender_known(call: &Call) -> Result<bool, HermesError> {
    let request = [Object::argument("request")];
    let own = Live::argument(call, "self");
    let Truth(may_send) = own.call("_source_ip_allowed", request).await?;
    Ok(may_send)
}

async fn health(call: &Call) -> Result<Value, HermesError> {
    if !is_sender_known(call).await? {
        return Ok(status(403));
    }
    let own = Object::argument("self");
    let state = json!({
        "status": "ok",
        "platform": part_of(&own, "platform.value"),
        "webhook_path": part_of(&own, "_webhook_path"),
        "accepted": part_of(&own, "_accepted_count"),
        "duplicates": part_of(&own, "_duplicate_count"),
    });
    Ok(made(graph!("web.json_response"), json!([state])))
}

/// The answer that shows Microsoft that this address wants the notifications: the text of the question again.
async fn echo(call: &Call) -> Result<Option<Value>, HermesError> {
    let request = Live::argument(call, "request");
    let token: Value = request.call("query.get", [TOKEN, ""]).await?;
    let answer = is_true(&token).then(|| {
        let named = json!({"text": token, "content_type": "text/plain"});
        json!(Made::by(graph!("web.Response"), json!([]), named))
    });
    Ok(answer)
}

async fn validate(call: &Call) -> Result<Value, HermesError> {
    if !is_sender_known(call).await? {
        return Ok(status(403));
    }
    let answer = echo(call).await?;
    Ok(answer.unwrap_or_else(|| status(400)))
}

/// Checks one notification and gives it to the agent or to a plugin.
async fn take(call: &Call) -> Result<&'static str, Halt> {
    let Plain(note) = or_python(call.get("raw_notification"))?;
    if !note.is_object() {
        return Ok("other");
    }
    let or_empty = |name: &str| {
        let value = note.get(name).filter(|value| is_true(value));
        value.map_or_else(String::new, str_of)
    };
    let own = Live::argument(call, "self");
    let resource = [or_empty("resource")];
    let Truth(is_wanted) = own.call("_resource_accepted", resource).await?;
    if !is_wanted {
        return Ok("other");
    }
    let note = made(
        "builtins:dict",
        json!([Object::argument("raw_notification")]),
    );
    let Truth(is_real) = own.call("_verify_client_state", [&note]).await?;
    if !is_real {
        // A sender that gets this answer does not try again.
        return Ok("auth");
    }
    let id = or_empty("id");
    let id = Some(strip(&id)).filter(|id| !id.is_empty());
    let receipt = id.map(|id| format!("id:{id}"));
    if let Some(receipt) = &receipt
        && own.child(SCHEDULER).await?.is_some()
        && own
            .call::<Truth>("_seen_receipts.__contains__", [receipt])
            .await?
            .0
    {
        return Ok("duplicate");
    }
    let note = Live::name(call, "builtins:dict")
        .part_of("", [Object::argument("raw_notification")])
        .await?;
    let event = own
        .part_of("_build_message_event", json!([note, receipt]))
        .await?;
    own.call::<Value>("_schedule_notification", json!([note, event]))
        .await?;
    if let Some(receipt) = receipt {
        own.call::<Value>("_remember_receipt", [receipt]).await?;
    }
    count(&own, "_accepted_count", 1).await?;
    Ok("accepted")
}

async fn count(own: &Live<'_>, field: &str, more: usize) -> Result<(), HermesError> {
    let before: usize = own.field(field).await?;
    own.set(field, before + more).await
}

async fn notify(call: &Call) -> Result<Value, HermesError> {
    if !is_sender_known(call).await? {
        return Ok(status(403));
    }
    if let Some(answer) = echo(call).await? {
        return Ok(answer);
    }
    let own = Live::argument(call, "self");
    let read = own
        .part_of("_read_notifications", [Object::argument("request")])
        .await?;
    let problem: u16 = read.value(0).await?;
    if problem != 0 {
        return Ok(status(problem));
    }
    let Some(notes) = read.item(1).await? else {
        return Ok(status(400));
    };
    let (mut accepted, mut again, mut refused, mut other) = (0, 0, 0, 0);
    for place in 0..notes.length().await? {
        let note = notes.item(place).await?;
        match own.call::<String>("_ingest_notification", [note]).await {
            Ok(kind) => match kind.as_str() {
                "accepted" => accepted += 1,
                "duplicate" => again += 1,
                "auth" => refused += 1,
                _ => other += 1,
            },
            Err(error) if !error.is_cancel() => {
                let kind = error.class_name();
                tracing::error!("[msgraph_webhook] Notification admission failed ({kind})");
                return Ok(status(503));
            }
            Err(error) => return Err(error),
        }
    }
    count(&own, "_duplicate_count", again).await?;
    Ok(status(if accepted + again > 0 {
        202
    } else if refused > 0 && other == 0 {
        403
    } else {
        400
    }))
}

/// The notifications in a request, or the status of the answer when there is a mistake in it.
async fn read(call: &Call) -> Result<Value, Halt> {
    let nothing = |status: u16| {
        Ok(json!(Tuple {
            items: (status, json!([]))
        }))
    };
    let (own, request) = (
        Live::argument(call, "self"),
        Live::argument(call, "request"),
    );
    let largest: usize = own.field(LARGEST).await?;
    let length = match request.field::<Option<usize>>("content_length").await {
        Err(error) if !error.is_cancel() => None,
        length => length?,
    };
    if length.is_some_and(|length| length > largest) {
        return nothing(413);
    }
    let Bytes(body) = match request.call("read", ()).await {
        Err(error) if !error.is_cancel() => return nothing(400),
        body => body?,
    };
    if body.len() > largest {
        return nothing(413);
    }
    let Ok(body) = str::from_utf8(&body) else {
        return nothing(400);
    };
    // Unlike a file, a request with a mark at its start is broken for Python.
    if body.starts_with('\u{feff}') {
        return nothing(400);
    }
    let body = match parse(body) {
        Err(NoValue::Broken) => return nothing(400),
        body => or_python(body.ok())?,
    };
    match body.get("value") {
        Some(notes @ Value::Array(_)) => Ok(json!(Tuple {
            items: (0, PlainRef(notes))
        })),
        _ => nothing(400),
    }
}

/// Whether a notification may come from this address.
async fn may_send(call: &Call) -> Result<bool, HermesError> {
    let own = Live::argument(call, "self");
    let Truth(is_open) = own
        .call("_source_allowlist_required_but_missing", ())
        .await?;
    if is_open {
        return Ok(false);
    }
    let networks = own.part(NETWORKS).await?;
    if !networks.is_true().await? {
        return Ok(true);
    }
    let sender: Option<String> = Live::argument(call, "request").field("remote").await?;
    let sender = json!([sender.unwrap_or_default()]);
    let read = Live::name(call, "ipaddress:ip_address");
    let sender = match read.part_of("", sender).await {
        Err(error) if is_value_error(call, &error).await => return Ok(false),
        sender => sender?,
    };
    let has_sender = made("operator:methodcaller", json!(["__contains__", sender]));
    let all = made("builtins:map", json!([has_sender, networks]));
    ask(call, "builtins:any", json!([all])).await
}

/// Microsoft can send a notification again, so the last ones stay known.
async fn remember(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let receipt = [Object::argument("receipt_key")];
    own.call::<Value>("_seen_receipts.add", &receipt).await?;
    let order = own.part("_seen_receipt_order").await?;
    order.call::<Value>("append", &receipt).await?;
    let most: usize = own.field("_max_seen_receipts").await?;
    while order.length().await? > most {
        let oldest: Value = order.call("popleft", ()).await?;
        let forget = format!("{SEEN}.discard");
        own.call::<Value>(&forget, [oldest]).await?;
    }
    Ok(Value::Null)
}

/// The message for the agent.
async fn event(call: &Call) -> Result<Value, Halt> {
    let note = Object::argument("notification");
    let Plain(content) = or_python(call.get("notification"))?;
    let own = Live::argument(call, "self");
    let receipt: Option<String> = call.get("receipt_key").flatten();
    let id = if let Some(receipt) = receipt {
        receipt
    } else {
        let text = or_python(json_dumps(&sorted(content.clone())).ok())?;
        let named = json!({"usedforsecurity": false});
        let hash = Live::name(call, "hashlib:sha1")
            .part_of_named("", [Bytes(text.into_bytes())], named)
            .await?;
        format!("sha1:{}", hash.call::<String>("hexdigest", ()).await?)
    };
    let subscription = content.get("subscriptionId").map(str_of);
    let subscription = subscription.unwrap_or_else(|| "unknown".to_owned());
    let source = json!({
        "chat_id": format!("msgraph:{subscription}"),
        "chat_name": "msgraph/webhook",
        "chat_type": "webhook",
        "user_id": "msgraph",
        "user_name": "Microsoft Graph",
    });
    let source = own.part_of_named("build_source", (), source).await?;
    let text: String = own.call("_render_prompt", [&note]).await?;
    let event = json!({
        "text": text,
        "message_type": Object::name(graph!("MessageType.TEXT")),
        "source": source,
        "raw_message": note,
        "message_id": id,
        "internal": true,
    });
    Ok(json!(Made::by(graph!("MessageEvent"), json!([]), event)))
}

/// The text for the agent: the one of the settings with the values of the notification, or all of the notification.
async fn prompt(call: &Call) -> Result<String, Halt> {
    let Plain(note) = or_python(call.get("notification"))?;
    let own = Live::argument(call, "self");
    let template: Value = own.call("config.extra.get", ["prompt", ""]).await?;
    if is_true(&template) {
        let or_empty = |name: &str| note.get(name).cloned().unwrap_or_else(|| json!(""));
        let values = json!({
            "resource": or_empty("resource"),
            "change_type": or_empty("changeType"),
            "subscription_id": or_empty("subscriptionId"),
            "notification": note,
        });
        let args = json!([template, PlainRef(&values)]);
        return Ok(ask(call, graph!("_render_template"), args).await?);
    }
    let text = or_python(json_dumps_pretty(&sorted(note)).ok())?;
    let text = first_letters(&text, 4000);
    Ok(format!(
        "Microsoft Graph change notification:\n\n```json\n{text}\n```"
    ))
}

/// Gives the notification to the plugin for meetings if there is one, and otherwise to the agent.
async fn schedule(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    if let Some(scheduler) = own.child(SCHEDULER).await? {
        let args = ["notification", "event"].map(Object::argument);
        let work = scheduler.later("", args).await?;
        let Truth(is_waiting) = ask(call, "asyncio:iscoroutine", json!([work])).await?;
        if is_waiting {
            ask::<Value>(call, "operator:getitem", json!([[work], 0])).await?;
        }
        // The plugin has the notification, so the agent must not get it too.
        return Ok(Value::Null);
    }
    let Truth(has_pipeline) = own.call("_pipeline_expected", ()).await?;
    if has_pipeline {
        if !is_set(&own, "_unbound_pipeline_warned").await? {
            own.set("_unbound_pipeline_warned", true).await?;
            tracing::warn!(
                "[msgraph_webhook] The Teams meeting pipeline is enabled for this profile but is not loaded, so Graph \
                 notifications are acknowledged and not processed (never sent to the agent). `hermes plugins list` \
                 shows why; under plugins.isolation: host it needs plugins.isolation: in_process."
            );
        }
        return Ok(Value::Null);
    }
    own.call::<Value>("_admit_notification", [Object::argument("event")])
        .await?;
    Ok(Value::Null)
}

/// Whether the settings of the profile want the plugin for meetings. Settings that nobody can read change nothing.
async fn has_pipeline(call: &Call) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    if let Some(home) = own.child("_profile_home").await? {
        let is_wanted = "hermes_cli.left_core_migration:teams_pipeline_selected";
        let is_wanted: Value = ask(call, is_wanted, json!([home])).await?;
        if !is_wanted.is_null() {
            own.set(SELECTED, is_wanted).await?;
        }
    }
    own.field(SELECTED).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{fill, is_wanted};

    #[test]
    fn a_pattern_takes_the_resource_and_all_below_it() {
        let wanted = ["/users/a/*".to_owned(), "groups".to_owned()];
        assert!(is_wanted("users/a/messages/1", &wanted));
        assert!(is_wanted("/groups/", &wanted));
        assert!(!is_wanted("users/ab", &wanted));
        assert!(!is_wanted("groups2", &wanted));
        assert!(is_wanted("anything", &[]));
        assert!(!is_wanted("anything", &["*".to_owned()]));
    }

    #[test]
    fn a_place_without_a_value_stays() {
        let values =
            json!({"notification": {"id": 7, "data": {"b": 1, "a": null}}, "resource": "r"});
        assert_eq!(
            fill(
                "{resource} {notification.id} {notification.data} {notification.x.y} {resource.a}",
                &values
            ),
            r#"r 7 {"a": null, "b": 1} {notification.x.y} {resource.a}"#
        );
    }
}
