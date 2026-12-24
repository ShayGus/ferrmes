//! A message of a chat app as the queue keeps it. It has all that a later turn needs, and each check of the sender comes
//! again before the turn.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Step, made};
use crate::gateway::{
    commands::step::refusal,
    delivery::objects::shown,
    python::json_line_length,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Dict, Plain, Record, Tuple, is_true},
    },
};

const FINISHED: &str = "gateway.session_envelope:prepare_native.<locals>.finished";

/// The fields of a message, with one look at Python.
type Event = Record<Map<String, Value>>;

const EVENT_FIELDS: [&str; 10] = [
    "user_id",
    "user_name",
    "message_id",
    "platform_update_id",
    "reply_to_message_id",
    "reply_to_text",
    "reply_to_author_id",
    "reply_to_author_name",
    "reply_to_is_own_message",
    "allow_gateway_control",
];
const CONTEXT_FIELDS: [&str; 6] = [
    "auto_skill",
    "channel_prompt",
    "channel_context",
    "reply_expected",
    "reply_anchor_override",
    "edit_revision",
];
const MEDIA_FIELDS: [&str; 4] = [
    "media_urls",
    "media_types",
    "media_text_inlined",
    "media_filenames",
];
const VOICE_FIELDS: [&str; 2] = ["voice_consult", "voice_text_mirror"];
const WHATSAPP_FIELDS: [&str; 3] = [
    "whatsapp_native_type",
    "whatsapp_native",
    "whatsapp_from_owner",
];
const WHATSAPP_KEYS: [&str; 9] = [
    "video",
    "audio",
    "sticker",
    "location",
    "contact",
    "contacts",
    "reaction",
    "poll",
    "pollUpdate",
];
const WHATSAPP_MOST_BYTES: usize = 16 * 1024;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_envelope:_native_metadata",
        &[],
        |call, event: Event| { app_data(&event.fields) }
    ),
    plain!(
        "gateway.session_envelope:_media_clause",
        &[],
        |call, event: Event| { wrong_media(&event.fields) }
    ),
    flow!("gateway.session_envelope:_adapter_event", |call| async {
        let mut event = Live::argument(call, "event");
        let mut changes = Map::new();
        let given = Live::argument(call, "changes");
        for name in given
            .function::<Vec<String>>("builtins:list", [&given])
            .await?
        {
            let value = given.make("__getitem__", [&name]).await?;
            changes.insert(name, json!(value));
        }
        let media: Vec<Value> = super::fields(&event, &MEDIA_FIELDS).await?;
        for (name, value) in MEDIA_FIELDS.into_iter().zip(media) {
            if value.is_null() {
                changes.insert(name.to_owned(), json!([]));
            }
        }
        if !changes.is_empty() {
            let replace = own(&event, "replace");
            event = replace
                .part_of_named("", [&event], Value::Object(changes))
                .await?;
        }
        own(&event, "_drop_remote_media")
            .part_of("", [&event])
            .await
    })
    .keeps(&["changes"]),
    flow!(
        "gateway.session_envelope:_drop_remote_media",
        |call, event: Event| async {
            // An app that could not get a file leaves its address. Only a local file can go into the queue.
            let message = Live::argument(call, "event");
            let Some(changes) = without_remote(&event.fields) else {
                return Ok(message);
            };
            own(&message, "replace")
                .part_of_named("", [&message], changes)
                .await
        }
    ),
    flow!(
        "gateway.session_envelope:_refuse",
        |call, reason: String, clause: String| async {
            Err::<(), _>(refuse(&Live::argument(call, "event"), &reason, &clause).await?)
        }
    ),
    flow!(
        "gateway.session_envelope:_event_clause",
        |call, event: Event, provenance: Option<Dict>, fresh_roles: Value| async {
            let gateway = Live::argument(call, "runner");
            let message = Live::argument(call, "event");
            let trust = provenance.as_ref().map(|from| &from.0);
            wrong_part(
                &gateway,
                &message,
                &event.fields,
                trust,
                is_true(&fresh_roles),
            )
            .await
        }
    ),
    flow!("gateway.session_envelope:_validate_native", |call| async {
        validate(call).await
    }),
    flow!("gateway.session_envelope:snapshot_native", |call| async {
        let gateway = Live::argument(call, "runner");
        let event = Live::argument(call, "event");
        let from = "gateway.session_ingress_context:capture_provenance";
        let from = gateway.made_by(from, (&gateway, &event)).await?;
        let event = own(&event, "_adapter_event").part_of("", [event]).await?;
        own(&event, "_snapshot_native")
            .make("", (gateway, &event, from))
            .await
    }),
    flow!(
        "gateway.session_envelope:_prefetched_authorization_scopes",
        |call| async {
            let gateway = Live::argument(call, "runner");
            let source = gateway.given("source");
            let home = gateway
                .make("_authorization_home_for_source", [source])
                .await?;
            let mut homes = vec![home];
            if let Some(from) = Live::optional(call, "provenance")
                && from.is_one_of(&["builtins:dict"]).await?
            {
                homes.push(from.make("get", ["transport_home"]).await?);
            }
            let named = json!({"fresh": gateway.given("fresh")});
            let scopes = "gateway.profile_scope_prefetch:prefetched_profile_scopes";
            gateway.other(scopes).make_named("", [homes], named).await
        }
    ),
    flow!("gateway.session_envelope:prepare_native", |call| async {
        prepare(call).await
    }),
    inner!(FINISHED, |call| async {
        let done = Live::argument(call, "done");
        if !done.call::<bool>("cancelled", ()).await? {
            // A look at the error, or Python writes a warning about it.
            done.make("exception", ()).await?;
        }
        let scope = Live::argument(call, "scope");
        let clean = scope.other("gateway.session_ingress_media:release_abandoned_capture");
        let clean = clean.later("", [&scope]).await?;
        let track = scope.other("gateway.session_runtime_workers:track_mutation");
        track
            .later("", (scope.part("authority").await?, clean))
            .await
            .map(drop)
    })
    .keeps(&["scope"]),
    flow!(
        "gateway.session_envelope:_snapshot_native",
        |call, event: Event| async { snapshot(call, &event.fields).await }
    )
    .keeps(&["provenance", "encoded_source", "media"]),
    flow!(
        "gateway.session_envelope:restore_native_source",
        |call| async {
            let payload = Live::argument(call, "payload");
            let own_part = payload.part_of("__getitem__", ["native_text_v1"]).await?;
            let stored = own_part.part_of("__getitem__", ["source"]).await?;
            let source = own(&payload, "SessionSource.from_dict")
                .part_of("", [&stored])
                .await?;
            source
                .set("is_bot", stored.make("__getitem__", ["is_bot"]).await?)
                .await?;
            // The queue says that the roles of the sender count. It never says that they are good.
            let asks: Value = own_part.call("get", ["reauthorize"]).await?;
            source.set("role_authorized", asks == "roles").await?;
            if own_part.call("__contains__", ["provenance"]).await? {
                let mut gateway = Live::optional(call, "runner");
                if gateway.is_none() {
                    let find = "gateway.session_ingress_context:callback_runner";
                    gateway = payload.made_by(find, ()).await?;
                }
                if let Some(gateway) = gateway {
                    let from = own_part.make("__getitem__", ["provenance"]).await?;
                    let restore = "gateway.session_ingress_context:restore_provenance";
                    payload.made_by(restore, (gateway, &source, from)).await?;
                }
            }
            Ok(source)
        }
    )
    .keeps(&["payload"]),
    flow!("gateway.session_envelope:restore_native", |call| async {
        restore(call).await
    })
    .keeps(&["payload"]),
    flow!(
        "gateway.session_envelope:check_native_route",
        |call, session_id: Value| async { check_route(call, &session_id).await }
    )
    .keeps(&["payload"]),
];

