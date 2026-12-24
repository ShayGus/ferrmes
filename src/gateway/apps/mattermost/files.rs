//! Files on Mattermost: the bot first gives a file to the server, and then a post names it.

use std::path::Path;

use percent_encoding::percent_decode_str;
use serde_json::{Value, json};

use super::{app, own, seconds};
use crate::gateway::{
    apps::kit::{ending, failed, mime_of, sent, text_of},
    commands::step::{Step, except, is_a, log_error},
    python::{first_letters, is_true, str_of, strip},
    rules::{
        Rule,
        live::{Live, Scope},
        macros::plain,
        values::{Items, Truth, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.mattermost.adapter:_url_filename",
        &[],
        |call, url: String, fallback: String| name_in(&url).map_or(fallback, str::to_owned)
    ),
    app!(
        "_upload_file",
        |bot, channel_id: Value, filename: Value, content_type: Value| async {
            give(
                bot,
                channel_id,
                &bot.given("file_data"),
                filename,
                content_type,
            )
            .await
        }
    ),
    app!("send_image", |bot,
                        chat_id: Value,
                        image_url: Value,
                        caption: Value,
                        reply_to: Value,
                        metadata: Value| async {
        let post = (chat_id, image_url, caption, reply_to, "image", metadata);
        bot.call::<Value>("_send_url_as_file", post).await
    }),
    app!(
        "send_image_file",
        |bot,
         chat_id: Value,
         image_path: Value,
         caption: Value,
         reply_to: Value,
         metadata: Value| async {
            let post = (chat_id, image_path, caption, reply_to);
            send_own(bot, post, metadata).await
        }
    ),
    app!("send_voice", |bot,
                        chat_id: Value,
                        audio_path: Value,
                        caption: Value,
                        reply_to: Value,
                        metadata: Value| async {
        let post = (chat_id, audio_path, caption, reply_to);
        send_own(bot, post, metadata).await
    }),
    app!("send_video", |bot,
                        chat_id: Value,
                        video_path: Value,
                        caption: Value,
                        reply_to: Value,
                        metadata: Value| async {
        let post = (chat_id, video_path, caption, reply_to);
        send_own(bot, post, metadata).await
    }),
    app!(
        "send_document",
        |bot,
         chat_id: Value,
         file_path: Value,
         caption: Value,
         file_name: Value,
         reply_to: Value,
         metadata: Value| async {
            let post = (chat_id, file_path, caption, reply_to, file_name, metadata);
            bot.call::<Value>("_send_local_file", post).await
        }
    ),
    app!(
        "_send_local_file",
        |bot,
         chat_id: Value,
         file_path: Value,
         caption: Value,
         reply_to: Value,
         file_name: Value,
         metadata: Value| async {
            let path = str_of(&file_path);
            if !Path::new(&path).exists() {
                tracing::warn!("Mattermost: local file not found, skipping: {path}");
                return Ok(sent(&json!({"success": true, "message_id": null})));
            }
            let name = text_of(Some(&file_name));
            let name = if name.is_empty() {
                name_of(&path)
            } else {
                name
            };
            let kind = mime_of(bot, &name).await?;
            let kind = kind.unwrap_or_else(|| BYTES.to_owned());
            let file = (&chat_id, read(bot, &path).await?, name, kind);
            let id: Value = bot.call("_upload_file", file).await?;
            if !is_true(&id) {
                return Ok(failed("File upload failed"));
            }
            bot.call(
                "_post_with_file",
                (chat_id, id, caption, reply_to, metadata),
            )
            .await
        }
    ),
    app!(
        "_send_url_as_file",
        |bot,
         chat_id: Value,
         url: String,
         caption: Value,
         reply_to: Value,
         kind: String,
         metadata: Value| async {
            let post = Post {
                bot,
                chat: chat_id,
                answers: reply_to,
                metadata,
            };
            post.send_from_web(&url, &caption, &kind).await
        }
    ),
    app!(
        "_load_batch_image",
        |bot, image_url: String, index: usize| async {
            let picture = load(bot, &image_url, index).await?;
            Ok(picture.map(|(bytes, name, kind)| Tuple {
                items: (bytes, name, kind),
            }))
        }
    ),
    app!(
        "send_multiple_images",
        |bot, chat_id: Value, images: Items<Items<Value>>, metadata: Value, human_delay: Value| async {
            let pictures: Vec<_> = images.0.into_iter().map(|Items(items)| items).collect();
            if pictures.is_empty() {
                return Ok(failed("no images to send"));
            }
            let mut batch = Batch {
                post: Post {
                    bot,
                    chat: chat_id,
                    answers: Value::Null,
                    metadata,
                },
                delay: human_delay,
                is_sent: false,
                is_link: false,
            };
            batch.send(&pictures).await
        }
    ),
    app!(
        "_download_attachments",
        |bot, file_ids: Items<Value>| async {
            let (mut paths, mut kinds) = (Vec::new(), Vec::new());
            for id in file_ids.0 {
                match except(fetch(bot, &id).await)? {
                    Ok(Some((path, kind))) => {
                        paths.push(path);
                        kinds.push(kind);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let (id, error) = (str_of(&id), error.text());
                        tracing::warn!("Mattermost: error downloading file {id}: {error}");
                    }
                }
            }
            Ok(Tuple {
                items: (paths, kinds),
            })
        }
    ),
];

const BYTES: &str = "application/octet-stream";
/// How much of a file comes in one step.
const STEP: usize = 65536;
/// A post can name so many files.
const MOST_FILES: usize = 5;
const TRIES: u8 = 3;

/// The name of the file in an address.
fn name_in(url: &str) -> Option<&str> {
    let name = url.rsplit('/').next()?.split('?').next()?;
    Some(name).filter(|name| !name.is_empty())
}

/// `Path(path).name`.
fn name_of(path: &str) -> String {
    let name = Path::new(path).file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The bytes of a file. They stay in Python.
async fn read<'a>(bot: &Live<'a>, path: &str) -> Step<Live<'a>> {
    let path = bot.other("pathlib:Path").part_of("", [path]).await?;
    path.part_of("read_bytes", ()).await
}

