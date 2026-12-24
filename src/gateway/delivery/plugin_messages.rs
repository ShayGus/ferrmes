//! A message that a plugin sends into the chat it works for. The plugin cannot choose another chat.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{Result, caught, objects::shown, python_text::len, sent::Sent, values::is_true};
use crate::gateway::{
    commands::step::bound,
    python::first_letters,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Dict, Tuple},
    },
};

const MOST_IN_ERROR: usize = 512;

/// The chat that a plugin works for now. Each task has its own.
const LIVE_SOURCE: &str = "gateway.plugin_messages:_LIVE_SOURCE";

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.plugin_messages:bound_route", &[], |call| async {
        Live::name(call, LIVE_SOURCE).make("get", ()).await
    }),
    flow!(
        "gateway.plugin_messages:bind_live_source",
        &[],
        |call| async { bound(call, LIVE_SOURCE, Live::argument(call, "source")).await }
    ),
    flow!(
        "gateway.plugin_messages:_fit",
        &[],
        |call, chat_id: Value, text: String| async {
            fitted(&Live::argument(call, "adapter"), &chat_id, text).await
        }
    ),
    flow!(
        "gateway.plugin_messages:_supports_edit",
        &[],
        |call| async { can_edit(&Live::argument(call, "adapter")).await }
    ),
    flow!("gateway.plugin_messages:resolve", &[], |call| async {
        Ok(Tuple {
            items: match place(&Live::argument(call, "runner")).await? {
                Ok(place) => (Some(place), None),
                Err(problem) => (None, Some(problem)),
            },
        })
    }),
    flow!(
        "gateway.plugin_messages:_publish_local",
        &[],
        |call, text: String| async { show(&Live::argument(call, "target"), &text).await }
    ),
    flow!(
        "gateway.plugin_messages:_send",
        &[],
        |call, text: String| async { send(call, &Live::argument(call, "target"), text).await }
    ),
    flow!(
        "gateway.plugin_messages:post",
        &[],
        |call, text: String, plugin_id: Value| async {
            let target = Live::argument(call, "target");
            let plugin = shown(&plugin_id);
            let result = caught(first(call, &target, text).await)?.unwrap_or_else(|error| {
                tracing::warn!("plugin_message plugin={plugin} op=post send raised");
                refusal("send_failed", &error.text())
            });
            let (place, message) = names(&target, &result).await?;
            let is_done = result.get("ok") == Some(&Value::Bool(true));
            let (is_ok, error) = verdict(&result, is_done);
            tracing::info!(
                "plugin_message plugin={plugin} op=post {place} ok={is_ok} {message}{error}"
            );
            Ok(result)
        }
    ),
    flow!(
        "gateway.plugin_messages:edit",
        &[],
        |call, message_id: Value, text: String, plugin_id: Value| async {
            let target = Live::argument(call, "target");
            let plugin = shown(&plugin_id);
            let done = change(call, &target, &message_id, text, &plugin).await;
            let result = caught(done)?.unwrap_or_else(|error| {
                tracing::warn!("plugin_message plugin={plugin} op=edit raised");
                refusal("edit_failed", &error.text())
            });
            let (place, message) = names(&target, &result).await?;
            let is_done = result.get("ok") == Some(&Value::Bool(true));
            let (is_ok, error) = verdict(&result, is_done);
            let is_edited = shown(result.get("edited").unwrap_or(&Value::Bool(false)));
            tracing::info!(
                "plugin_message plugin={plugin} op=edit {place} ok={is_ok} edited={is_edited} \
                 {message}{error}"
            );
            Ok(result)
        }
    ),
];

/// `gateway.plugin_messages:_err` of Hermes, and `gateway.plugin_cards:_err` of Hermes.
pub(super) fn refusal(code: &str, detail: &str) -> Value {
    let detail = first_letters(detail, MOST_IN_ERROR);
    if detail.is_empty() {
        return json!({"ok": false, "error": code});
    }
    json!({"ok": false, "error": code, "detail": detail})
}

/// The chat and the message for the line in the log.
async fn names(target: &Live<'_>, result: &Value) -> Result<(String, String)> {
    let (app, chat): (Value, Value) = (
        target.field("platform").await?,
        target.field("chat_id").await?,
    );
    let message = result.get("message_id").unwrap_or(&Value::Null);
    let place = format!("platform={} chat={}", shown(&app), shown(&chat));
    Ok((place, format!("message_id={}", shown(message))))
}