/// A name of the module `gateway.session_envelope`. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_envelope:{name}"))
}

/// The data of the app `WhatsApp` that the queue keeps. `None` is a message with other data, and the gateway refuses it.
fn app_data(event: &Map<String, Value>) -> Option<Value> {
    let data = event.get("metadata")?;
    if !is_true(data) {
        return Some(json!({}));
    }
    let data = data.as_object()?;
    let is_known = |name: &String| WHATSAPP_FIELDS.contains(&name.as_str());
    if app_of(event) != Some("whatsapp") || !data.keys().all(is_known) {
        return None;
    }
    let kind = data
        .get("whatsapp_native_type")
        .filter(|kind| !kind.is_null());
    if let Some(kind) = kind
        && !(1..=64).contains(&kind.as_str()?.chars().count())
    {
        return None;
    }
    if !matches!(
        data.get("whatsapp_from_owner"),
        None | Some(Value::Null | Value::Bool(true))
    ) {
        return None;
    }
    let mut kept = Map::new();
    for name in ["whatsapp_native_type", "whatsapp_from_owner"] {
        if let Some(value) = data.get(name) {
            kept.insert(name.to_owned(), value.clone());
        }
    }
    if let Some(native) = data
        .get("whatsapp_native")
        .filter(|native| !native.is_null())
    {
        let parts = native.as_object()?;
        if !parts
            .keys()
            .all(|name| WHATSAPP_KEYS.contains(&name.as_str()))
        {
            return None;
        }
        // Something that JSON cannot have, such as a `set`, is a wrong message.
        Plain::deserialize(native).ok()?;
        // Large data, such as a contact with a picture, goes away without a refusal.
        if json_line_length(native)? <= WHATSAPP_MOST_BYTES {
            kept.insert("whatsapp_native".to_owned(), native.clone());
        }
    }
    Some(Value::Object(kept))
}

