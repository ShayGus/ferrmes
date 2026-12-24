//! Messages that people write to the bot in Google Chat.

use serde_json::{Map, Value, json};

use super::{HERE, problems::is_an_answer, send::kind_of};
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        step::{Step, except, read},
    },
    python::{NoValue, is_true, json_dumps, parse, str_of, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        values::{Bytes, Object, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.google_chat.adapter:_sender_token_key",
        &[],
        |call| Some(key_of_sender(&call.get("msg")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.google_chat.adapter:_mime_for_message_type",
        &[],
        |call| {
            let mime: Option<String> = call.get("mime")?;
            let kind = kind_of_file(&mime.unwrap_or_default());
            Answer::of(&Object::name(&format!("{HERE}MessageType.{kind}")))
        },
    ),
    Rule::plain(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._extract_message_payload",
        &[],
        |call| {
            let found = message_in(&call.get("envelope")?);
            let found =
                found.map(|(message, space, form)| json!({"$tuple": [message, space, form]}));
            Some(json!(found).into())
        },
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._prepare_inbound",
        |call| {
            let (envelope, kind): (Map<String, Value>, Option<String>) =
                (call.get("envelope")?, call.get("ce_type")?);
            take(&Live::argument(&call, "self"), envelope, kind.as_deref())
                .await
                .map(|taken| taken.map(|taken| json!(taken)))
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._handle_pubsub_message",
        |call| {
            let (me, message) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "message"),
            );
            from_the_list(&me, &message).await?
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.dispatch_http_event",
        |call| { from_the_web(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._release_unadmitted",
        |call| {
            let (message, envelope): (Value, Value) = (call.get("msg")?, call.get("envelope")?);
            let me = Live::argument(&call, "self");
            async {
                me.call::<Value>("_dedup.discard", [text_of(message.get("name"))])
                    .await?;
                let space = part(&envelope, "space").or_else(|| part(&message, "space"));
                let space = text_of(space.and_then(|space| space.get("name")));
                let thread = text_of(message["thread"].get("name"));
                if !space.is_empty() && !thread.is_empty() {
                    me.call::<Value>("_thread_count_store.decr", (space, thread))
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._dispatch_message",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                if let Err(error) = except(dispatch(&me).await)? {
                    tracing::error!("[GoogleChat] _dispatch_message failed: {}", error.text());
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._build_message_event",
        |call| {
            let (message, envelope): (Value, Value) = (call.get("msg")?, call.get("envelope")?);
            event(&Live::argument(&call, "self"), &message, &envelope).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._download_attachment",
        |call| {
            let file: Value = call.get("attachment")?;
            keep_file(&Live::argument(&call, "self"), &file).await
        }
    ),
    function!(FETCH_MEDIA, |call| {
        let me = Live::argument(&call, "self");
        let name: Value = call.get("resource_name")?;
        async {
            let request = me
                .part_of("_chat_api.media", ())
                .await?
                .part_of_named("download_media", (), json!({"resourceName": name}))
                .await?;
            let content = me.other("io:BytesIO").part_of("", ()).await?;
            let loader = me
                .other("googleapiclient.http:MediaIoBaseDownload")
                .part_of("", (&content, request))
                .await?;
            loop {
                let step = loader.part_of("next_chunk", ()).await?;
                if is_true(&step.value::<Value>(1).await?) {
                    break;
                }
            }
            let content = content.part_of("getvalue", ()).await?;
            Step::Ok(json!(content))
        }
        .await
    }),
    function!(FETCH_ADDRESS, |call| {
        let me = Live::argument(&call, "self");
        async {
            let session = me
                .other("google.auth.transport.requests:AuthorizedSession")
                .part_of("", [me.given("self._credentials")])
                .await?;
            let args = [me.given("download_uri")];
            let answer = session
                .part_of_named("get", args, json!({"timeout": 30}))
                .await?;
            answer.call::<Value>("raise_for_status", ()).await?;
            let content = answer.part("content").await?;
            Step::Ok(json!(content))
        }
        .await
    }),
];

/// Loads a file with the service of the app. It waits with a whole thread.
const FETCH_MEDIA: &str = "plugins.platforms.google_chat.adapter:GoogleChatAdapter._download_attachment.<locals>._fetch_media";
/// Loads a file from its address, in the same way.
const FILE: &str = "gateway.parked_route_refusal:";
const FETCH_ADDRESS: &str = "plugins.platforms.google_chat.adapter:GoogleChatAdapter._download_attachment.<locals>._fetch_uri";

/// `value.get(name) or None`.
fn part<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.get(name).filter(|part| is_true(part))
}

/// The name of the person for the store of the logins.
fn key_of_sender(message: &Value) -> String {
    let address = text_of(message["sender"].get("email"));
    strip(&address).to_lowercase()
}

/// The kind of a message with only this file.
fn kind_of_file(mime: &str) -> &'static str {
    [
        ("image/", "PHOTO"),
        ("audio/", "AUDIO"),
        ("video/", "VIDEO"),
    ]
    .into_iter()
    .find(|(start, _)| mime.starts_with(start))
    .map_or("DOCUMENT", |(_, name)| name)
}

/// The message, its room and the form of the envelope. Google has two forms, and a program between Google and the
/// gateway has a third one.
fn message_in(envelope: &Value) -> Option<(Value, Value, &'static str)> {
    let or_empty = |value: Option<&Value>| value.cloned().unwrap_or_else(|| json!({}));
    if let Some(inside) = envelope
        .get("chat")
        .and_then(|chat| part(chat, "messagePayload"))
    {
        let message = or_empty(part(inside, "message"));
        let space = or_empty(part(inside, "space").or_else(|| part(&message, "space")));
        return Some((message, space, "workspace_addons"));
    }
    if let Some(message) = envelope
        .get("message")
        .filter(|message| message.is_object())
    {
        if envelope.get("type").is_none_or(|kind| kind != "MESSAGE") {
            return None;
        }
        let space = or_empty(part(envelope, "space").or_else(|| part(message, "space")));
        return Some((message.clone(), space, "native_chat_api"));
    }
    if envelope.get("event_type").is_none() && envelope.get("sender_email").is_none() {
        return None;
    }
    if envelope
        .get("event_type")
        .is_some_and(|kind| kind != "MESSAGE")
    {
        return None;
    }
    let address = text_of(envelope.get("sender_email"));
    let address = strip(&address);
    let text = text_of(envelope.get("text"));
    // The program says when a message is of a bot, and the bot must not answer itself.
    let kind = text_of(envelope.get("sender_type"));
    let kind = if strip(&kind).to_uppercase() == "BOT" {
        "BOT"
    } else {
        "HUMAN"
    };
    let name = if address.is_empty() {
        "unknown"
    } else {
        address
    };
    let shown = match text_of(envelope.get("sender_display_name")) {
        shown if !shown.is_empty() => shown,
        _ if address.is_empty() => "Unknown".to_owned(),
        _ => address.to_owned(),
    };
    let mut message = json!({
        "name": text_of(envelope.get("message_name")),
        "sender": {
            "name": format!("users/relay-{}", name.replace('@', "_at_").replace('.', "_")),
            "email": address, "displayName": shown, "type": kind,
        },
        "text": text, "argumentText": text,
    });
    if let Some(thread) = part(envelope, "thread_name") {
        message["thread"] = json!({"name": thread});
    }
    let kind = envelope.get("space_type").cloned();
    let space = json!({
        "name": text_of(envelope.get("space_name")), "spaceType": kind.unwrap_or_else(|| "SPACE".into()),
    });
    Some((message, space, "relay_flat"))
}

type Taken = Tuple<(Value, Value)>;

/// Takes a message one time. The bot does not read its own messages. `kind` is there only for the list of Google.
async fn take(
    me: &Live<'_>,
    envelope: Map<String, Value>,
    kind: Option<&str>,
) -> Step<Option<Taken>> {
    let mut envelope = Value::Object(envelope);
    let named = [&envelope];
    let found: Option<Tuple<(Value, Value, String)>> = me
        .call(
            "_extract_message_payload",
            (named[0], kind.unwrap_or_default()),
        )
        .await?;
    let Some(found) = found else {
        if let Some(kind) = kind {
            let keys = envelope.as_object().into_iter().flat_map(Map::keys);
            let keys: Value = keys.cloned().collect();
            tracing::debug!(
                "[GoogleChat] Envelope did not match a known message format; ce-type={kind}, keys={}",
                crate::gateway::python::repr(&keys)
            );
        }
        return Ok(None);
    };
    let (mut message, space, _) = found.items;
    if message["sender"]
        .get("type")
        .is_some_and(|kind| kind == "BOT")
    {
        return Ok(None);
    }
    let name = text_of(message.get("name"));
    // Google can send the same message two times.
    if !name.is_empty() && me.call("_dedup.is_duplicate", [&name]).await? {
        if kind.is_some() {
            tracing::debug!("[GoogleChat] Dedup drop for {name}");
        }
        return Ok(None);
    }
    for part in [&mut message, &mut envelope] {
        if part.get("space").is_none() && is_true(&space) {
            part["space"] = space.clone();
        }
    }
    Ok(Some(Tuple {
        items: (message, envelope),
    }))
}

/// A message from the list of Google. An error here would bring the same message again and again.
async fn from_the_list(me: &Live<'_>, message: &Live<'_>) -> Option<Step<()>> {
    let first = async {
        if me.field("_shutting_down").await? {
            message.call::<Value>("nack", ()).await?;
            return Ok(None);
        }
        let content = message.field::<Bytes>("data").await;
        Step::Ok(Some(except(content)?))
    };
    let content = match first.await {
        Ok(Some(content)) => content,
        Ok(None) => return Some(Ok(())),
        Err(error) => return Some(Err(error)),
    };
    let content = content.map_err(|error| error.text());
    let content =
        content.and_then(|content| String::from_utf8(content.0).map_err(|error| error.to_string()));
    let envelope = match content.as_deref().map(parse) {
        Ok(Ok(envelope)) => envelope,
        Ok(Err(NoValue::OnlyPython)) => return None,
        problem => {
            let problem = problem.err().map_or("it is no JSON", String::as_str);
            tracing::error!("[GoogleChat] Could not parse Pub/Sub envelope: {problem}");
            return Some(message.call::<Value>("ack", ()).await.map(|_| ()));
        }
    };
    let work = async {
        if let Err(error) = except(handle(me, message, &envelope).await)? {
            tracing::error!("[GoogleChat] Error in _on_pubsub_message: {}", error.text());
            except(message.call::<Value>("ack", ()).await)?.ok();
        }
        Ok(())
    };
    Some(work.await)
}

async fn handle(me: &Live<'_>, message: &Live<'_>, envelope: &Value) -> Step<()> {
    let about = message.child("attributes").await?;
    let kind = match about {
        Some(about) if about.is_true().await? => about.call("get", ["ce-type"]).await?,
        _ => Value::Null,
    };
    let kind = text_of(Some(&kind));
    if me.field("_debug_raw").await? {
        let text = json_dumps(envelope).unwrap_or_default();
        let text = me
            .function::<String>("agent.redact:redact_sensitive_text", [text])
            .await;
        let text = except(text)?.unwrap_or_else(|_| "<redact filter unavailable>".to_owned());
        let text: String = text.chars().take(2000).collect();
        tracing::debug!("[GoogleChat] RAW envelope (redacted): {text}");
    }
    if kind.contains("membership") || kind.contains("MEMBERSHIP") {
        let about = &envelope["chat"]["membershipPayload"];
        let space = about["space"].get("name").map_or("?".to_owned(), str_of);
        if kind.contains("created") {
            let person = &about["membership"]["member"];
            let own: Value = me.field("_bot_user_id").await?;
            if person["type"] == "BOT" && !is_true(&own) && is_true(&person["name"]) {
                me.set("_bot_user_id", &person["name"]).await?;
                me.call::<Value>("_save_cached_bot_id", [&person["name"]])
                    .await?;
            }
            tracing::info!("[GoogleChat] ADDED_TO_SPACE {space}");
        } else {
            tracing::info!("[GoogleChat] REMOVED_FROM_SPACE {space}");
        }
    } else if kind.contains("widget") || kind.to_lowercase().contains("card") {
        tracing::info!("[GoogleChat] Card/widget event ack'd (v2 feature, deferred)");
    } else {
        let taken: Option<Taken> = me.call("_prepare_inbound", (envelope, &kind)).await?;
        if let Some(taken) = taken {
            let work = me.later("_dispatch_message", taken.items).await?;
            me.call::<Value>("_submit_on_loop", [work]).await?;
        }
    }
    message.call::<Value>("ack", ()).await.map(|_| ())
}

/// A message that Google sends to the web server of the gateway. An error answer brings it again later.
async fn from_the_web(me: &Live<'_>) -> Step<Value> {
    let taken: Option<Taken> = me.call("_prepare_inbound", [me.given("envelope")]).await?;
    let Some(taken) = taken else {
        return Ok(json!({}));
    };
    let scope = me
        .other(&format!("{FILE}retryable_ingress"))
        .open("", (), json!({}))
        .await?;
    let work = async {
        me.call::<Value>("_dispatch_message", &taken.items).await?;
        scope.object()?.field::<bool>("refused").await
    };
    let done = work.await;
    if scope.leave(done).await? {
        me.call::<Value>("_release_unadmitted", &taken.items)
            .await?;
        let error = me
            .other(&format!("{FILE}ParkedRouteRefused"))
            .part_of("", ())
            .await?;
        return Err(HermesError::made(
            &format!("{FILE}ParkedRouteRefused"),
            &error,
        ));
    }
    Ok(json!({}))
}

/// Gives a message to the gateway. The command `/setup-files` never comes to the agent, and it is only for people who
/// may write to the bot.
async fn dispatch(me: &Live<'_>) -> Step<()> {
    let args = (me.given("msg"), me.given("envelope"));
    let Some(event) = me.make("_build_message_event", args).await? else {
        return Ok(());
    };
    let text: Value = event.field("text").await?;
    let text = text_of(Some(&text));
    let text = strip(&text);
    if text.starts_with("/setup-files")
        && let Some(source) = event.child("source").await?
    {
        let parts = [
            "user_id",
            "chat_type",
            "chat_id",
            "thread_id",
            "user_id_alt",
        ];
        let place = read::<Tuple<Vec<Value>>>(&source, &parts);
        let place = place.await?.items;
        let may: Value = me.call("_is_sender_authorized", &place[..3]).await?;
        if may == true {
            let person = Some(&place[4]).filter(|person| is_true(person));
            let named = json!({
                "chat_id": place[2], "thread_id": place[3], "raw_text": text, "sender_email": person,
            });
            let is_done: Value = me
                .call_named("_handle_setup_files_command", (), named)
                .await?;
            if is_true(&is_done) {
                return Ok(());
            }
        }
    }
    me.call::<Value>("handle_message", [event])
        .await
        .map(|_| ())
}

/// The thread of a message. A new message to the bot alone also gets a thread from Google. So only a thread with an
/// older message is a thread for the person.
async fn thread_of(
    me: &Live<'_>,
    space: &str,
    thread: Option<&str>,
    kind: &str,
) -> Step<Option<String>> {
    let count: i64 = match thread {
        Some(thread) if !space.is_empty() => {
            me.call("_thread_count_store.incr", (space, thread)).await?
        }
        _ => 0,
    };
    let thread = thread.filter(|_| kind != "dm" || count > 0);
    if !space.is_empty() {
        if let Some(thread) = thread {
            me.put("_last_inbound_thread", space, thread).await?;
        } else if kind == "dm" {
            me.call::<Value>("_last_inbound_thread.pop", (space, Value::Null))
                .await?;
        }
    }
    Ok(thread.map(ToOwned::to_owned))
}

/// The words of a message, without the name of the bot. A command has only a number, so it gets a name with it.
fn text_in(message: &Value, command: Option<&Value>) -> String {
    let text = match text_of(message.get("argumentText")) {
        text if text.is_empty() => text_of(message.get("text")),
        text => text,
    };
    let text = strip(&text);
    let id = text_of(command.and_then(|command| command.get("commandId")));
    if id.is_empty() || text.starts_with('/') {
        return text.to_owned();
    }
    strip(&format!("/cmd_{id} {text}")).to_owned()
}

/// A message as the gateway knows it.
async fn event(me: &Live<'_>, message: &Value, envelope: &Value) -> Step<Value> {
    let none = json!({});
    let space = part(envelope, "space").or_else(|| part(message, "space"));
    let space = space.unwrap_or(&none);
    let space_name = text_of(space.get("name"));
    let kind = match text_of(space.get("type")) {
        kind if kind.is_empty() => text_of(space.get("spaceType")),
        kind => kind,
    };
    let kind = kind_of(&kind);
    let thread = text_of(message["thread"].get("name"));
    let thread = Some(thread.as_str()).filter(|thread| !thread.is_empty());
    let sender = part(message, "sender").unwrap_or(&none);
    let (name, address) = (text_of(sender.get("name")), text_of(sender.get("email")));
    if !address.is_empty() && !space_name.is_empty() {
        // A file of the agent goes with the login of the last person who wrote.
        let key = key_of_sender(message);
        me.put("_last_sender_by_chat", &space_name, key).await?;
    }
    let command = part(message, "slashCommand");
    let text = text_in(message, command);
    let thread = thread_of(me, &space_name, thread, kind).await?;
    let person = if address.is_empty() { &name } else { &address };
    let files = part(message, "attachment").and_then(Value::as_array);
    let mut files = files.map_or(&[][..], Vec::as_slice);
    if !files.is_empty()
        && me
            .function(&format!("{HERE}authorization_ready"), [me])
            .await?
    {
        let args = (person, kind, &space_name);
        let named = json!({"thread_id": thread});
        let may: Value = me.call_named("_is_sender_authorized", args, named).await?;
        if may != true {
            // The bot loads nothing for a person who may not write to it.
            files = &[];
        }
    }
    let (mut paths, mut types, mut file_kind) = (Vec::new(), Vec::new(), "TEXT");
    for file in files {
        let kept = me
            .call::<Tuple<(Value, Value)>>("_download_attachment", [file])
            .await;
        let (path, mime) = match except(kept)? {
            Ok(kept) => kept.items,
            Err(error) => {
                let text: String = me.function(&format!("{HERE}_exc_text"), [&error]).await?;
                tracing::error!("[GoogleChat] attachment download failed: {text}");
                continue;
            }
        };
        if !is_true(&path) {
            continue;
        }
        let mime = text_of(Some(&mime));
        if file_kind == "TEXT" && text.is_empty() {
            file_kind = kind_of_file(&mime);
        }
        paths.push(path);
        types.push(if mime.is_empty() {
            "application/octet-stream".to_owned()
        } else {
            mime
        });
    }
    if command.is_some() {
        file_kind = "COMMAND";
    }
    let shown = match text_of(sender.get("displayName")) {
        shown if shown.is_empty() => person.clone(),
        shown => shown,
    };
    let space_shown = match text_of(space.get("displayName")) {
        shown if shown.is_empty() => space_name.clone(),
        shown => shown,
    };
    let or_none = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
    let id = part(message, "name");
    let named = json!({
        "chat_id": space_name, "chat_name": space_shown, "chat_type": kind, "user_id": person, "user_name": shown,
        "thread_id": thread, "user_id_alt": or_none(&name), "message_id": id,
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let named = json!({
        "text": text, "message_type": me.other(&format!("{HERE}MessageType.{file_kind}")), "source": source,
        "raw_message": me.given("msg"), "message_id": id, "media_urls": paths, "media_types": types,
    });
    me.other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await
        .map(|event| json!(event))
}

/// Loads a file of a message into the store of the gateway. A file from the drive of a person needs the login of that
/// person, so the bot leaves it out.
async fn keep_file(me: &Live<'_>, file: &Value) -> Step<Value> {
    let mime = text_of(file.get("contentType"));
    let nothing = |mime: &str| json!({"$tuple": [null, mime]});
    let resource = text_of(file["attachmentDataRef"].get("resourceName"));
    let address = text_of(file.get("downloadUri"));
    if file.get("source").is_some_and(|from| from == "DRIVE_FILE") && resource.is_empty() {
        tracing::info!(
            "[GoogleChat] Skipping Drive-picker attachment (no resourceName, would need user-OAuth Drive scope)"
        );
        return Ok(nothing(&mime));
    }
    let in_a_thread = async |work: &str, known: Value| {
        let work = me.callback(work, known, &[]).await?;
        me.other(&format!("{HERE}asyncio.to_thread"))
            .make("", [work])
            .await
    };
    let text_for = async |error: &HermesError, places: &[&str]| {
        let mut args = vec![json!(error)];
        args.extend(places.iter().map(|place| (*place).into()));
        me.function::<String>(&format!("{HERE}_exc_text"), args)
            .await
    };
    let mut content = None;
    if !resource.is_empty() {
        let known = json!({"self": me, "resource_name": resource});
        content = match in_a_thread(FETCH_MEDIA, known).await {
            Err(error) if is_an_answer(me, &error).await? => {
                let text = text_for(&error, &[]).await?;
                tracing::warn!("[GoogleChat] media.download_media failed: {text}");
                None
            }
            content => content?,
        };
    }
    if content.is_none() && !address.is_empty() {
        if !me
            .function::<bool>(&format!("{HERE}_is_google_owned_host"), [&address])
            .await?
        {
            tracing::warn!("[GoogleChat] Rejecting attachment fetch: non-Google host");
            return Ok(nothing(&mime));
        }
        let known = json!({"self": me, "download_uri": address});
        content = match except(in_a_thread(FETCH_ADDRESS, known).await)? {
            Ok(content) => content,
            Err(error) => {
                let text = text_for(&error, &[&address, "https://oauth2.googleapis.com"]).await?;
                tracing::warn!(
                    "[GoogleChat] downloadUri fetch failed (SA tokens often lack access here; this is expected for user-uploaded content): {text}"
                );
                return Ok(nothing(&mime));
            }
        };
    }
    let Some(content) = content else {
        return Ok(nothing(&mime));
    };
    let name = text_of(file.get("name"));
    let name = match name.rsplit('/').next().unwrap_or_default() {
        "" if name.is_empty() => "attachment",
        name => name,
    };
    let ending = name
        .rsplit_once('.')
        .map(|(_, end)| format!(".{}", end.to_lowercase()));
    let store = [
        ("image/", "image", ".jpg"),
        ("audio/", "audio", ".ogg"),
        ("video/", "video", ".mp4"),
    ]
    .into_iter()
    .find(|(start, _, _)| mime.starts_with(start));
    let path: Value = match store {
        Some((_, kind, usual)) => {
            let ending = ending.unwrap_or_else(|| usual.to_owned());
            me.other(&format!("{HERE}cache_{kind}_from_bytes_async"))
                .call_named("", [content], json!({"ext": ending}))
                .await?
        }
        None => {
            me.other(&format!("{HERE}cache_document_from_bytes_async"))
                .call("", (content, name))
                .await?
        }
    };
    Ok(json!({"$tuple": [path, mime]}))
}