async fn send_own(
    bot: &Live<'_>,
    post: (Value, Value, Value, Value),
    metadata: Value,
) -> Step<Value> {
    let named = json!({"metadata": metadata});
    bot.call_named("_send_local_file", post, named).await
}

/// Gives a file to the server. The answer is its id, or nothing.
async fn give(
    bot: &Live<'_>,
    channel: Value,
    bytes: &Live<'_>,
    name: Value,
    kind: Value,
) -> Step<Value> {
    let form = bot.other("aiohttp:FormData").part_of("", ()).await?;
    form.call::<Value>("add_field", ("channel_id", channel))
        .await?;
    let about = json!({"filename": name, "content_type": kind});
    form.call_named::<Value>("add_field", ("files", bytes), about)
        .await?;
    let server: Value = bot.field("_base_url").await?;
    let named = json!({
        "headers": bot.call::<Value>("_auth_header", ()).await?, "data": form, "timeout": seconds(60),
    });
    let url = format!("{}/api/v4/files", str_of(&server));
    let scope = bot.open("_session.post", [url], named).await?;
    let answer = scope.object()?;
    let read = async {
        let status: i64 = answer.field("status").await?;
        if status >= 400 {
            let text = str_of(&answer.call::<Value>("text", ()).await?);
            let text = first_letters(&text, 200);
            tracing::error!("MM file upload → {status}: {text}");
            return Ok(Value::Null);
        }
        let about: Value = answer.call("json", ()).await?;
        Ok(about["file_infos"][0]["id"].clone())
    };
    scope.leave(read.await).await
}

/// The content of an answer. It has a limit for its size.
async fn content<'a>(answer: &Live<'a>, kind: &str) -> Step<Live<'a>> {
    let parts = answer.part_of("content.iter_chunked", [STEP]).await?;
    let read = answer.other("gateway.platforms.base:read_httpx_body_with_limit");
    let named = json!({"media_type": kind, "body": parts});
    read.part_of_named("", [answer], named).await
}