/// The fields of the place that a message came from.
fn place_of(event: &Map<String, Value>) -> Option<&Map<String, Value>> {
    event.get("source")?.get("f")?.as_object()
}

/// The name of the chat app, such as `telegram`.
fn app_of(event: &Map<String, Value>) -> Option<&str> {
    let app = place_of(event)?.get("platform")?;
    app.get("v").unwrap_or(app).as_str()
}

/// The part of the message with a wrong list of files.
fn wrong_media(event: &Map<String, Value>) -> Option<&'static str> {
    let list = |name: &str| event.get(name).and_then(Value::as_array);
    let texts = |name: &str| list(name).filter(|list| list.iter().all(Value::is_string));
    let Some(files) = texts("media_urls") else {
        return Some("media_urls");
    };
    let fits = |count: usize| count == 0 || count == files.len();
    let Some(types) = texts("media_types") else {
        return Some("media_types");
    };
    let inlined = list("media_text_inlined")
        .filter(|list| list.iter().all(|item| item.is_null() || item.is_boolean()));
    let Some(inlined) = inlined else {
        return Some("media_text_inlined");
    };
    if !fits(types.len()) {
        return Some("media_types_length");
    }
    if !fits(inlined.len()) {
        return Some("media_text_inlined_length");
    }
    let Some(names) = texts("media_filenames") else {
        return Some("media_filenames");
    };
    (!fits(names.len())).then_some("media_filenames_length")
}

/// The new fields of a message without the files that the app could not get. The agent gets a line for each one.
fn without_remote(event: &Map<String, Value>) -> Option<Value> {
    let text = event.get("text")?.as_str()?;
    if wrong_media(event).is_some() {
        return None;
    }
    let list = |name: &str| event.get(name).and_then(Value::as_array);
    let files = list("media_urls")?;
    let is_local = |index: usize| {
        files
            .get(index)
            .and_then(Value::as_str)
            .is_some_and(|file| file.starts_with('/'))
    };
    let (kept, remote): (Vec<_>, Vec<_>) = (0..files.len()).partition(|&index| is_local(index));
    if remote.is_empty() {
        return None;
    }
    let types = list("media_types")?;
    let mut lines: Vec<_> = (!text.is_empty())
        .then(|| text.to_owned())
        .into_iter()
        .collect();
    for index in remote {
        let kind = types.get(index).and_then(Value::as_str).unwrap_or("file");
        lines.push(format!(
            "[The user sent an attachment ({kind}) that could not be retrieved.]"
        ));
    }
    let mut changes = json!({"text": lines.join("\n")});
    for name in MEDIA_FIELDS {
        let list = list(name)?;
        let kept: Vec<_> = kept.iter().filter_map(|&index| list.get(index)).collect();
        changes[name] = json!(kept);
    }
    Some(changes)
}

