//! Messages and files that the bot sends to Teams.

use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::HERE;
use crate::gateway::{
    apps::things::{failed, fields, result},
    commands::{
        function,
        step::{Step, except, new},
    },
    python::{is_true, str_of},
    rules::{HermesError, Rule, live::Live, values::Bytes},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter.send",
        |call| {
            let content: Value = call.get("content")?;
            send(&Live::argument(&call, "self"), &content).await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter.send_typing",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                if is_open(&me).await? {
                    let sign = new(&format!("{HERE}TypingActivityInput"), (), json!({}));
                    let sent = me
                        .call::<IgnoredAny>("_app.send", (me.given("chat_id"), sign))
                        .await;
                    // Without this sign the message comes anyway.
                    except(sent)?.ok();
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._send_card",
        |call| {
            let (me, card) = (Live::argument(&call, "self"), Live::argument(&call, "card"));
            async {
                if !is_open(&me).await? {
                    return Ok(Value::Null);
                }
                let message = me
                    .other("microsoft_teams.api:MessageActivityInput")
                    .part_of("", ())
                    .await?
                    .part_of("add_card", [&card])
                    .await?;
                let args = (me.given("chat_id"), message, card);
                let sent = me.make("_send_via_conv_ref", args).await?;
                Step::Ok(json!(sent))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._send_via_conv_ref",
        |call| { send_to(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._remember_sent",
        |call| {
            let sent = Live::optional(&call, "result");
            keep_id(&Live::argument(&call, "self"), sent.as_ref()).await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._send_media_attachment",
        |call| {
            let source: String = call.get("source")?;
            let (usual, label): (String, String) =
                (call.get("default_mime")?, call.get("media_label")?);
            let caption: Option<String> = call.get("caption")?;
            file(
                &Live::argument(&call, "self"),
                &source,
                usual,
                caption.as_deref(),
                &label,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter.send_image",
        |call| {
            media(
                &Live::argument(&call, "self"),
                "image_url",
                "image/png",
                "image",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter.send_image_file",
        |call| {
            let me = Live::argument(&call, "self");
            let named = json!({
                "chat_id": me.given("chat_id"), "image_url": me.given("image_path"), "caption": me.given("caption"),
                "reply_to": me.given("reply_to"),
            });
            me.part_of_named("send_image", (), named)
                .await
                .map(|sent| json!(sent))
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter.send_video",
        |call| {
            media(
                &Live::argument(&call, "self"),
                "video_path",
                "video/mp4",
                "video",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter.send_voice",
        |call| {
            media(
                &Live::argument(&call, "self"),
                "audio_path",
                "audio/mpeg",
                "voice",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter.send_document",
        |call| {
            let kind = "application/octet-stream";
            media(
                &Live::argument(&call, "self"),
                "file_path",
                kind,
                "document",
            )
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.teams.adapter:TeamsAdapter.get_chat_info",
        &[],
        |call| {
            let chat: Value = call.get("chat_id")?;
            Some(json!({"name": chat, "type": "unknown", "chat_id": chat}).into())
        },
    ),
];

async fn is_open(me: &Live<'_>) -> Step<bool> {
    match me.child("_app").await? {
        Some(app) => app.is_true().await,
        None => Ok(false),
    }
}

/// The number of a message that the bot sent.
pub(super) async fn id_of(sent: Option<&Live<'_>>) -> Step<Value> {
    match sent {
        Some(sent) if sent.is_true().await? => Ok(fields(sent, &["id"]).await?.swap_remove(0)),
        _ => Ok(Value::Null),
    }
}

/// What went wrong. The text of the library can have the address of the proxy with a password in it.
pub(super) async fn problem_of(me: &Live<'_>, error: &HermesError) -> Step<String> {
    let addresses = [
        "https://smba.trafficmanager.net/teams/",
        "https://api.botframework.com/.default",
        "https://login.microsoftonline.com",
    ];
    let ways: Value = me
        .function(&format!("{HERE}env_proxy_for_redaction"), addresses)
        .await?;
    let shown: Value = me
        .function(&format!("{HERE}describe_proxy_error"), (error, ways))
        .await?;
    if is_true(&shown) {
        Ok(str_of(&shown))
    } else {
        me.function("builtins:str", [error]).await
    }
}

fn try_again(problem: &str) -> Value {
    result(json!({"success": false, "error": problem, "retryable": true}))
}

/// Keeps the number of a message of the bot, so that an answer to it needs no name of the bot.
async fn keep_id(me: &Live<'_>, sent: Option<&Live<'_>>) -> Step<()> {
    let Some(sent) = sent else {
        return Ok(());
    };
    let id = fields(sent, &["id"]).await?.swap_remove(0);
    if id.as_str().is_some_and(|id| !id.is_empty()) {
        me.call::<IgnoredAny>("_sent_ids.append", [id]).await?;
    }
    Ok(())
}

async fn send(me: &Live<'_>, content: &Value) -> Step<Value> {
    if !is_open(me).await? {
        return Ok(failed("Teams app not initialized"));
    }
    let content: Value = me.call("format_message", [content]).await?;
    let parts: Vec<String> = me.call("truncate_message", [content]).await?;
    let answered: Option<Value> = me.given("reply_to").field("").await?;
    let answered = answered.map(|answered| str_of(&answered));
    // Python counts more signs as digits, but Teams has only these.
    let answered = answered.filter(|id| {
        !id.is_empty() && id != "0" && id.chars().all(|letter| letter.is_ascii_digit())
    });
    let chat = me.given("chat_id");
    let mut last = Value::Null;
    for part in &parts {
        let work = async {
            let flat = async || me.make("_app.send", (&chat, part)).await;
            let sent = match &answered {
                Some(answered) => {
                    let sent = me.make("_app.reply", (&chat, answered, part)).await;
                    match except(sent)? {
                        Ok(sent) => sent,
                        Err(error) => {
                            // A group takes no answer to one message.
                            tracing::debug!(
                                "Teams reply() failed, falling back to flat send: {}",
                                error.text()
                            );
                            flat().await?
                        }
                    }
                }
                None => flat().await?,
            };
            let id = match &sent {
                Some(sent) => fields(sent, &["id"]).await?.swap_remove(0),
                None => Value::Null,
            };
            me.call::<IgnoredAny>("_remember_sent", [sent]).await?;
            Step::Ok(id)
        };
        match except(work.await)? {
            Ok(id) => last = id,
            Err(error) => return Ok(try_again(&problem_of(me, &error).await?)),
        }
    }
    Ok(result(json!({"success": true, "message_id": last})))
}

/// Sends to a chat that wrote to the bot, else to the number of the chat.
async fn send_to(me: &Live<'_>) -> Step<Value> {
    if me.child("_app").await?.is_none() {
        return Err(HermesError::new(
            "builtins:RuntimeError",
            "Teams app not initialized",
        ));
    }
    let chat = me.given("chat_id");
    let place = me.make("_conv_refs.get", [&chat]).await?;
    let place = match place {
        Some(place) if place.is_true().await? => Some(place),
        _ => None,
    };
    let sent = match place {
        Some(place) => {
            let args = (me.given("activity"), place);
            me.make("_app.activity_sender.send", args).await?
        }
        None => me.make("_app.send", (chat, me.given("fallback"))).await?,
    };
    me.call::<IgnoredAny>("_remember_sent", [&sent]).await?;
    Ok(json!(sent))
}

async fn media(me: &Live<'_>, from: &str, usual: &str, label: &str) -> Step<Value> {
    let args = (me.given("chat_id"), me.given(from), usual);
    let named = json!({"caption": me.given("caption"), "media_label": label});
    me.part_of_named("_send_media_attachment", args, named)
        .await
        .map(|sent| json!(sent))
}

/// Sends a file. One from the web goes as its address, and one of this computer goes inside the message.
async fn file(
    me: &Live<'_>,
    source: &str,
    usual: String,
    caption: Option<&str>,
    label: &str,
) -> Step<Value> {
    if !is_open(me).await? {
        return Ok(failed("Teams app not initialized"));
    }
    let work = async {
        let is_web = ["http://", "https://"]
            .iter()
            .any(|start| source.starts_with(start));
        let path = if is_web {
            source.split('?').next().unwrap_or_default()
        } else {
            source.strip_prefix("file://").unwrap_or(source)
        };
        let kind = me.other("mimetypes:guess_type").part_of("", [path]).await?;
        let kind: Option<String> = kind.value(0).await?;
        let kind = kind.filter(|kind| !kind.is_empty()).unwrap_or(usual);
        let address = if is_web {
            source.to_owned()
        } else {
            let read = me
                .other(&format!("{HERE}Path"))
                .part_of("", [path])
                .await?
                .part("read_bytes")
                .await?;
            let content: Bytes = me
                .function(&format!("{HERE}asyncio.to_thread"), [read])
                .await?;
            format!("data:{kind};base64,{}", BASE64_STANDARD.encode(content.0))
        };
        let named = json!({"content_type": kind, "content_url": address});
        let file = new("microsoft_teams.api:Attachment", (), named);
        let mut message = me
            .other("microsoft_teams.api:MessageActivityInput")
            .part_of("", ())
            .await?
            .part_of("add_attachments", [file])
            .await?;
        if let Some(caption) = caption.filter(|caption| !caption.is_empty()) {
            message = message.part_of("add_text", [caption]).await?;
        }
        let args = (me.given("chat_id"), &message, &message);
        let sent = me.make("_send_via_conv_ref", args).await?;
        Step::Ok(match sent {
            Some(sent) => fields(&sent, &["id"]).await?.swap_remove(0),
            None => Value::Null,
        })
    };
    match except(work.await)? {
        Ok(id) => Ok(result(json!({"success": true, "message_id": id}))),
        Err(error) => {
            let problem = problem_of(me, &error).await?;
            tracing::error!("[teams] send_{label} failed: {problem}");
            Ok(try_again(&problem))
        }
    }
}
