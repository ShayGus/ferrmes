//! Sends photos as albums of up to ten.
//!
//! An album that is maybe in the chat never goes out again. When Telegram refuses one, each of its photos goes out
//! alone.

use percent_encoding::percent_decode_str;
use serde_json::{Value, json};

use super::{
    Done,
    adapter::{Adapter, settings},
    errors::{Kind, Problem},
    files::{Rewind, Upload, limits, uploads},
    media::{caption, remove},
    message::needs,
    routes::forget_topic,
    send::{Target, value},
    sent::{Sent, failed, sent},
};
use crate::gateway::{
    delivery::caught,
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Tuple, to_text},
    },
};

/// The most photos in one album.
const MOST: usize = 10;
/// How often an album goes out when Telegram has a fault.
const TRIES: u32 = 3;

/// The address of a photo and its text.
type Photo = Tuple<(String, Option<String>)>;

/// What is known about the photos so far.
#[derive(Default)]
struct Report {
    is_delivered: bool,
    /// One of them is maybe in the chat.
    is_unclear: bool,
    /// The photos that did not get through, with their errors.
    failed: Vec<Tuple<(String, Value)>>,
    /// The ones of them that go out after a pause.
    later: Vec<String>,
    /// The photos that went out as a text with their address.
    linked: Vec<String>,
    /// The photos for another way of the caller.
    refused: Vec<Photo>,
}

impl Report {
    /// Counts the result of one photo. It gives back whether the photo failed.
    fn count(&mut self, address: &str, result: &Sent) -> bool {
        let is_unclear = is_unclear(result);
        let is_sent = result.fields.success;
        self.is_unclear |= is_unclear;
        self.is_delivered |= (is_sent && !result.fields.link_fallback) || is_unclear;
        if is_sent && result.fields.link_fallback {
            self.linked.push(address.to_owned());
        }
        !is_sent && !is_unclear
    }

    fn result(self) -> Sent {
        const FAILED: &str = "all images failed to send";
        let mut result = if self.is_delivered {
            sent(Value::Null)
        } else if self.refused.is_empty() {
            let first = self.failed.first().map(|Tuple { items: (_, error) }| error);
            let error = first.map(|error| to_text(error).unwrap_or_default());
            failed(error.map_or_else(|| FAILED.to_owned(), |error| format!("{FAILED}: {error}")))
        } else {
            failed(Value::Null)
        };
        let has_details = !self.failed.is_empty()
            || !self.linked.is_empty()
            || !self.refused.is_empty()
            || self.is_unclear;
        if has_details {
            result = result.with_raw(json!({
                "failed": self.failed, "deferred": self.later, "linked": self.linked, "refused": self.refused,
                "ambiguous": self.is_unclear,
            }));
        }
        result
    }
}

fn is_unclear(result: &Sent) -> bool {
    ["delivery_uncertain", "ambiguous"]
        .iter()
        .any(|name| is_true(result.detail(name)))
}

/// The path of a photo on this computer.
fn path(address: &str) -> Option<String> {
    let path = address.strip_prefix("file://")?;
    Some(percent_decode_str(path).decode_utf8_lossy().into_owned())
}

/// The photos of one album, ready for the request.
#[derive(Default)]
struct Album<'a> {
    media: Vec<Live<'a>>,
    files: Vec<Live<'a>>,
    /// Smaller copies of photos, only for this request.
    copies: Vec<String>,
    photos: Vec<Photo>,
}

impl<'a> Adapter<'a> {
    async fn wait_like_a_person(&self, wait: &Value) -> Done<()> {
        if wait.as_f64().is_some_and(|wait| wait > 0.0) {
            self.sleep(wait).await
        } else {
            Ok(())
        }
    }

    /// Sends one photo alone. An error is a failed result, so that the next photo can go out.
    async fn send_one(
        &self,
        target: &Target<'_>,
        photo: &Photo,
        metadata: Option<&Dict>,
    ) -> Done<Sent> {
        let Tuple {
            items: (address, text),
        } = photo;
        let text = text.as_deref().filter(|text| !text.is_empty());
        let (method, name, file) = match path(address) {
            Some(path) => ("send_image_file", "image_path", path),
            None => ("send_image", "image_url", address.clone()),
        };
        let named = json!({"chat_id": target.given, name: file, "caption": text, "metadata": metadata.map(|all| &all.0)});
        match caught(self.it.call_named(method, (), named).await)? {
            Ok(result) => Ok(result),
            Err(error) => {
                let shown = Problem::new(&self.it, error).await?.safe_text().await;
                self.note("warning", format!("Photo send failed: {shown}"))
                    .await?;
                Ok(failed(shown))
            }
        }
    }