fn verdict(result: &Value, is_done: bool) -> (&'static str, String) {
    if is_done {
        return ("True", String::new());
    }
    let error = result.get("error").map_or_else(|| "None".to_owned(), shown);
    ("False", format!(" error={error}"))
}

/// The text, cut to the most letters that a message of this app can have.
async fn fitted(adapter: &Live<'_>, chat: &Value, text: String) -> Result<String> {
    let limits = async {
        let limit = adapter
            .call::<Value>("max_message_length_for_chat", [chat])
            .await?;
        let limit: i64 = adapter.function("builtins:int", [limit]).await?;
        let measure = adapter.part_of("message_len_fn_for_chat", [chat]).await?;
        Ok::<_, HermesError>((limit, measure))
    };
    let (limit, measure) = match limits.await {
        // An adapter that does not come from the one of Hermes.
        Err(error)
            if ["AttributeError", "TypeError", "ValueError"].contains(&error.class_name()) =>
        {
            (4096, adapter.other("builtins:len"))
        }
        limits => limits?,
    };
    let size = async |text: &str| measure.call::<i64>("", [text]).await;
    if limit <= 0 || size(&text).await? <= limit {
        return Ok(text);
    }
    let mut cut = text;
    while !cut.is_empty() {
        let over = size(&format!("{cut}…")).await? - limit;
        if over <= 0 {
            break;
        }
        let rest = len(&cut).saturating_sub(usize::try_from(over).unwrap_or(1).max(1));
        cut.truncate(first_letters(&cut, rest).len());
    }
    Ok(format!("{cut}…"))
}

async fn can_edit(adapter: &Live<'_>) -> Result<bool> {
    let known: Option<Value> = adapter.known_field("SUPPORTS_MESSAGE_EDITING").await?;
    if known == Some(Value::Bool(false)) {
        return Ok(false);
    }
    let kind = adapter
        .other("builtins:type")
        .part_of("", [adapter])
        .await?;
    let base = adapter.other("gateway.platforms.base:BasePlatformAdapter.edit_message");
    match kind.child("edit_message").await? {
        Some(edit) => Ok(!edit.same(&base).await?),
        None => Ok(true),
    }
}

/// The chat of the plugin, or why there is none.
async fn place<'a>(runner: &Live<'a>) -> Result<Result<Live<'a>, Value>> {
    let no_chat = |detail: &str| Ok(Err(refusal("no_conversation", detail)));
    let session = runner.given("session_key");
    let entry = runner
        .make("session_store.lookup_by_session_key", [&session])
        .await?;
    let is_known = match &entry {
        Some(entry) => entry.child("origin").await?.is_some(),
        None => false,
    };
    let route = runner.given("route").child("").await?;
    let source = match (entry.filter(|_| is_known), route) {
        (Some(entry), _) => {
            let source = runner.part_of("_restored_source", [entry]).await?;
            let copy = runner.other("gateway.session_identity:replace_source");
            copy.part_of("", [source]).await?
        }
        (None, Some(route))
            if runner
                .call::<Value>("_session_key_for_source", [&route])
                .await?
                == session.field::<Value>("").await? =>
        {
            route
        }
        _ => {
            let session = super::objects::quoted(runner, &session).await?;
            return no_chat(&format!("session {session} is not known to this gateway"));
        }
    };
    let owner = json!({
        "plugin_home": runner.given("plugin_home"), "plugin_id": runner.given("plugin_id"),
    });
    let make = runner.other("gateway.plugin_messages:PostTarget");
    let app: Value = source.field("platform.value").await?;
    if app == "local" {
        let live = "_plugin_local_session";
        let live = runner.make_named(live, (&source, &session), owner).await?;
        let Some(live) = live else {
            return no_chat("the local session is not live in this plugin's profile");
        };
        let plugin: Value = runner.given("plugin_id").field("").await?;
        let mark = Uuid::new_v4().simple().to_string();
        let name = format!("plugin-message:{}:{}", shown(&plugin), &mark[..12]);
        let about = json!({
            "platform": "local", "chat_id": source.part("chat_id").await?, "live": live,
            "notice_key": name,
        });
        return Ok(Ok(make.part_of_named("", (), about).await?));
    }
    let is_own = "_plugin_messaging_session_owned";
    if !is_true(&runner.call_named(is_own, [&session], owner).await?) {
        return no_chat("the session belongs to another profile");
    }
    let app = shown(&app);
    let Some(adapter) = runner.make("_delivery_adapter_for", [&source]).await? else {
        let detail = format!("no connected {app} adapter answers this chat");
        return Ok(Err(refusal("adapter_unavailable", &detail)));
    };
    let metadata = runner.make("_thread_metadata_for_source", [&source]).await;
    // Without the thread the message goes to the chat itself.
    let metadata = caught(metadata)?.unwrap_or_else(|_| {
        tracing::debug!("plugin_message: no thread metadata for {app}");
        None
    });
    let chat: Value = source.field("chat_id").await?;
    let about = json!({
        "platform": app, "chat_id": shown(&chat), "adapter": adapter, "metadata": metadata,
    });
    Ok(Ok(make.part_of_named("", (), about).await?))
}