/// The error of a refused message. The log gets the part of the message, and the client gets only the reason.
async fn refuse(event: &Live<'_>, reason: &str, part: &str) -> Step<HermesError> {
    let app = event
        .known_field::<Value>("source.platform.value")
        .await?
        .unwrap_or_default();
    let chat = event
        .known_field::<Value>("source.chat_id")
        .await?
        .unwrap_or_default();
    let id: Value = event.field("message_id").await?;
    tracing::warn!(
        "Native admission refused: {reason} ({part}) platform={} chat={} message={}",
        shown(&app),
        shown(&chat),
        shown(&id)
    );
    Ok(refusal(reason).with("field", part))
}

/// The part of the message that the queue does not take.
async fn wrong_part(
    gateway: &Live<'_>,
    message: &Live<'_>,
    event: &Map<String, Value>,
    from: Option<&Map<String, Value>>,
    has_roles: bool,
) -> Step<Option<&'static str>> {
    let is_on = |name: &str| event.get(name).is_some_and(is_true);
    let Some(place) = place_of(event) else {
        return Ok(Some("source"));
    };
    let is_marked = |name: &str| place.get(name).is_some_and(is_true);
    if !event.get("text").is_some_and(Value::is_string) {
        return Ok(Some("text"));
    }
    let kind = event.get("message_type").and_then(|kind| kind.get("$enum"));
    if !kind
        .and_then(Value::as_str)
        .is_some_and(|kind| kind.ends_with(":MessageType"))
    {
        return Ok(Some("message_type"));
    }
    // A path such as `/tmp/x is broken` is text, and not a command.
    if message.says("get_command", ()).await? {
        return Ok(Some("command"));
    }
    if is_on("internal") {
        return Ok(Some("internal"));
    }
    if app_data(event).is_none() {
        return Ok(Some("metadata"));
    }
    if is_on("prompt_response") {
        return Ok(Some("prompt_response"));
    }
    if is_marked("role_authorized") && !has_roles {
        return Ok(Some("role_authorized_without_fresh_roles"));
    }
    if is_marked("delivered_via_upstream_relay")
        && !from.is_some_and(|from| from.contains_key("relay"))
    {
        return Ok(Some("upstream_relay_without_provenance"));
    }
    if is_marked("profile_route_rejected") {
        return Ok(Some("profile_route_rejected"));
    }
    if from.is_some() {
        return Ok(None);
    }
    if message
        .child("source._authorization_profile_home")
        .await?
        .is_some()
    {
        return Ok(Some("authorization_home_without_provenance"));
    }
    if gateway.is_on("config.multiplex_profiles").await? {
        return Ok(Some("multiplex_without_provenance"));
    }
    Ok(None)
}

/// The part of the message with a value of a wrong kind.
fn wrong_value(event: &Map<String, Value>) -> Option<&'static str> {
    let none = Value::Null;
    let field = |name: &str| event.get(name).unwrap_or(&none);
    for name in ["channel_prompt", "channel_context", "reply_anchor_override"] {
        if !matches!(field(name), Value::Null | Value::String(_)) {
            return Some(name);
        }
    }
    if !matches!(field("reply_expected"), Value::Null | Value::Bool(_)) {
        return Some("reply_expected");
    }
    for name in VOICE_FIELDS {
        if !field(name).is_boolean() {
            return Some(name);
        }
    }
    let is_good = match field("auto_skill") {
        Value::Null | Value::String(_) => true,
        Value::Array(skills) => skills.iter().all(Value::is_string),
        _ => false,
    };
    if !is_good {
        return Some("auto_skill");
    }
    wrong_media(event)
}