    /// Writes to the log of the albums.
    async fn note(&self, level: &str, line: String) -> Done<()> {
        let log = self
            .it
            .other("plugins.platforms.telegram.telegram_album:logger");
        log.call(level, ("%s", format!("[{}] {line}", self.name())))
            .await
    }

    async fn send_each(
        &self,
        target: &Target<'_>,
        photos: &[Photo],
        metadata: Option<&Dict>,
        wait: &Value,
        report: &mut Report,
    ) -> Done<()> {
        for (index, photo) in photos.iter().enumerate() {
            if index > 0 {
                self.wait_like_a_person(wait).await?;
            }
            let result = self.send_one(target, photo, metadata).await?;
            let address = &photo.items.0;
            if report.count(address, &result) {
                let error = Some(result.fields.error.clone()).filter(is_true);
                let error = error.unwrap_or_else(|| "send failed".into());
                let shown = path(address).unwrap_or_else(|| address.clone());
                report.failed.push(Tuple {
                    items: (shown, error),
                });
                if is_true(result.detail("deferred_upload")) {
                    report.later.push(address.clone());
                }
            }
        }
        Ok(())
    }

    /// Sends moving pictures one after the other, because they cannot be in an album.
    async fn send_moving(
        &self,
        target: &Target<'_>,
        photos: &[Photo],
        wait: &Value,
    ) -> Done<Report> {
        let mut report = Report::default();
        for Tuple {
            items: (address, text),
        } in photos
        {
            self.wait_like_a_person(wait).await?;
            let text = text.as_deref().filter(|text| !text.is_empty());
            let named = json!({
                "chat_id": target.given, "animation_url": address, "caption": text,
                "metadata": self.it.given("metadata"),
            });
            let result: Sent = match caught(self.it.call_named("send_animation", (), named).await)?
            {
                Ok(result) => result,
                Err(error) => {
                    let shown = Problem::new(&self.it, error).await?.safe_text().await;
                    self.note("error", format!("Error sending image: {shown}"))
                        .await?;
                    continue;
                }
            };
            if report.count(address, &result) {
                let shown = self.shown(&result.fields.error).await?;
                self.note("error", format!("Failed to send image: {shown}"))
                    .await?;
            }
        }
        Ok(report)
    }

    /// Opens the files of one album. The ones that it cannot read are failed photos.
    async fn open_album(
        &self,
        photos: &[Photo],
        album: &mut Album<'a>,
        report: &mut Report,
    ) -> Done<()> {
        for photo in photos {
            let Tuple {
                items: (address, text),
            } = photo;
            let mut source = Value::from(address.as_str());
            if let Some(path) = path(address) {
                if !tokio::fs::try_exists(&path).await.unwrap_or(false) {
                    let line = format!("Skipping missing image in media group: {path}");
                    self.note("warning", line).await?;
                    report.failed.push(Tuple {
                        items: (path, "file not found".into()),
                    });
                    continue;
                }
                let small: Option<String> =
                    self.it.call("_compress_image_to_jpeg", [&path]).await?;
                let small = small.filter(|path| !path.is_empty());
                album.copies.extend(small.clone());
                let open = self.it.other("builtins:open");
                let file = open
                    .part_of("", (small.as_ref().unwrap_or(&path), "rb"))
                    .await;
                let file = match file {
                    Ok(file) => file,
                    Err(error) if !error.is_cancel() => {
                        let shown = Problem::new(&self.it, error).await?.safe_text().await;
                        report.failed.push(Tuple {
                            items: (path, shown.into()),
                        });
                        continue;
                    }
                    Err(error) => return Err(error),
                };
                source = json!(file);
                album.files.push(file);
            }
            let named = json!({"media": source, "caption": caption(text.as_deref())});
            let media = self
                .it
                .other("telegram:InputMediaPhoto")
                .part_of_named("", (), named)
                .await?;
            album.media.push(media);
            album.photos.push(photo.clone());
        }
        Ok(())
    }

