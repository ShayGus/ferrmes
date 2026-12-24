//! The pictures and files of an answer: finds them in the text and sends each one in the way of its kind.

use serde_json::{Value, json};

use super::{Result, caught, refused, tag};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    delivery::{
        media::{ending, file_address},
        objects::shown,
        python_text::{len, strip},
        sent::Sent,
        values::is_true,
    },
    python::repr,
    rules::{
        Call, Rule,
        live::Live,
        values::{Object, Tuple, members},
    },
};

const PICTURES: &str = ":_IMAGE_EXTS";
const VIDEOS: &str = ":_VIDEO_EXTS";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._deliver_media_attachments",
        &[PICTURES, VIDEOS],
        |call,
         media_files: Vec<Tuple<(String, bool)>>,
         local_files: Vec<String>,
         force_document_attachments: bool,
         human_delay: f64| async {
            let files = Files::sorted(call, media_files, local_files, force_document_attachments);
            files.send(call, human_delay).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._send_image_batch",
        &[],
        |call| async { send_pictures(call).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._deliver_attachments",
        &[],
        |call, anything_sent: bool| async { deliver(call, anything_sent).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._extract_response_content",
        &[],
        |call, response: String, is_ephemeral_response: bool| async {
            extract(call, &response, is_ephemeral_response).await
        }
    ),
];

/// The files of an answer. A picture goes out with the other pictures.
struct Files {
    pictures: Vec<String>,
    /// The path, whether it is a voice message, and whether the agent named it with a tag.
    others: Vec<(String, bool, bool)>,
}

impl Files {
    fn sorted(
        call: &Call,
        tagged: Vec<Tuple<(String, bool)>>,
        plain: Vec<String>,
        as_documents: bool,
    ) -> Self {
        let is_picture = |path: &str| !as_documents && is_one_of(call, PICTURES, &ending(path));
        let (mut pictures, mut others) = (Vec::new(), Vec::new());
        for Tuple {
            items: (path, is_voice),
        } in tagged
        {
            if !is_voice && is_picture(&path) {
                pictures.push(path);
            } else {
                others.push((path, is_voice, true));
            }
        }
        for path in plain {
            if is_picture(&path) {
                pictures.push(path);
            } else {
                others.push((path, false, false));
            }
        }
        Self { pictures, others }
    }

    async fn send(self, call: &Call, pause: f64) -> Result<()> {
        let this = Live::argument(call, "self");
        let record = this.given("record_delivery");
        if !self.pictures.is_empty() {
            let pictures = self.pictures.iter().map(|path| Tuple {
                items: (file_address(path), ""),
            });
            let pictures: Vec<_> = pictures.collect();
            let args = (this.given("event"), pictures, this.given("metadata"), pause);
            let args = (args.0, args.1, args.2, args.3, &record);
            this.run("_send_image_batch", args).await?;
        }
        let tag = tag(&this).await?;
        let tagged = self.others.iter().filter(|(.., has_tag)| *has_tag).count();
        if tagged > 0 {
            tracing::info!("{tag} Delivering {tagged} non-image MEDIA attachment(s)");
        }
        for (path, is_voice, has_tag) in self.others {
            if pause > 0.0 {
                this.other("asyncio:sleep").run("", [pause]).await?;
            }
            let work = async {
                let sent = send_one(call, &tag, &path, is_voice, has_tag).await?;
                record.run("", [sent]).await
            };
            if let Err(error) = caught(work.await)? {
                let error = error.text();
                record.run("", [refused(&error)]).await?;
                if has_tag {
                    tracing::warn!("{tag} Error sending media: {error}");
                } else {
                    tracing::error!("{tag} Error sending local file {path}: {error}");
                }
            }
        }
        Ok(())
    }
}

fn is_one_of(call: &Call, names: &str, ending: &str) -> bool {
    let names: Value = call.need(names).unwrap_or_default();
    members(&names).is_some_and(|names| names.iter().any(|name| name == ending))
}

/// Sends one file as sound, video or document. Only a file with a tag can be sound.
async fn send_one(
    call: &Call,
    tag: &str,
    path: &str,
    is_voice: bool,
    has_tag: bool,
) -> Result<Value> {
    let this = Live::argument(call, "self");
    let ending = ending(path);
    let place = Object::argument("event.source.chat_id");
    let mut about = json!({"chat_id": place, "metadata": this.given("metadata")});
    let is_sound = async {
        let app = this.part("platform").await?;
        let check = this.other("gateway.platforms.base:should_send_media_as_audio");
        let about = json!({"is_voice": is_voice});
        check.call_named::<bool>("", (app, &ending), about).await
    };
    let method = if has_tag && is_sound.await? {
        about["audio_path"] = path.into();
        about["is_voice"] = is_voice.into();
        "send_voice"
    } else if is_one_of(call, VIDEOS, &ending) {
        if has_tag {
            let place = shown(&this.given("event").field("source.chat_id").await?);
            tracing::info!("{tag} Sending video attachment ({ending}) to {place}");
        }
        about["video_path"] = path.into();
        "send_video"
    } else {
        about["file_path"] = path.into();
        "send_document"
    };
    let sent = Sent::of(call, this.make_named(method, (), about).await?).await?;
    if !sent.success()? {
        let what = if has_tag { "media" } else { "local file" };
        let error = shown(sent.get("error"));
        tracing::warn!("{tag} Failed to send {what} ({ending}): {error}");
        if !sent.has("failure_notice_sent") {
            let args = (Object::argument("event.source.chat_id"), path);
            let about = json!({"is_voice": is_voice, "metadata": this.given("metadata")});
            this.run_named("_notify_media_delivery_failure", args, about)
                .await?;
        }
    }
    Ok(sent.object)
}

/// Sends all pictures together. An error does not go on, but the chat hears about it.
async fn send_pictures(call: &Call) -> Result<()> {
    let this = Live::argument(call, "self");
    let place = || Object::argument("event.source.chat_id");
    let (pictures, topic) = (this.given("images"), this.given("metadata"));
    let about = json!({
        "chat_id": place(), "images": pictures, "metadata": topic,
        "human_delay": this.given("human_delay"),
    });
    let mut sent = None;
    match caught(this.make_named("send_multiple_images", (), about).await)? {
        Ok(None) => {}
        Ok(Some(done)) => sent = Some(done),
        Err(error) => {
            let (tag, error) = (tag(&this).await?, error.text());
            tracing::warn!("{tag} Error batching images: {error}");
            let class = this.other("gateway.platforms.base:SendResult");
            let about = json!({"success": false, "error": error});
            sent = class.make_named("", (), about).await?;
        }
    }
    let result = json!(sent);
    if let Some(done) = sent {
        let has_link: Option<Value> = done.known_field("link_fallback").await?;
        let sent = Sent::of(call, Some(done)).await?;
        if !sent.success()? {
            let (tag, count) = (tag(&this).await?, pictures.length().await?);
            let error = shown(sent.get("error"));
            tracing::warn!("{tag} {count} image(s) not delivered: {error}");
            let marks = ["failure_notice_sent", "linked", "deferred"];
            let is_told = has_link.is_some_and(|link| is_true(&link))
                || marks.iter().any(|mark| sent.has(mark));
            if !is_told {
                let about = json!({"kind": "image", "metadata": topic});
                this.run_named("_notify_media_delivery_failure", (place(), ""), about)
                    .await?;
            }
        }
    }
    let record = this.given("record_delivery");
    record.run("", [&result]).await?;
    let footer = this.other("gateway.platforms.base:send_footer_unless_captioned");
    footer
        .run("", (this, place(), pictures, result, topic, record))
        .await
}

/// Sends the pictures and files on the connection that the app has now. It can be newer than the one of the question.
async fn deliver(call: &Call, anything_sent: bool) -> Result<()> {
    let this = Live::argument(call, "self");
    let (event, parts) = (this.given("event"), this.given("extracted"));
    let (topic, record) = (this.given("metadata"), this.given("record_delivery"));
    let source = event.part("source").await?;
    let now = this.part_of("_final_delivery_adapter", [source]).await?;
    let pause: Value = now.call("_get_human_delay", ()).await?;
    let [pictures, tagged, plain] = [
        parts.part("images").await?,
        parts.part("media_files").await?,
        parts.part("local_files").await?,
    ];
    let tag = tag(&this).await?;
    let count = pictures.length().await?;
    if count > 0 {
        tracing::info!("{tag} Extracted {count} image(s) to send as attachments");
        let args = (&event, &pictures, &topic, &pause, &record);
        now.run("_send_image_batch", args).await?;
    }
    let as_documents: Value = parts.field("force_document_attachments").await?;
    let about = json!({
        "force_document_attachments": as_documents, "human_delay": pause, "metadata": topic,
        "record_delivery": record,
    });
    now.run_named(
        "_deliver_media_attachments",
        (&event, &tagged, &plain),
        about,
    )
    .await?;
    let place: Value = event.field("source.chat_id").await?;
    if parts.is_on("staging_failed").await? {
        let about = json!({"metadata": topic});
        return now
            .run_named("_notify_media_delivery_failure", (place, ""), about)
            .await;
    }
    if anything_sent || count > 0 || plain.is_true().await? || tagged.is_true().await? {
        return Ok(());
    }
    let whole: String = parts.field("pre_extract").await?;
    if !strip(&whole).is_empty() {
        let (size, place) = (len(&whole), shown(&place));
        tracing::error!(
            "{tag} response_delivery_dropped: non-empty response ({size} chars) produced no delivered message or \
             attachment for {place} (empty after extract, recovery yielded nothing)."
        );
    }
    Ok(())
}

/// Takes the pictures and files out of an answer. A path that the agent only writes in its text counts too, unless the
/// chat has that file already.
async fn extract<'a>(
    call: &'a Call,
    answer: &str,
    is_short_lived: bool,
) -> Result<Option<Live<'a>>> {
    let this = Live::argument(call, "self");
    let source = this.given("event").part("source").await?;
    let of_chat = || json!({"session_key": this.given("session_key")});
    let tag = tag(&this).await?;
    let without_tags = async |text: &str| {
        let clean = "gateway.platforms.base:_strip_media_directives";
        let text: String = this.function(clean, [text]).await?;
        Result::<_>::Ok(strip(&text).to_owned())
    };
    let work = async {
        let found: Tuple<(Value, String)> = this.call("extract_media", [answer]).await?;
        let (files, rest) = found.items;
        let files: Vec<Value> = this
            .call_named("filter_media_delivery_paths", [files], of_chat())
            .await?;
        let found: Tuple<(Vec<Value>, String)> = this.call("extract_images", [&rest]).await?;
        let (pictures, text) = found.items;
        let mut text = without_tags(&text).await?;
        if !pictures.is_empty() {
            let (count, size) = (pictures.len(), len(&rest));
            tracing::info!(
                "{tag} extract_images found {count} image(s) in response ({size} chars)"
            );
        }
        let mut plain: Vec<String> = Vec::new();
        if !is_short_lived {
            let found: Value;
            Tuple {
                items: (found, text),
            } = this.call("extract_local_files", [text]).await?;
            plain = this
                .call_named("filter_local_delivery_paths", [found], of_chat())
                .await?;
        }
        Ok((files, rest, pictures, text, plain))
    };
    let work = this.within("_media_delivery_scope", [&source], work);
    let (files, rest, pictures, mut text, mut plain) = work.await?;
    if !plain.is_empty() {
        let old = "_bounded_history_media_paths_for_session";
        let old: Value = this.call(old, [this.given("session_key")]).await?;
        let old = members(&old).cloned().unwrap_or_default();
        let is_old = |path: &String| old.iter().any(|old| old == path.as_str());
        let known: Vec<_> = plain.extract_if(.., |path| is_old(path)).collect();
        if !known.is_empty() {
            let (count, known) = (known.len(), repr(&json!(known)));
            tracing::info!(
                "{tag} Suppressing {count} bare local file path(s) already delivered in this session: {known}"
            );
        }
    }
    if !plain.is_empty() {
        let count = plain.len();
        tracing::info!("{tag} extract_local_files found {count} file(s) in response");
    }
    if text.is_empty() && pictures.is_empty() && plain.is_empty() && files.is_empty() {
        let whole = without_tags(&rest).await?;
        if !whole.is_empty() {
            let place: Value = source.field("chat_id").await?;
            let (size, place) = (len(answer), shown(&place));
            tracing::warn!(
                "{tag} response_delivery_recovered: extract pipeline reduced a non-empty response ({size} chars) to \
                 empty with no attachment; delivering recovered original to {place}"
            );
            text = whole;
        }
    }
    let count = files.len() + plain.len();
    let copy = this.other("gateway.platforms.docker_media_paths:stage_docker_media");
    let copy = copy.call::<Tuple<_>>("", (files, plain, this.given("cleanup")));
    let copies = this
        .within("_media_delivery_scope", [&source], copy)
        .await?;
    let (files, plain): (Vec<Value>, Vec<Value>) = copies.items;
    let parts = json!({
        "text_content": text, "images": pictures, "staging_failed": files.len() + plain.len() < count,
        "media_files": files, "local_files": plain,
        "force_document_attachments": answer.contains("[[as_document]]"), "pre_extract": this.given("response"),
    });
    let parts = json!({
        (NEW.as_str()): "gateway.platforms.base:_ExtractedResponse", "args": [], "named": parts,
    });
    let with_footer = this.other("gateway.platforms.base:footer_onto_photo_caption");
    let pictures = this.other("gateway.platforms.base:_IMAGE_EXTS");
    with_footer.make("", (&this, parts, pictures)).await
}
