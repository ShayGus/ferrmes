//! Files that the bot sends to Google Chat. Google takes a file only from a person, so the bot sends it with the login
//! of the person who asked. The logins stay objects of Python.

use serde_json::{Map, Value, json};

use super::{
    HERE,
    problems::{is_an_answer, problem},
    send::{body, request},
};
use crate::gateway::{
    apps::{
        text::text_of,
        things::{failed, result, say},
    },
    commands::{
        function,
        step::{Step, except},
    },
    python::is_true,
    rules::{HermesError, Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_image",
        |call| {
            let address: Value = call.get("image_url")?;
            picture(&Live::argument(&call, "self"), &address).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_animation",
        |call| {
            let me = Live::argument(&call, "self");
            let args = (me.given("chat_id"), me.given("animation_url"));
            let named = json!({
                "caption": me.given("caption"), "reply_to": me.given("reply_to"), "metadata": me.given("metadata"),
            });
            me.part_of_named("send_image", args, named)
                .await
                .map(|sent| json!(sent))
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._send_file_reply",
        |call| {
            let me = Live::argument(&call, "self");
            let (chat, others): (Value, Map<String, Value>) =
                (call.get("chat_id")?, call.get("kwargs")?);
            async {
                let args = (me.given("reply_to"), others.get("metadata"));
                let named = json!({"chat_id": chat});
                let thread: Value = me.call_named("_resolve_thread_id", args, named).await?;
                let args = (chat, me.given("path"), me.given("caption"));
                let named = json!({
                    "mime_hint": me.given("mime_hint"), "thread_id": thread,
                    "override_filename": me.given("override_filename"),
                });
                me.part_of_named("_send_file", args, named)
                    .await
                    .map(|sent| json!(sent))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_image_file",
        |call| {
            let me = Live::argument(&call, "self");
            send_as(&me, "image_path", Some("image/*")).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_document",
        |call| { send_as(&Live::argument(&call, "self"), "file_path", None).await }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_voice",
        |call| {
            let me = Live::argument(&call, "self");
            send_as(&me, "audio_path", Some("audio/ogg")).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_video",
        |call| {
            let me = Live::argument(&call, "self");
            send_as(&me, "video_path", Some("video/mp4")).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._refresh_or_none",
        |call| {
            let me = Live::argument(&call, "creds");
            let line: String = call.get("log_msg")?;
            async {
                let args = (
                    me.other(&format!("{LOGIN}refresh_or_none")),
                    &me,
                    me.given("email"),
                );
                let fresh = me
                    .other(&format!("{HERE}asyncio.to_thread"))
                    .make("", args)
                    .await;
                match except(fresh)? {
                    Ok(fresh) => Ok(json!(fresh)),
                    Err(error) => {
                        tracing::debug!("{line}: {}", text_for(&me, &error).await?);
                        Ok(Value::Null)
                    }
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._load_per_user_chat_api",
        |call| {
            let address: String = call.get("email")?;
            service_of(&Live::argument(&call, "self"), &address)
                .await
                .map(|service| json!(service))
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._acquire_user_chat_api",
        |call| {
            let address: Option<String> = call.get("sender_email")?;
            let me = Live::argument(&call, "self");
            async {
                if let Some(address) = address.filter(|address| !address.is_empty()) {
                    let service = me.make("_load_per_user_chat_api", [&address]).await?;
                    if let Some(service) = service {
                        return Ok(json!({"$tuple": [service, address]}));
                    }
                }
                shared_service(&me).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._invalidate_user_creds",
        |call| {
            let person: Option<String> = call.get("identity")?;
            let me = Live::argument(&call, "self");
            async {
                match person.as_deref() {
                    None | Some("") => {}
                    Some(SHARED) => {
                        me.set("_user_chat_api", Value::Null).await?;
                        me.set("_user_credentials", Value::Null).await?;
                    }
                    Some(person) => {
                        for table in ["_user_creds_by_email", "_user_chat_api_by_email"] {
                            me.later(&format!("{table}.pop"), (person, Value::Null))
                                .await?;
                        }
                    }
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._send_file",
        |call| {
            let (path, name): (String, Option<String>) =
                (call.get("path")?, call.get("override_filename")?);
            send_file(&Live::argument(&call, "self"), &path, name).await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._post_attachment_fallback",
        |call| {
            let caption: Option<String> = call.get("caption")?;
            let me = Live::argument(&call, "self");
            tell_about_login(&me, caption.as_deref().unwrap_or_default()).await
        }
    ),
];

/// The module with the login of a person.
pub(super) const LOGIN: &str = "plugins.platforms.google_chat.oauth:";
/// The name of the login that all people of an old setup share.
const SHARED: &str = "__legacy__";

/// The text of an error for the log. An error of the proxy can have its password in it.
async fn text_for(me: &Live<'_>, error: &HermesError) -> Step<String> {
    me.function(&format!("{HERE}_exc_text"), [error]).await
}

async fn send_as(me: &Live<'_>, path: &str, mime: Option<&str>) -> Step<Value> {
    let args = (
        me.given("chat_id"),
        me.given(path),
        me.given("caption"),
        me.given("reply_to"),
        me.given("kwargs"),
        mime,
        me.given_or_none("file_name"),
    );
    me.part_of("_send_file_reply", args)
        .await
        .map(|sent| json!(sent))
}

/// Sends the address of a picture. The app shows the picture itself.
async fn picture(me: &Live<'_>, address: &Value) -> Step<Value> {
    let chat = me.given("chat_id");
    let args = (me.given("reply_to"), me.given("metadata"));
    let named = json!({"chat_id": chat});
    let thread: Value = me.call_named("_resolve_thread_id", args, named).await?;
    let caption: Value = me.given("caption").field("").await?;
    let address = text_of(Some(address));
    let text = if is_true(&caption) {
        format!("{}\n{address}", text_of(Some(&caption)))
    } else {
        address
    };
    let work = async {
        let changed = me
            .make("_consume_typing_card_with_text", (&chat, &text))
            .await?;
        if let Some(changed) = changed {
            return Ok(json!(changed));
        }
        let args = (&chat, body(text.as_str(), &thread));
        me.part_of("_create_message", args)
            .await
            .map(|sent| json!(sent))
    };
    match work.await {
        Err(error) if is_an_answer(me, &error).await? => {
            Ok(failed(&problem(me, &error).await?.text))
        }
        done => done,
    }
}

/// The service of Google with the login of this person.
async fn service_of<'a>(me: &Live<'a>, address: &str) -> Step<Option<Live<'a>>> {
    let known = me.make("_user_chat_api_by_email.get", [address]).await?;
    let login = me.make("_user_creds_by_email.get", [address]).await?;
    if let (Some(known), Some(login)) = (known, login) {
        let args = (
            login,
            address,
            "[GoogleChat] cached per-user refresh raised",
        );
        let Some(login) = me.make("_refresh_or_none", args).await? else {
            me.call::<Value>("_invalidate_user_creds", [address])
                .await?;
            return Ok(None);
        };
        me.put("_user_creds_by_email", address, login).await?;
        return Ok(Some(known));
    }
    let made = match except(login_of(me, Some(address)).await)? {
        Ok(made) => made,
        Err(error) => {
            let text = text_for(me, &error).await?;
            tracing::debug!("[GoogleChat] per-user creds load/build failed for {address}: {text}");
            return Ok(None);
        }
    };
    let Some((login, service)) = made else {
        return Ok(None);
    };
    me.put("_user_creds_by_email", address, login).await?;
    me.put("_user_chat_api_by_email", address, &service).await?;
    Ok(Some(service))
}

/// The login of a person from its file, and the service with it.
pub(super) async fn login_of<'a>(
    me: &Live<'a>,
    address: Option<&str>,
) -> Step<Option<(Live<'a>, Live<'a>)>> {
    let in_a_thread = me.other(&format!("{HERE}asyncio.to_thread"));
    let load = me.other(&format!("{LOGIN}load_user_credentials"));
    let Some(login) = in_a_thread.make("", (load, address)).await? else {
        return Ok(None);
    };
    let build = me.other(&format!("{LOGIN}build_user_chat_service"));
    let service = in_a_thread.part_of("", (build, &login)).await?;
    Ok(Some((login, service)))
}

async fn shared_service(me: &Live<'_>) -> Step<Value> {
    let nothing = json!({"$tuple": [null, null]});
    let Some(service) = me.child("_user_chat_api").await? else {
        return Ok(nothing);
    };
    let args = (
        me.child("_user_credentials").await?,
        Value::Null,
        "[GoogleChat] legacy creds refresh raised",
    );
    let Some(login) = me.make("_refresh_or_none", args).await? else {
        tracing::warn!(
            "[GoogleChat] legacy user-OAuth refresh returned None — evicting fallback creds"
        );
        me.call::<Value>("_invalidate_user_creds", [SHARED]).await?;
        return Ok(nothing);
    };
    me.set("_user_credentials", login).await?;
    Ok(json!({"$tuple": [service, SHARED]}))
}

/// Sends a file with the login of the person whose turn it is. A changed message cannot get a file, so the message "is
/// thinking" gets the caption.
async fn send_file(me: &Live<'_>, path: &str, name: Option<String>) -> Step<Value> {
    if !me.function::<bool>("os.path:exists", [path]).await? {
        return Ok(failed(&format!("file not found: {path}")));
    }
    let name = name.filter(|name| !name.is_empty());
    let name = name.unwrap_or_else(|| match path.rsplit('/').next() {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => "upload.bin".to_owned(),
    });
    let chat = me.given("chat_id");
    let turn = me.other(&format!("{HERE}_TURN_SENDER"));
    let mut person: Value = turn.call("get", ()).await?;
    if person.is_null() {
        person = me.call("_last_sender_by_chat.get", [&chat]).await?;
    }
    let person = Some(person).filter(is_true);
    let found = me.part_of("_acquire_user_chat_api", [person]).await?;
    let person: Value = found.value(1).await?;
    let caption: Value = me.given("caption").field("").await?;
    let caption = text_of(Some(&caption));
    let tell = async || {
        let args = (
            &chat,
            path,
            &name,
            me.given("caption"),
            me.given("thread_id"),
        );
        me.part_of("_post_attachment_fallback", args)
            .await
            .map(|sent| json!(sent))
    };
    let Some(service) = found.item(0).await? else {
        return tell().await;
    };
    let shown = if caption.is_empty() { " " } else { &caption };
    let changed = me
        .make("_consume_typing_card_with_text", (&chat, shown))
        .await;
    if let Err(error) = except(changed)? {
        let text = text_for(me, &error).await?;
        tracing::debug!("[GoogleChat] _send_file pre-patch typing-card failed: {text}");
    }
    let answer = match upload(me, &service, path, &name).await {
        Err(error) if is_an_answer(me, &error).await? => {
            let problem = problem(me, &error).await?;
            if problem.status != 401 && problem.status != 403 {
                return Ok(failed(&problem.text));
            }
            tracing::warn!(
                "[GoogleChat] media.upload auth failure for identity={} (token revoked or scope missing) — falling back to text notice. Status={}",
                text_of(Some(&person)),
                problem.status
            );
            me.call::<Value>("_invalidate_user_creds", [person]).await?;
            return tell().await;
        }
        answer => answer?,
    };
    let Some(file) = answer.get("attachmentDataRef").filter(|file| is_true(file)) else {
        return Ok(failed("upload returned no attachmentDataRef"));
    };
    let mut message = json!({"attachment": [{"attachmentDataRef": file}]});
    if !caption.is_empty() {
        message["text"] = caption.into();
    }
    let thread: Value = me.given("thread_id").field("").await?;
    if is_true(&thread) {
        message["thread"] = json!({"name": thread});
    }
    let work = async {
        let chat: Value = chat.field("").await?;
        let request = service
            .part_of("spaces", ())
            .await?
            .part_of("messages", ())
            .await?
            .part_of_named("create", (), request(&chat, &message))
            .await?;
        let run = request.part("execute").await?;
        let answer: Value = me
            .function(&format!("{HERE}asyncio.to_thread"), [run])
            .await?;
        me.call::<Value>("_track_outbound_thread", (chat, &answer))
            .await?;
        Ok(result(
            json!({"success": true, "message_id": answer.get("name")}),
        ))
    };
    match work.await {
        Err(error) if is_an_answer(me, &error).await? => {
            Ok(failed(&problem(me, &error).await?.text))
        }
        done => done,
    }
}

async fn upload(me: &Live<'_>, service: &Live<'_>, path: &str, name: &str) -> Step<Value> {
    let mime: Option<String> = me.given("mime_hint").field("").await?;
    let mime = mime.filter(|mime| !mime.is_empty());
    let mime = mime.as_deref().unwrap_or("application/octet-stream");
    let named = json!({"mimetype": mime, "resumable": false});
    let file = me
        .other(&format!("{HERE}MediaFileUpload"))
        .part_of_named("", [path], named)
        .await?;
    let named =
        json!({"parent": me.given("chat_id"), "body": {"filename": name}, "media_body": file});
    let request = service
        .part_of("media", ())
        .await?
        .part_of_named("upload", (), named)
        .await?;
    let run = request.part("execute").await?;
    me.function(&format!("{HERE}asyncio.to_thread"), [run])
        .await
}

/// Tells the person how to give the bot a login for files, and where the file is.
async fn tell_about_login(me: &Live<'_>, caption: &str) -> Step<Value> {
    const TEXTS: &str = "platform.google_chat.attachment_fallback.";
    let mut lines = Vec::new();
    for (key, named) in [
        ("header", json!({"filename": me.given("filename")})),
        ("explain", json!({})),
        ("activate", json!({})),
        ("host_path", json!({"path": me.given("path")})),
    ] {
        lines.push(say(me, &format!("{TEXTS}{key}"), named).await?);
    }
    if !caption.is_empty() {
        lines.insert(0, caption.to_owned());
    }
    let text: Value = me.call("warning_text", (lines.join("\n"), caption)).await?;
    if is_true(&text) {
        let thread: Value = me.given("thread_id").field("").await?;
        let sent = me
            .part_of(
                "_create_message",
                (me.given("chat_id"), body(text, &thread)),
            )
            .await;
        if let Err(error) = except(sent)? {
            let text = text_for(me, &error).await?;
            tracing::debug!("[GoogleChat] attachment fallback notice send failed: {text}");
        }
    }
    Ok(failed(
        "google_chat: native attachment requires user OAuth — run /setup-files in chat",
    ))
}