/// Asks for a file of the web. `open` refuses addresses inside of the own network, also after a redirect.
async fn ask<'a>(bot: &Live<'a>, url: &str) -> Step<Scope<'a>> {
    let session: Value = json!(bot.part("_session").await?);
    let get = bot.other("gateway.platforms.helpers:ssrf_checked_aiohttp_get");
    get.open("", (session, url), json!({"timeout": seconds(30)}))
        .await
}

/// One try to load a file of the web.
enum Loaded<'a> {
    File(Live<'a>, String),
    Refused,
    Busy(i64),
}

/// A post with a file that comes from somewhere else.
struct Post<'a, 'b> {
    bot: &'a Live<'b>,
    chat: Value,
    answers: Value,
    metadata: Value,
}

impl<'b> Post<'_, 'b> {
    /// Loads a file and posts it. The address as a text takes its place after a problem.
    async fn send_from_web(&self, url: &str, caption: &Value, kind: &str) -> Step<Value> {
        let bot = self.bot;
        if !bot
            .function::<bool>("utils.url_safety:is_safe_url", [url])
            .await?
        {
            tracing::warn!("Mattermost: blocked unsafe URL (SSRF protection)");
            return self.send_address(url, caption).await;
        }
        let short = first_letters(url, 80);
        for number in 1..=TRIES {
            let error = match self.load(url).await {
                Ok(Loaded::Busy(status)) if number < TRIES => {
                    tracing::debug!(
                        "Mattermost download retry {number}/2 for {short} (status {status})"
                    );
                    None
                }
                Ok(Loaded::File(bytes, mime)) => {
                    let name = name_in(url).map_or_else(|| format!("{kind}.png"), str::to_owned);
                    let file = (&self.chat, bytes, name, mime);
                    let id: Value = bot.call("_upload_file", file).await?;
                    if !is_true(&id) {
                        break;
                    }
                    let post = (&self.chat, id, caption, &self.answers, &self.metadata);
                    return bot.call("_post_with_file", post).await;
                }
                Ok(Loaded::Busy(_) | Loaded::Refused) => break,
                Err(error) => Some(error),
            };
            if let Some(error) = error {
                // The file is too large, or a redirect goes to the own network. That does not change.
                if is_a(bot, &error, &["builtins:ValueError"]).await? {
                    tracing::warn!("Mattermost: refusing {short}: {}", error.text());
                    break;
                }
                if !is_a(
                    bot,
                    &error,
                    &["builtins:TimeoutError", "aiohttp:ClientError"],
                )
                .await?
                {
                    return Err(error);
                }
                if number == TRIES {
                    let error = error.text();
                    tracing::warn!(
                        "Mattermost: failed to download {url} after {number} attempts: {error}"
                    );
                    break;
                }
            }
            own(bot, "asyncio.sleep")
                .call::<Value>("", [1.5 * f64::from(number)])
                .await?;
        }
        self.send_address(url, caption).await
    }

    async fn load(&self, url: &str) -> Step<Loaded<'b>> {
        let scope = ask(self.bot, url).await?;
        let answer = scope.object()?;
        let read = async {
            let status: i64 = answer.field("status").await?;
            if status >= 500 || status == 429 {
                return Ok(Loaded::Busy(status));
            }
            if status >= 400 {
                return Ok(Loaded::Refused);
            }
            let bytes = content(&answer, "image").await?;
            Ok(Loaded::File(bytes, mime_in(&answer, BYTES).await?))
        };
        scope.leave(read.await).await
    }

    /// Posts the address. The mark says that this is not the file itself.
    async fn send_address(&self, url: &str, caption: &Value) -> Step<Value> {
        let text = format!("{}\n{url}", text_of(Some(caption)));
        let post = (&self.chat, strip(&text), &self.answers);
        let named = json!({"metadata": self.metadata});
        let sent = self.bot.part_of_named("send", post, named).await?;
        sent.set("link_fallback", true).await?;
        Ok(json!(sent))
    }
}