/// Checks a message and its sender. The answer is its place as the queue keeps it.
async fn validate(call: &Call) -> Step<Live<'_>> {
    let gateway = Live::argument(call, "runner");
    let event = Live::argument(call, "event");
    let from = Live::optional(call, "provenance");
    let has_roles = gateway
        .function("builtins:bool", [gateway.given("fresh_roles")])
        .await?;
    let known = (&gateway, &event, &from, has_roles);
    let part: Option<String> = own(&event, "_event_clause").call("", known).await?;
    if let Some(part) = part {
        return Err(refuse(&event, "invalid_params", &part).await?);
    }
    let source = event.part("source").await?;
    let restore = gateway.other("gateway.session_ingress_context:restore_provenance");
    let mut is_checked = has_roles;
    if let Some(from) = &from {
        restore.make("", (&gateway, &source, from)).await?;
        is_checked = is_checked || from.call("__contains__", ["relay"]).await?;
    }
    let is_delegated = if is_checked {
        json!(true)
    } else {
        // Some apps check each sender themselves, before the message comes here.
        let app = source.child("platform").await?;
        let profile = gateway
            .make("_adapter_profile_for_source", [&source])
            .await?;
        gateway
            .call("_adapter_flag", (app, "authorization_is_upstream", profile))
            .await?
    };
    let named = json!({"allow_adapter_delegation": is_delegated});
    let may: Value = gateway
        .call_named("_is_user_authorized_for_source", [&source], named)
        .await?;
    if !is_true(&may) {
        return Err(refuse(&event, "permission_denied", "user_not_authorized").await?);
    }
    let parts: Event = event.field("").await?;
    if let Some(part) = wrong_value(&parts.fields) {
        return Err(refuse(&event, "invalid_params", part).await?);
    }
    let encoded = source.part_of("to_dict", ()).await?;
    let is_bot: Value = source.field("is_bot").await?;
    encoded.put("", "is_bot", &is_bot).await?;
    let restored = own(&event, "SessionSource.from_dict")
        .part_of("", [&encoded])
        .await?;
    restored.set("is_bot", is_bot).await?;
    if let Some(from) = from {
        restore.make("", (&gateway, &restored, from)).await?;
    }
    let Some(app) = gateway.make("_adapter_for_source", [source]).await? else {
        return Err(refuse(&event, "not_found", "adapter").await?);
    };
    let again = gateway.make("_adapter_for_source", [restored]).await?;
    match again {
        Some(again) if again.same(&app).await? => Ok(encoded),
        _ => Err(refuse(&event, "not_found", "adapter_mismatch").await?),
    }
}

/// Checks the message, copies its files and makes the row for the queue.
async fn prepare(call: &Call) -> Step<Option<Live<'_>>> {
    let gateway = Live::argument(call, "runner");
    let event = Live::argument(call, "event");
    let from = "gateway.session_ingress_context:capture_provenance";
    let from = gateway.made_by(from, (&gateway, &event)).await?;
    // The caller can change its message while the gateway asks the chat app about the sender.
    let source = own(&event, "copy")
        .part_of("", [event.child("source").await?])
        .await?;
    let named = json!({"source": source});
    let frozen = own(&event, "_adapter_event")
        .part_of_named("", [&event], named)
        .await?;
    let source = frozen.child("source").await?;
    let scope = own(&event, "_role_checked_scopes");
    let scope = scope.open("", (&gateway, source, &from), json!({})).await?;
    let roles = scope.object()?;
    let known = (&gateway, &frozen, &from, &roles);
    let encoded = own(&event, "_validate_native").make("", known).await;
    let encoded = scope.leave(encoded).await?;
    let mut media = None;
    if frozen.is_on("media_urls").await? {
        media = copy_files(&frozen).await?;
    }
    let known = (gateway, frozen, from, roles, encoded, media);
    own(&event, "_snapshot_native").make("", known).await
}

/// Copies the files of a message in another thread. When the caller goes away, the copies go away after the thread ends.
async fn copy_files<'a>(event: &Live<'a>) -> Step<Option<Live<'a>>> {
    let scope = "gateway.session_ingress_media:_lease_scope.get";
    let scope = event.made_by(scope, ()).await?;
    let owner = match &scope {
        Some(scope) => scope.child("authority").await?,
        None => None,
    };
    let copy = own(event, "capture_native_media");
    let to_thread = own(event, "asyncio.to_thread");
    let work = to_thread
        .later("", (copy, event.part("media_urls").await?))
        .await?;
    let task = if let Some(owner) = &owner {
        let track = event.other("gateway.session_runtime_workers:track_mutation");
        track.later("", (owner, work)).await?
    } else {
        own(event, "asyncio.create_task").later("", [work]).await?
    };
    match own(event, "asyncio.shield").make("", [&task]).await {
        Err(error) => {
            if !error.is_cancel() {
                let clean = "gateway.session_ingress_media:abandon_capture";
                event.function::<Value>(clean, [scope]).await?;
            } else if let (Some(scope), Some(_), Some(task)) = (scope, owner, task) {
                scope.set("abandoned", true).await?;
                let finished = json!({"scope": scope});
                let finished = event.callback(FINISHED, finished, &["done"]).await?;
                task.call::<()>("add_done_callback", [finished]).await?;
            }
            Err(error)
        }
        done => done,
    }
}

