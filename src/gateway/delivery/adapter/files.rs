//! Sends images, voice messages, videos and other files, and tells the chat when a file cannot go there. An app that
//! can do more than text has its own functions for it. The ones here only say in words what is missing.

use serde_json::{Value, json};

use super::{Result, caught, is_true, not_supported, refused, shown, tag};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    delivery::{
        address::platform_name,
        media::{AUDIO, ending},
        objects::translated,
    },
    rules::{
        Rule,
        live::Live,
        values::{AnyText, Dict, Object, Tuple},
    },
};

const DELETE: &str =
    "gateway.platforms.base:BasePlatformAdapter._schedule_ephemeral_delete.<locals>._run_delete";
const LIFE: &str = "ephemeral_system_ttl";
const VIDEOS: [&str; 6] = [".mp4", ".mov", ".avi", ".mkv", ".webm", ".3gp"];
/// The words for these kinds are in the files with the languages.
const KINDS: [&str; 4] = ["audio", "video", "file", "image"];

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:_media_failure_text",
        &[],
        |call, kind: String, file_name: Option<String>| async {
            let any = Live::argument(call, "kind");
            not_sent(&any, &kind, file_name.as_deref()).await
        }
    ),
    flow!(
        "gateway.platforms.base:should_send_media_as_audio",
        &[],
        |call, ext: Option<String>, is_voice: Value| async {
            let app = Live::argument(call, "platform");
            is_audio(app, &ext.unwrap_or_default(), is_true(&is_voice)).await
        }
    ),
    flow!(
        "gateway.platforms.base:unauthorized_action_notice",
        &[],
        |call, platform: Value| async {
            let any = Live::argument(call, "platform");
            let name = platform.get("v").unwrap_or(&platform);
            let name = if is_true(name) {
                shown(name)
            } else {
                "<platform>".to_owned()
            };
            let key = "gateway.unauthorized.action_notice";
            translated(&any, key, json!({"platform": name})).await
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.edit_message",
        &[],
        |_call| not_supported()
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._get_ephemeral_system_ttl_default",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let section = "gateway.platforms.base:_config_section";
            let Dict(settings) = this.function(section, ["display"]).await?;
            let seconds = settings.get(LIFE).cloned().unwrap_or_else(|| 0.into());
            let int = this.other("builtins:int");
            let seconds = int.call::<Value>("", [seconds]);
            Ok(match caught(seconds.await)? {
                Err(error) if is_no_number(&error) => 0.into(),
                seconds => seconds?,
            })
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._schedule_ephemeral_delete",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let names = ["self", "chat_id", "message_id", "ttl_seconds"];
            let known = names.map(|name| (name.to_owned(), json!(Object::argument(name))));
            let known = Value::Object(known.into_iter().collect());
            let Some(delete) = this.callback(DELETE, known, &[]).await? else {
                return Ok(());
            };
            let work = delete.later("", ()).await?;
            let start = this.other("asyncio:create_task");
            match start.later("", [&work]).await {
                Err(error) if error.is("builtins:RuntimeError") => match work {
                    Some(work) => work.run("close", ()).await,
                    None => Ok(()),
                },
                task => task.map(drop),
            }
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._schedule_ephemeral_delete.<locals>._run_delete",
        &[],
        |call, chat_id: Value, message_id: Value, ttl_seconds: f64| async {
            let this = Live::argument(call, "self");
            let message = json!({"chat_id": chat_id, "message_id": message_id});
            let work = async {
                let wait = ttl_seconds.trunc().max(1.0);
                this.other("asyncio:sleep").run("", [wait]).await?;
                this.run_named("delete_message", (), message.clone()).await
            };
            if let Err(error) = caught(work.await)? {
                let (tag, error) = (tag(&this).await?, error.text());
                let (chat, message) = (shown(&chat_id), shown(&message_id));
                tracing::debug!("{tag} Ephemeral delete failed for {chat}/{message}: {error}");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_private_notice",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            this.make_named("send", (), given(&["chat_id", "content"]))
                .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_multiple_images",
        &[],
        |call, human_delay: f64| async {
            send_images(&Live::argument(call, "self"), human_delay).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_image",
        &[],
        |call, image_url: String, caption: Option<String>| async {
            let this = Live::argument(call, "self");
            let text = match caption.filter(|caption| !caption.is_empty()) {
                Some(caption) => format!("{caption}\n{image_url}"),
                None => image_url,
            };
            let mut about = given(&["chat_id"]);
            about["content"] = text.into();
            let result = this.part_of_named("send", (), about).await?;
            let own = this.part("__class__.send_image").await?;
            let common = this.other("gateway.platforms.base:BasePlatformAdapter.send_image");
            // The app has a way for images, but it did not work, so the chat has only the address.
            result
                .set("link_fallback", !own.same(&common).await?)
                .await?;
            Ok(result)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_animation",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let mut about = given(&["chat_id", "caption"]);
            about["image_url"] = json!(Object::argument("animation_url"));
            this.make_named("send_image", (), about).await
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._is_animation_url",
        &[],
        |_call, url: String| {
            let url = url.to_lowercase();
            url.split('?')
                .next()
                .is_some_and(|url| url.strip_suffix(".gif").is_some())
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_voice",
        &[],
        |call| async {
            instead(
                &Live::argument(call, "self"),
                "send_voice",
                "audio",
                "audio_path",
            )
            .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_video",
        &[],
        |call| async {
            instead(
                &Live::argument(call, "self"),
                "send_video",
                "video",
                "video_path",
            )
            .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_document",
        &[],
        |call| async {
            instead(
                &Live::argument(call, "self"),
                "send_document",
                "file",
                "file_path",
            )
            .await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_image_file",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            instead(&this, "send_image_file", "image", "image_path").await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._send_media_fallback_notice",
        &[],
        |call, method: String, kind: String, path: Value, file_name: Option<String>| async {
            let this = Live::argument(call, "self");
            let (tag, path) = (tag(&this).await?, shown(&path));
            // The chat never sees the path, only the name that the caller gives.
            tracing::warn!("{tag} {method} fallback: native {kind} send unavailable for {path}");
            let text = not_sent(&this, &kind, file_name.as_deref()).await?;
            let mut about = given(&["caption"]);
            about["shown_metadata"] = json!(Object::argument("metadata"));
            let args = (Object::argument("chat_id"), text);
            this.make_named("emit_media_warning", args, about).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.emit_warning",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            if !may_warn(&this).await? {
                return Ok(None);
            }
            let args = [Object::argument("chat_id"), Object::argument("content")];
            this.make_named("send", args, given(&[])).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.emit_media_warning",
        &[],
        |call, notice: String, caption: Option<String>| async {
            let this = Live::argument(call, "self");
            let caption = caption.filter(|caption| !caption.is_empty());
            let text = match &caption {
                Some(caption) => format!("{caption}\n{notice}"),
                None => notice.clone(),
            };
            let chat = Object::argument("chat_id");
            let mut about = given(&[]);
            about["metadata"] = json!(Object::argument("shown_metadata"));
            let sent = this
                .make_named("emit_warning", (&chat, text), about)
                .await?;
            if let Some(sent) = sent {
                return Ok(json!(sent));
            }
            // The person switched the warnings off, but the caption is not a warning.
            if let Some(caption) = caption {
                this.run_named("send", (chat, caption), given(&[])).await?;
            }
            Ok(refused(&notice))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.warning_text",
        &[],
        |call| async {
            let is_on = may_warn(&Live::argument(call, "self")).await?;
            Ok(Object::argument(if is_on { "visible" } else { "hidden" }))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.warning_notifications_enabled",
        &[],
        |call, logical_platform: Value| async {
            let this = Live::argument(call, "self");
            let app = if is_true(&logical_platform) {
                this.given("logical_platform")
            } else {
                this.part("platform").await?
            };
            let is_on = "gateway.warning_notifications:warning_notifications_enabled";
            this.function::<Value>(is_on, [app]).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._notify_media_delivery_failure",
        &[],
        |call, media_path: String, is_voice: bool, kind: String| async {
            let this = Live::argument(call, "self");
            let ending = ending(&media_path);
            let app = this.part("platform").await?;
            let text = if is_voice || is_audio(app, &ending, is_voice).await? {
                not_sent(&this, "audio", None).await?
            } else if VIDEOS.contains(&ending.as_str()) {
                not_sent(&this, "video", None).await?
            } else {
                let kind = if kind.is_empty() { "file" } else { &kind };
                not_sent(&this, kind, media_path.rsplit('/').next()).await?
            };
            let args = (Object::argument("chat_id"), text);
            let about = json!({"metadata": Object::argument("metadata")});
            let problem = match caught(this.make_named("emit_warning", args, about).await)? {
                Err(error) => error.text(),
                Ok(Some(sent)) if !sent.is_on("success").await? => {
                    let error: Value = sent.field("error").await?;
                    if error.is_null() {
                        return Ok(());
                    }
                    shown(&error)
                }
                Ok(_) => return Ok(()),
            };
            let tag = tag(&this).await?;
            tracing::debug!("{tag} Could not send media-delivery-failure notice: {problem}");
            Ok(())
        }
    ),
];

/// `except (TypeError, ValueError)`.
fn is_no_number(error: &crate::gateway::rules::HermesError) -> bool {
    error.is("builtins:TypeError") || error.is("builtins:ValueError")
}

/// The arguments of this function with the same names for the next one. All have `reply_to` and `metadata`.
fn given(names: &[&str]) -> Value {
    let names = names.iter().chain(&["reply_to", "metadata"]);
    let given = names.map(|name| ((*name).to_owned(), json!(Object::argument(name))));
    Value::Object(given.collect())
}

/// The words for a file that did not go to the chat.
async fn not_sent(any: &Live<'_>, kind: &str, name: Option<&str>) -> Result<String> {
    let kind = if KINDS.contains(&kind) {
        let key = format!("gateway.notify.media_kind.{kind}");
        translated(any, &key, json!({})).await?
    } else {
        kind.to_owned()
    };
    let text = "gateway.notify.media_delivery_failed";
    match name.filter(|name| !name.is_empty()) {
        Some(name) => {
            let about = json!({"kind": kind, "file_name": name});
            translated(any, &format!("{text}_with_name"), about).await
        }
        None => translated(any, text, json!({"kind": kind})).await,
    }
}

/// Whether a file goes out as sound. Telegram plays only two kinds of files, and a voice message can have any kind.
pub(super) async fn is_audio(app: Live<'_>, ending: &str, is_voice: bool) -> Result<bool> {
    let ending = ending.to_lowercase();
    if !AUDIO.contains(&ending.as_str()) {
        return Ok(false);
    }
    Ok(platform_name(app).await? != "telegram"
        || is_voice
        || [".mp3", ".m4a"].contains(&ending.as_str()))
}

async fn may_warn(this: &Live<'_>) -> Result<bool> {
    let chat = json!({
        "chat_id": Object::argument("chat_id"), "metadata": Object::argument("metadata"),
    });
    let is_on = this.call_named::<Value>(
        "warning_notifications_enabled",
        [Object::argument("logical_platform")],
        chat,
    );
    Ok(is_true(&is_on.await?))
}

/// The text for an app that cannot send this kind of file.
async fn instead<'a>(
    this: &Live<'a>,
    method: &str,
    kind: &str,
    path: &str,
) -> Result<Option<Live<'a>>> {
    let names = [path, "chat_id", "caption", "reply_to", "metadata"].map(Object::argument);
    let [path, chat, caption, reply, metadata] = names;
    let about = if kind == "file" {
        json!({"file_name": Object::argument("file_name")})
    } else {
        json!({})
    };
    let args = (method, kind, path, chat, caption, reply, metadata);
    this.make_named("_send_media_fallback_notice", args, about)
        .await
}

/// Sends images one after the other.
async fn send_images(this: &Live<'_>, delay: f64) -> Result<Value> {
    let images: Vec<Tuple<(String, Option<String>)>> = this.given("images").field("").await?;
    if images.is_empty() {
        return Ok(refused("no images to send"));
    }
    // `is_shown`: the chat has at least a link or a text about it.
    let (mut is_sent, mut is_shown) = (false, false);
    for Tuple {
        items: (url, words),
    } in images
    {
        if delay > 0.0 {
            this.other("asyncio:sleep").run("", [delay]).await?;
        }
        match caught(send_image(this, &url, words.unwrap_or_default()).await)? {
            Ok((sent, shown)) => {
                is_sent |= sent;
                is_shown |= shown;
            }
            Err(error) => {
                let (tag, error) = (tag(this).await?, error.text());
                tracing::error!("{tag} Error sending image: {error}");
            }
        }
    }
    let error = (!is_sent).then_some("all images failed to send");
    Ok(json!({
        (NEW.as_str()): "gateway.platforms.base:SendResult", "args": [],
        "named": {"success": is_sent, "error": error, "link_fallback": is_shown && !is_sent},
    }))
}

/// Sends one image. Says whether the image went out, and whether the chat has something about it.
async fn send_image(this: &Live<'_>, url: &str, words: String) -> Result<(bool, bool)> {
    let hidden = "gateway.platforms.base:safe_url_for_log";
    let hidden: String = this.function(hidden, [url]).await?;
    let (tag, size) = (tag(this).await?, words.chars().count());
    tracing::info!("{tag} Sending image: {hidden} (alt={size} chars)");
    let caption = Some(words).filter(|words| !words.is_empty());
    let mut about = json!({
        "chat_id": Object::argument("chat_id"), "caption": caption,
        "metadata": Object::argument("metadata"),
    });
    let method = if let Some(path) = url.strip_prefix("file://") {
        let AnyText(path) = this.function("urllib.request:url2pathname", [path]).await?;
        about["image_path"] = path.into();
        "send_image_file"
    } else if this.says("_is_animation_url", [url]).await? {
        about["animation_url"] = url.into();
        "send_animation"
    } else {
        about["image_url"] = url.into();
        "send_image"
    };
    let sent = this.part_of_named(method, (), about).await?;
    let is_success = is_true(&sent.field("success").await?);
    let raw: Value = sent.field("raw_response").await?;
    let has_text = raw.get("failure_notice_sent").is_some_and(is_true);
    if !is_success {
        let error = shown(&sent.field("error").await?);
        tracing::error!("{tag} Failed to send image: {error}");
        return Ok((false, has_text));
    }
    Ok((!is_true(&sent.field("link_fallback").await?), true))
}