async fn mime_in(answer: &Live<'_>, normal: &str) -> Step<String> {
    let mime: Option<String> = answer.field("content_type").await?;
    let mime = mime.filter(|mime| !mime.is_empty());
    Ok(mime.unwrap_or_else(|| normal.to_owned()))
}

/// Reads a picture for a post with more than one: its bytes, its name, and its kind. `None` means that it is not there.
async fn load<'a>(
    bot: &Live<'a>,
    url: &str,
    number: usize,
) -> Step<Option<(Live<'a>, String, String)>> {
    if let Some(path) = url.strip_prefix("file://") {
        let path = percent_decode_str(path).decode_utf8_lossy();
        if !Path::new(path.as_ref()).exists() {
            tracing::warn!("Mattermost: skipping missing image {path}");
            return Ok(None);
        }
        let name = name_of(&path);
        let kind = mime_of(bot, &name).await?;
        let kind = kind.unwrap_or_else(|| "image/png".to_owned());
        return Ok(Some((read(bot, &path).await?, name, kind)));
    }
    if !bot
        .function::<bool>("utils.url_safety:is_safe_url", [url])
        .await?
    {
        tracing::warn!("Mattermost: blocked unsafe image URL in batch");
        return Ok(None);
    }
    let short = first_letters(url, 80);
    let work = async {
        let scope = ask(bot, url).await?;
        let answer = scope.object()?;
        let read = async {
            let status: i64 = answer.field("status").await?;
            if status >= 400 {
                tracing::warn!("Mattermost: failed to download image (HTTP {status}): {short}");
                return Ok(None);
            }
            let bytes = content(&answer, "image").await?;
            Ok(Some((bytes, mime_in(&answer, "image/png").await?)))
        };
        scope.leave(read.await).await
    };
    match except(work.await)? {
        Ok(picture) => Ok(picture.map(|(bytes, kind)| {
            let name = name_in(url).map_or_else(|| format!("image_{number}.png"), str::to_owned);
            (bytes, name, kind)
        })),
        Err(error) => {
            let error = error.text();
            tracing::warn!("Mattermost: download failed for {short}: {error}");
            Ok(None)
        }
    }
}

/// Many pictures. Up to 5 of them go into one post.
struct Batch<'a, 'b> {
    post: Post<'a, 'b>,
    delay: Value,
    is_sent: bool,
    /// The address of a picture went out as a text, so the person needs no other note.
    is_link: bool,
}

impl Batch<'_, '_> {
    async fn send(&mut self, pictures: &[Vec<Value>]) -> Step<Value> {
        let bot = self.post.bot;
        let all = pictures.len().div_ceil(MOST_FILES);
        for (index, part) in pictures.chunks(MOST_FILES).enumerate() {
            let number = index + 1;
            if index > 0 && self.delay.as_f64().is_some_and(|delay| delay > 0.0) {
                own(bot, "asyncio.sleep")
                    .call::<Value>("", [&self.delay])
                    .await?;
            }
            let mut rest = part.to_vec();
            let place = format!("{number}/{all}");
            if let Err(error) = except(self.send_part(part, &mut rest, &place).await)? {
                let text = error.text();
                let text = format!(
                    "Mattermost: multi-image send failed (chunk {place}), falling back: {text}"
                );
                let module = "plugins.platforms.mattermost.adapter";
                log_error(bot, module, "warning", &text, &error).await?;
                self.send_alone(&rest).await?;
            }
        }
        let problem = (!self.is_sent).then_some("all images failed to send");
        let is_link = self.is_link && !self.is_sent;
        Ok(sent(
            &json!({"success": self.is_sent, "error": problem, "link_fallback": is_link}),
        ))
    }