async fn snapshot(call: &Call, fields: &Map<String, Value>) -> Step<Value> {
    let gateway = Live::argument(call, "runner");
    let event = Live::argument(call, "event");
    let from = Live::optional(call, "provenance");
    let encoded = if let Some(encoded) = Live::optional(call, "encoded_source") {
        encoded
    } else {
        let known = (&gateway, &event, &from, gateway.given("fresh_roles"));
        own(&event, "_validate_native").part_of("", known).await?
    };
    let none = Value::Null;
    let field = |name: &str| fields.get(name).unwrap_or(&none);
    let source = event.part("source").await?;
    let route: Value = gateway
        .call("session_store._generate_session_key", [&source])
        .await?;
    let mut parts = Map::new();
    for name in EVENT_FIELDS {
        parts.insert(name.to_owned(), field(name).clone());
    }
    let mut row = Map::new();
    row.insert("source".to_owned(), json!(encoded));
    row.insert("route".to_owned(), route.clone());
    row.insert("event".to_owned(), Value::Null);
    row.insert(
        "timestamp".to_owned(),
        event.call("timestamp.isoformat", ()).await?,
    );
    if app_of(fields) == Some("webhook") {
        webhook(&gateway, &source, from.is_some(), &mut row).await?;
    }
    if place_of(fields)
        .and_then(|place| place.get("role_authorized"))
        .is_some_and(is_true)
    {
        row.insert("reauthorize".to_owned(), "roles".into());
    }
    if let Some(from) = &from {
        row.insert("provenance".to_owned(), json!(from));
    }
    for name in CONTEXT_FIELDS {
        if !field(name).is_null() {
            parts.insert(name.to_owned(), field(name).clone());
        }
    }
    if *field("inherit_channel_pin") == true {
        parts.insert("inherit_channel_pin".to_owned(), true.into());
        if is_true(field("_goal_round")) {
            parts.insert("_goal_round".to_owned(), field("_goal_round").clone());
        }
    }
    for name in VOICE_FIELDS {
        if *field(name) == true {
            parts.insert(name.to_owned(), true.into());
        }
    }
    if let Some(data) = app_data(fields).filter(is_true) {
        parts.insert("metadata".to_owned(), data);
    }
    let kind = field("message_type").get("v").unwrap_or(&none);
    if kind != "text" && kind != "command" {
        row.insert("message_type".to_owned(), kind.clone());
    }
    if is_true(field("media_urls")) {
        let media = if let Some(media) = Live::optional(call, "media") {
            Some(media)
        } else {
            own(&event, "capture_native_media")
                .make("", [field("media_urls")])
                .await?
        };
        row.insert("media".to_owned(), json!(media));
        for name in ["media_types", "media_text_inlined"] {
            parts.insert(name.to_owned(), field(name).clone());
        }
        // A row from before this field must stay the same.
        if field("media_filenames")
            .as_array()
            .is_some_and(|names| names.iter().any(is_true))
        {
            parts.insert(
                "media_filenames".to_owned(),
                field("media_filenames").clone(),
            );
        }
    }
    row.insert("event".to_owned(), Value::Object(parts));
    let payload = json!({"text": field("text"), "native_text_v1": row});
    if from.is_some() && !gateway.is_on("config.multiplex_profiles").await? {
        let id = field("message_id");
        if let Some(old) = old_row(&gateway, &payload, &route, id).await? {
            return Ok(old);
        }
    }
    Ok(payload)
}