/// Shows the text in the programs on this computer that have the chat open.
async fn show(target: &Live<'_>, text: &str) -> Result<Value> {
    let key: Value = target.field("notice_key").await?;
    let event = json!({"text": text, "level": "info", "kind": "sticky", "key": key, "id": key});
    let kind = json!({"event_type": "notification.show"});
    let show = "live.event_stream.publish";
    let args = (target.part("chat_id").await?, event);
    let is_shown: Value = target.call_named(show, args, kind).await?;
    Ok(json!({"ok": true, "message_id": key, "delivered": is_true(&is_shown)}))
}

async fn send(call: &Call, target: &Live<'_>, text: String) -> Result<Value> {
    let metadata: Option<Dict> = target.field("metadata").await?;
    let mut metadata = metadata.map_or_else(Map::new, |metadata| metadata.0);
    // It is not the answer of the turn: a live answer that is still open must go on.
    metadata.insert("_interim_send".to_owned(), true.into());
    let adapter = target.part("adapter").await?;
    let chat: Value = target.field("chat_id").await?;
    let text = fitted(&adapter, &chat, text).await?;
    let about = json!({ "metadata": metadata });
    let sent = adapter.make_named("send", (chat, text), about).await?;
    let sent = Sent::of(call, sent).await?;
    if !sent.is_success() {
        return Ok(refusal("send_failed", &sent.error()));
    }
    let message = Some(sent.get("message_id")).filter(|message| !message.is_null());
    Ok(json!({"ok": true, "message_id": message.map(shown)}))
}

async fn first(call: &Call, target: &Live<'_>, text: String) -> Result<Value> {
    match target.child("live").await? {
        Some(_) => show(target, &text).await,
        None => send(call, target, text).await,
    }
}

/// Changes a message. An app that cannot do it gets a new message.
async fn change(
    call: &Call,
    target: &Live<'_>,
    message: &Value,
    text: String,
    plugin: &str,
) -> Result<Value> {
    let with = |mut result: Value, more: Value| {
        if let (Some(result), Value::Object(more)) = (result.as_object_mut(), more) {
            result.extend(more);
        }
        result
    };
    if target.child("live").await?.is_some() {
        return Ok(with(show(target, &text).await?, json!({"edited": true})));
    }
    let adapter = target.part("adapter").await?;
    if !is_true(message) || !can_edit(&adapter).await? {
        let sent = send(call, target, text).await?;
        return Ok(with(sent, json!({"edited": false, "fallback": true})));
    }
    let chat: Value = target.field("chat_id").await?;
    let work = async {
        let text = fitted(&adapter, &chat, text.clone()).await?;
        let sent = adapter.make("edit_message", (&chat, message, text)).await?;
        Sent::of(call, sent).await
    };
    let problem = match caught(work.await)? {
        Ok(sent) if sent.is_success() => {
            let new = Some(sent.get("message_id")).filter(|new| is_true(new));
            let message = shown(new.unwrap_or(message));
            return Ok(json!({"ok": true, "message_id": message, "edited": true}));
        }
        Ok(sent) => sent.error(),
        Err(error) => {
            tracing::debug!("plugin_message plugin={plugin} edit_message raised");
            let text = error.text();
            if text.is_empty() {
                error.class_name().to_owned()
            } else {
                text
            }
        }
    };
    let problem = first_letters(&problem, 256);
    let more = json!({"edited": false, "fallback": true, "edit_error": problem});
    Ok(with(send(call, target, text).await?, more))
}