    /// Sends one album, up to three times while Telegram has a fault.
    async fn send_album(
        &self,
        target: &Target<'_>,
        album: &Album<'a>,
    ) -> Done<Result<(), Problem<'a>>> {
        let files: Vec<Value> = album.files.iter().map(|file| json!(file)).collect();
        let (limits, most) = self
            .upload_limits(&files.iter().collect::<Vec<_>>())
            .await?;
        let mut named = self.upload_names(target, &Value::Null)?;
        named.extend(limits);
        named.insert("media".to_owned(), json!(album.media));
        let upload = Upload {
            method: (self.it.clone(), "_bot.send_media_group"),
            what: "media group",
            named,
            rewind: Rewind::Files(album.files.clone()),
        };
        for tries in 1.. {
            let sent = self
                .send_to_topic(&target.place, &upload, &most, false)
                .await;
            let Err(error) = caught(sent)? else {
                return Ok(Ok(()));
            };
            let problem = Problem::new(&self.it, error).await?;
            if tries == TRIES || problem.kind().await? != Kind::ServerError {
                return Ok(Err(problem));
            }
            let (wait, shown) = (f64::from(1 << (tries - 1)), problem.safe_text().await);
            let line = format!(
                "Telegram 5xx on media group (attempt {tries}/{TRIES}), resending it in {wait:.1}s: {shown}"
            );
            self.note("warning", line).await?;
            self.sleep(&wait.into()).await?;
            upload.rewind().await?;
        }
        Err(for_python())
    }

    /// The same. When the topic of a forum is gone, the album goes to the chat, and `metadata` loses the topic.
    async fn send_album_to_topic(
        &self,
        chat: &Value,
        album: &Album<'a>,
        metadata: &mut Option<Dict>,
    ) -> Done<Result<(), Problem<'a>>> {
        let known = metadata.clone();
        let target = Target::new(chat, known.as_ref())?;
        let problem = match self.send_album(&target, album).await? {
            Ok(()) => return Ok(Ok(())),
            Err(problem) => problem,
        };
        let is_gone = problem.is_thread_missing()
            && !target.place.is_own_topic()
            && target.thread.is_some()
            && problem.is_bad_request().await;
        let Some(thread) = target.thread.as_ref().filter(|_| is_gone) else {
            return Ok(Err(problem));
        };
        let line = format!(
            "Thread {thread} not found for media group, retrying without message_thread_id"
        );
        self.note("warning", line).await?;
        forget_topic(self, chat, &thread.as_str().into(), &target.place).await?;
        let mut left = target.place.all();
        left.retain(|name, _| !matches!(name.as_str(), "thread_id" | "message_thread_id"));
        for file in &album.files {
            // A file that cannot go back to its start stays as it is.
            drop(caught(file.call::<Value>("seek", [0]).await)?);
        }
        let left = metadata.insert(Dict(left));
        self.send_album(&Target::new(chat, Some(left))?, album)
            .await
    }

    async fn send_photos(
        &self,
        chat: &Value,
        photos: &[Photo],
        mut metadata: Option<Dict>,
        wait: &Value,
        mut report: Report,
        may_go_alone: bool,
    ) -> Done<Sent> {
        let known = metadata.clone();
        let target = Target::new(chat, known.as_ref())?;
        let has_albums = caught(self.it.other("telegram:InputMediaPhoto").child("").await)?;
        if !matches!(has_albums, Ok(Some(_))) {
            self.note(
                "warning",
                "InputMediaPhoto unavailable, sending photos one by one".to_owned(),
            )
            .await?;
            if may_go_alone {
                self.send_each(&target, photos, metadata.as_ref(), wait, &mut report)
                    .await?;
            } else {
                report.refused = photos.to_vec();
            }
            return Ok(report.result());
        }
        let total = photos.len().div_ceil(MOST);
        for (index, chunk) in photos.chunks(MOST).enumerate() {
            if index > 0 {
                self.wait_like_a_person(wait).await?;
            }
            let mut album = Album::default();
            let number = index + 1;
            // The inner errors are the ones of the photos.
            let work: Done<Result<bool, Problem<'_>>> = async {
                self.open_album(chunk, &mut album, &mut report).await?;
                if album.media.is_empty() {
                    return Ok(Ok(false));
                }
                let count = album.media.len();
                let line =
                    format!("Sending media group of {count} photo(s) (chunk {number}/{total})");
                self.note("info", line).await?;
                let sent = self
                    .send_album_to_topic(chat, &album, &mut metadata)
                    .await?;
                Ok(sent.map(|()| true))
            }
            .await;
            let work = caught(work);
            for file in album.files.iter().rev() {
                file.call::<()>("close", ()).await?;
            }
            for copy in album.copies.drain(..) {
                remove(Some(copy)).await;
            }
            let problem = match work? {
                Ok(Ok(is_sent)) => {
                    report.is_delivered |= is_sent;
                    continue;
                }
                Ok(Err(problem)) => problem,
                Err(error) => Problem::new(&self.it, error).await?,
            };
            let shown = problem.safe_text().await;
            if matches!(problem.kind().await?, Kind::Lost | Kind::ServerError) {
                let line = format!(
                    "send_media_group reply lost (chunk {number}/{total}); not resending, it may have been posted: \
                     {shown}"
                );
                self.note("warning", line).await?;
                report.is_delivered = true;
                report.is_unclear = true;
                continue;
            }
            let line = format!(
                "send_media_group refused (chunk {number}/{total}), falling back to per-image: {shown}"
            );
            self.note("warning", line).await?;
            if !may_go_alone {
                // The photos keep their order, so all later ones go the other way too.
                report.refused = album.photos;
                report
                    .refused
                    .extend(photos.iter().skip(number * MOST).cloned());
                break;
            }
            self.send_each(&target, &album.photos, metadata.as_ref(), wait, &mut report)
                .await?;
        }
        Ok(report.result())
    }

    async fn send_all_photos(
        &self,
        chat: &Value,
        photos: Vec<Photo>,
        metadata: Option<Dict>,
        wait: &Value,
    ) -> Done<Value> {
        if !self.is("_bot", false) {
            return value(&failed("Not connected"));
        }
        if photos.is_empty() {
            return value(&failed("no images to send"));
        }
        if let Err(error) = caught(self.it.other("telegram:InputMediaPhoto").child("").await)? {
            let line = format!(
                "InputMediaPhoto unavailable, falling back to per-image send: {}",
                error.text()
            );
            tracing::warn!("[{}] {line}", self.name());
            let send = self
                .it
                .other("gateway.platforms.base:BasePlatformAdapter.send_multiple_images");
            return send
                .call(
                    "",
                    (&self.it, chat, photos, self.it.given("metadata"), wait),
                )
                .await;
        }
        let (mut moving, mut still) = (Vec::new(), Vec::new());
        for photo in photos {
            let address = &photo.items.0;
            let is_moving = !address.starts_with("file://")
                && self.it.call::<bool>("_is_animation_url", [address]).await?;
            if is_moving {
                moving.push(photo);
            } else {
                still.push(photo);
            }
        }
        let known = metadata.clone();
        let target = Target::new(chat, known.as_ref())?;
        let report = self.send_moving(&target, &moving, wait).await?;
        if still.is_empty() {
            let mut result = if report.is_delivered {
                sent(Value::Null)
            } else {
                failed("all images failed to send")
            };
            result.fields.link_fallback = !report.linked.is_empty() && !report.is_delivered;
            if report.is_unclear {
                result = result.with_raw(json!({"ambiguous": true}));
            }
            return value(&result);
        }
        let result = self
            .send_photos(chat, &still, metadata, wait, report, true)
            .await?;
        value(&result)
    }
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_multiple_images",
        needs!(uploads!(""), limits!()),
        |call, chat_id: Value, images: Vec<Photo>, metadata: Option<Dict>, human_delay: Value| async {
            Target::new(&chat_id, metadata.as_ref())?;
            let adapter = Adapter::of(call).with_own_uploads()?;
            adapter
                .send_all_photos(&chat_id, images, metadata, &human_delay)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_album:send_photo_album",
        needs!(uploads!(".adapter."), limits!()),
        |call,
         chat_id: Value,
         photos: Vec<Photo>,
         metadata: Option<Dict>,
         human_delay: Value,
         delivered: bool,
         ambiguous: bool,
         per_photo_fallback: bool,
         linked: Option<Vec<String>>| async {
            Target::new(&chat_id, metadata.as_ref())?;
            let adapter = Adapter::given(call).with_own_uploads()?;
            let report = Report {
                is_delivered: delivered,
                is_unclear: ambiguous,
                linked: linked.unwrap_or_default(),
                ..Report::default()
            };
            adapter
                .send_photos(
                    &chat_id,
                    &photos,
                    metadata,
                    &human_delay,
                    report,
                    per_photo_fallback,
                )
                .await
        }
    ),
];