/// The place that gets the answer of a webhook.
async fn webhook(
    gateway: &Live<'_>,
    source: &Live<'_>,
    has_origin: bool,
    row: &mut Map<String, Value>,
) -> Step<()> {
    let app = gateway.part_of("_adapter_for_source", [source]).await?;
    if !has_origin {
        return Err(refusal("permission_denied"));
    }
    let chat: Value = source.field("chat_id").await?;
    let target = app.make("_delivery_info.get", [&chat]).await?;
    let keep = gateway.other("gateway.platforms.webhook_delivery:snapshot_destination");
    let target = keep.make("", (&app, target)).await?;
    let mark = "gateway.platforms.webhook_delivery:route_digest";
    let mark: Value = gateway.function(mark, (app, chat)).await?;
    row.insert("webhook_delivery".to_owned(), json!(target));
    row.insert("webhook_route".to_owned(), mark);
    row.insert("webhook_identity".to_owned(), json!(1));
    Ok(())
}

/// The same message as an older version of Hermes kept it, when the queue has it already.
async fn old_row(
    gateway: &Live<'_>,
    payload: &Value,
    route: &Value,
    id: &Value,
) -> Step<Option<Value>> {
    let owner = "gateway.session_authorities:active_authority";
    let owner = gateway.other(owner).part_of("", [gateway]).await?;
    let find = "session_store.lookup_by_session_key";
    let Some(entry) = gateway.make(find, [route]).await? else {
        return Ok(None);
    };
    let mut old = payload.clone();
    if let Some(row) = old.get_mut("native_text_v1").and_then(Value::as_object_mut) {
        row.shift_remove("provenance");
    }
    let session: Value = entry.field("session_id").await?;
    let named = json!({"session_id": session, "pending_only": false});
    let store = super::storage(&owner).await?;
    let rows = store.part_of_named("admissions.list", (), named).await?;
    for row in rows.items().await? {
        if row.field::<Value>("request_id").await? == *id {
            let stored = row.child("payload").await?;
            if gateway.function("operator:eq", (stored, &old)).await? {
                return Ok(Some(old));
            }
        }
    }
    Ok(None)
}

/// The arguments with a name that a dictionary has. A text that Rust cannot read stays in Python.
async fn named_of(of: &Live<'_>) -> Step<Map<String, Value>> {
    if let Ok(Dict(all)) = of.field("").await {
        return Ok(all);
    }
    let mut named = Map::new();
    for name in of.function::<Vec<String>>("builtins:list", [of]).await? {
        let value = of.make("__getitem__", [&name]).await?;
        named.insert(name, json!(value));
    }
    Ok(named)
}

/// The message of a row of the queue, for its turn.
async fn restore(call: &Call) -> Step<Live<'_>> {
    let payload = Live::argument(call, "payload");
    let row = payload.part_of("__getitem__", ["native_text_v1"]).await?;
    let source = own(&payload, "restore_native_source");
    let source = source
        .part_of("", (&payload, payload.given("runner")))
        .await?;
    let time: Value = row.call("__getitem__", ["timestamp"]).await?;
    let mut time = own(&payload, "datetime.fromisoformat")
        .part_of("", [time])
        .await?;
    if time.child("tzinfo").await?.is_some() && time.call::<f64>("timestamp", ()).await? == 0.0 {
        // The sender gave no time.
        time = own(&payload, "datetime.now").part_of("", ()).await?;
    }
    let event = row.part_of("__getitem__", ["event"]).await?;
    let mut named = named_of(&event).await?;
    let kind: Value = row.call("get", ("message_type", "text")).await?;
    let media = row.make("get", ("media", super::NONE)).await?;
    let media = own(&payload, "restore_native_media")
        .make("", [media])
        .await?;
    named.insert(
        "text".to_owned(),
        json!(payload.make("__getitem__", ["text"]).await?),
    );
    named.insert("source".to_owned(), json!(source));
    named.insert("timestamp".to_owned(), json!(time));
    let kind = made("gateway.session_envelope:MessageType", &[kind]);
    named.insert("message_type".to_owned(), kind);
    named.insert("media_urls".to_owned(), json!(media));
    let event = own(&payload, "MessageEvent");
    let event = event.part_of_named("", (), Value::Object(named)).await?;
    let restore = "gateway.session_moa_turn:restore_moa_turn";
    payload.function::<Value>(restore, (&row, &event)).await?;
    if row.call("__contains__", ["webhook_delivery"]).await? {
        let target = match row.make("get", ["webhook_delivery"]).await? {
            Some(target) if target.is_true().await? => target.make("get", ["deliver"]).await?,
            _ => None,
        };
        event
            .call::<Value>("set_webhook_delivery_platforms", [target])
            .await?;
    }
    if source.field::<Value>("platform.value").await? == "webhook" {
        event.set("allow_gateway_control", false).await?;
    }
    if row.call("__contains__", ["automation"]).await? {
        restore_automation(&row, &event).await?;
    }
    let is_plain = !event.is_on("internal").await? && !event.is_on("inherit_channel_pin").await?;
    event.set("_restored_native_input", is_plain).await?;
    Ok(event)
}