    /// `rest` keeps the pictures that a second way can still send.
    async fn send_part(
        &mut self,
        part: &[Vec<Value>],
        rest: &mut Vec<Vec<Value>>,
        place: &str,
    ) -> Step<()> {
        let Post {
            bot,
            chat,
            metadata,
            ..
        } = &self.post;
        let (mut ids, mut lines) = (Vec::new(), Vec::new());
        for picture in part {
            let url = picture.first().map_or_default(str_of);
            let text = text_of(picture.get(1));
            let loaded = bot.make("_load_batch_image", (&url, ids.len())).await?;
            if loaded.is_none() && !url.starts_with("file://") {
                let text = if text.is_empty() {
                    url
                } else {
                    format!("{text}\n{url}")
                };
                let named = json!({"metadata": metadata});
                let sent = bot.part_of_named("send", (chat, text), named).await?;
                if let Some(place) = rest.iter().position(|other| other == picture) {
                    rest.remove(place);
                }
                self.is_link |= sent.field::<Truth>("success").await?.0;
                continue;
            }
            if !text.is_empty() {
                lines.push(text);
            }
            if let Some(loaded) = loaded {
                let (name, kind): (Value, Value) = (loaded.value(1).await?, loaded.value(2).await?);
                let file = (chat, loaded.item(0).await?, name, kind);
                let id: Value = bot.call("_upload_file", file).await?;
                ids.extend(Some(id).filter(is_true));
            }
        }
        if ids.is_empty() {
            return Ok(());
        }
        let count = ids.len();
        tracing::info!("Mattermost: sending {count} image(s) as single post (chunk {place})");
        let post = (chat, lines.join("\n"), Value::Null, metadata, ids);
        let answer: Option<Value> = bot.call("_post_message", post).await?;
        if answer.is_some_and(|answer| answer.get("id").is_some()) {
            self.is_sent = true;
            return Ok(());
        }
        tracing::warn!("Mattermost: multi-image post failed, falling back");
        self.send_alone(rest).await
    }

    /// Sends each picture in its own post.
    async fn send_alone(&mut self, pictures: &[Vec<Value>]) -> Step<()> {
        let Post {
            bot,
            chat,
            metadata,
            ..
        } = &self.post;
        let base = bot.other("gateway.platforms.base:BasePlatformAdapter.send_multiple_images");
        let pictures: Vec<_> = pictures.iter().map(|items| Tuple { items }).collect();
        let named = json!({"human_delay": self.delay});
        let sent = base
            .part_of_named("", (bot, chat, pictures, metadata), named)
            .await?;
        self.is_sent |= sent.field::<Truth>("success").await?.0;
        self.is_link |= sent.field::<Truth>("link_fallback").await?.0;
        Ok(())
    }
}

/// Loads a file that a person sent, and says where it is. The server wants the token for it, so the tools of the agent
/// cannot load it.
async fn fetch(bot: &Live<'_>, id: &Value) -> Step<Option<(Value, String)>> {
    let id = str_of(id);
    let about: Value = bot.call("_api_get", [format!("files/{id}/info")]).await?;
    let name = about
        .get("name")
        .map_or_else(|| format!("file_{id}"), str_of);
    let kind = about
        .get("mime_type")
        .map_or_else(|| BYTES.to_owned(), str_of);
    let server: Value = bot.field("_base_url").await?;
    let url = format!("{}/api/v4/files/{id}", str_of(&server));
    let headers: Value = bot.call("_auth_header", ()).await?;
    let named = json!({"headers": headers, "timeout": seconds(30)});
    let scope = bot.open("_session.get", [url], named).await?;
    let answer = scope.object()?;
    let read = async {
        let status: i64 = answer.field("status").await?;
        if status >= 400 {
            tracing::warn!("Mattermost: failed to download file {id}: HTTP {status}");
            return Ok(None);
        }
        let bytes = content(&answer, "attachment").await?;
        let base = |name: &str| {
            bot.other(&format!(
                "gateway.platforms.base:cache_{name}_from_bytes_async"
            ))
        };
        let or = |normal: &str| {
            Some(ending(&name))
                .filter(|end| !end.is_empty())
                .unwrap_or(normal.to_owned())
        };
        let path = if kind.starts_with("image/") {
            base("image").call("", (bytes, or(".png"))).await?
        } else if kind.starts_with("audio/") {
            base("audio").call("", (bytes, or(".ogg"))).await?
        } else {
            base("document").call("", (bytes, &name)).await?
        };
        Ok(Some((path, kind.clone())))
    };
    scope.leave(read.await).await
}