/// A message that a job of the gateway made, and not a person.
async fn restore_automation(row: &Live<'_>, event: &Live<'_>) -> Step<()> {
    let job = row.part_of("__getitem__", ["automation"]).await?;
    event.set("internal", true).await?;
    // The text of a job is never a command.
    event.set("allow_gateway_control", false).await?;
    let beat: Value = job.call("get", ["heartbeat"]).await?;
    if is_true(&beat) {
        event.set("_heartbeat_session_id", beat).await?;
    }
    let data = json!({
        "gateway_session_key": row.call::<Value>("__getitem__", ["route"]).await?,
        "gateway_session_id": job.call::<Value>("__getitem__", ["owner"]).await?,
    });
    event.set("metadata", data).await?;
    for part in [
        "automation_notification_metadata",
        "automation_display_metadata",
    ] {
        let part = row.other(&format!("gateway.session_automation:{part}"));
        let part = part.make("", [&job]).await?;
        event.call::<()>("metadata.update", [part]).await?;
    }
    let restore = "gateway.session_automation:restore_origin";
    row.function::<Value>(restore, (event, job)).await.map(drop)
}

/// Checks again that the sender may write and that the place belongs to this chat. It changes nothing.
async fn check_route(call: &Call, session: &Value) -> Step<Value> {
    let gateway = Live::argument(call, "runner");
    let payload = Live::argument(call, "payload");
    let row = payload.part_of("__getitem__", ["native_text_v1"]).await?;
    let (place, app) = (
        gateway.given("available_source"),
        Live::optional(call, "adapter"),
    );
    if row.call("__contains__", ["automation"]).await? {
        let check = gateway.other("gateway.session_automation:check_automation_route");
        let known = (&gateway, payload, session, place, app);
        return Ok(json!(check.make("", known).await?));
    }
    let event = own(&payload, "restore_native")
        .part_of("", (&payload, &gateway))
        .await?;
    let from = row.make("get", ["provenance"]).await?;
    let source = event.part("source").await?;
    let scope = own(&event, "_role_checked_scopes");
    let scope = scope
        .open("", (&gateway, &source, &from), json!({}))
        .await?;
    let known = (&gateway, &event, from, scope.object()?);
    let checked = own(&event, "_validate_native").make("", known).await;
    scope.leave(checked).await?;
    let conflict = || refusal("admission_conflict");
    let route: Value = row.call("__getitem__", ["route"]).await?;
    for source in [&source, &place] {
        let own: Value = gateway
            .call("session_store._generate_session_key", [source])
            .await?;
        if own != route {
            return Err(conflict());
        }
    }
    let entry = gateway
        .make("session_store.lookup_by_session_key", [&route])
        .await?;
    let entry = entry.ok_or_else(conflict)?;
    if entry.field::<Value>("session_id").await? != *session {
        return Err(conflict());
    }
    let now = gateway.make("_adapter_for_source", [&source]).await?;
    let app = match (app, now) {
        (Some(app), Some(now)) if now.same(&app).await? => app,
        _ => return Err(refusal("not_found")),
    };
    if source.field::<Value>("platform.value").await? == "webhook" {
        let check = "gateway.platforms.webhook_delivery:validate_destination";
        let target = row.make("get", ["webhook_delivery"]).await?;
        gateway.function::<Value>(check, [target]).await?;
        let mark = "gateway.platforms.webhook_delivery:route_digest";
        let chat: Value = source.field("chat_id").await?;
        let mark: Value = gateway.function(mark, (app, chat)).await?;
        if row.call::<Value>("get", ["webhook_route"]).await? != mark {
            return Err(conflict());
        }
    }
    let items = (source, route);
    Ok(json!(Tuple { items }))
}
