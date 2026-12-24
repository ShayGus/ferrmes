//! A send without a running bot: for `hermes send`, for the tool that sends messages, and for timed jobs.
//!
//! It makes its own client for one message, and gives the text the same form as the gateway does. The result says if
//! something can be in the chat, so that nobody sends the same message two times.

use std::path::Path;

use percent_encoding::percent_decode_str;
use serde_json::{Map, Value, json};

use super::{
    ADAPTER, Done,
    cuts::formatted,
    errors::{Kind, Problem, explained, given},
    ids,
    markdown::to_telegram,
    media::remove,
    network::public,
    plain::{plain as without_signs, shows_nothing},
    routes::topic,
    send::SIGNS,
    start::nested,
    words::units,
};
use crate::gateway::{
    access::ask::is_a,
    delivery::{
        PICTURES, VIDEOS, caption_of, caught, chunks::Measure, ending, file_address,
        objects::shown, without_passwords,
    },
    pattern::{Pattern, place},
    python::{is_true, str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, NEW, Object, Tuple, members, to_text},
    },
};

const MODULE: &str = "plugins.platforms.telegram.standalone";
const OUTBOUND: &str = "plugins.platforms.telegram.telegram_outbound";
const LOUDNESS: &str = "$env:HERMES_TELEGRAM_NOTIFICATIONS";
const BASE: &str = "gateway.platforms.base";
/// The sign on an error of the upload itself. Only then the file can be in the chat.
const IS_UPLOAD: &str = "_hermes_telegram_media_request_error";
const TRIES: u32 = 3;
const MOST_CAPTION: usize = 1024;
/// The most letters in one message, as Telegram counts them.
const MOST_TEXT: i64 = 4096;
/// The normal limit of time for an upload.
const WAIT: f64 = 60.0;
const VOICES: [&str; 2] = [".ogg", ".opus"];
/// Telegram shows only these sounds in its player.
const SONGS: [&str; 2] = [".mp3", ".m4a"];

/// All tags that Telegram knows. Another word in such signs is only text.
static TAG: Pattern = Pattern::new(
    r#"</?(?:blockquote|tg-spoiler|tg-emoji|strong|strike|code|span|ins|del|pre|em|b|i|u|s|a)(?:\s(?:[^>"']|"[^"]*"|'[^']*')*)?>"#,
    "i",
);
static ENTITY: Pattern = Pattern::new(r"&(?:#\d+|#x[0-9a-fA-F]+|[a-zA-Z]+);", "");

/// A name of the module. A test can replace it.
fn here(name: &str) -> String {
    format!("{MODULE}:{name}")
}

fn outbound(name: &str) -> String {
    format!("{OUTBOUND}:{name}")
}

fn error_of(text: String) -> Map<String, Value> {
    [("error".to_owned(), text.into())].into_iter().collect()
}

/// The text of an error without passwords.
async fn safe(near: &Live<'_>, text: &str) -> Done<String> {
    let text: String = near
        .function(&here("redact_sensitive_text"), [text])
        .await?;
    Ok(without_passwords(&text))
}

/// The wait before the same request goes out again. `None` is the end: the message can be in the chat, or Telegram will
/// refuse it again.
async fn wait_after(problem: &Problem<'_>, tries: u32) -> Done<Option<f64>> {
    Ok(match problem.kind().await? {
        Kind::Flood => {
            let wait = problem.field("retry_after").await?;
            let near = problem.near();
            let wait = near.function::<f64>("builtins:float", [wait]).await;
            Some(wait.map_or(1.0, |wait| wait.max(0.0)))
        }
        Kind::Unsent | Kind::ServerError => Some(f64::from(1_u32 << tries)),
        _ => None,
    })
}

/// `bot.send_message`, up to `most` times. The outcome notes each try that can be in the chat.
async fn send<'a>(
    bot: &Live<'a>,
    outcome: Option<&Live<'a>>,
    most: u32,
    named: &Map<String, Value>,
) -> Done<Option<Live<'a>>> {
    for tries in 0..most {
        let sent = bot.make_named("send_message", (), named.clone().into());
        let error = match caught(sent.await)? {
            Ok(message) => return Ok(message),
            Err(error) => error,
        };
        let problem = Problem::new(bot, error).await?;
        if let Some(outcome) = outcome
            && matches!(problem.kind().await?, Kind::Lost | Kind::ServerError)
        {
            outcome.call::<()>("ambiguous", ()).await?;
        }
        let wait = wait_after(&problem, tries).await?;
        let Some(wait) = wait.filter(|_| tries + 1 < most) else {
            return Err(problem.error);
        };
        let shown = safe(bot, &problem.shown).await?;
        tracing::warn!(
            "Transient Telegram send failure (attempt {}/{most}), retrying in {wait:.1}s: {shown}",
            tries + 1
        );
        bot.function::<()>(&here("asyncio.sleep"), [wait]).await?;
    }
    Ok(None)
}

/// A part of the text that goes out as one message.
struct Part<'t> {
    text: &'t str,
    form: &'t Value,
    is_html: bool,
}

/// A file that goes out.
struct File<'f> {
    path: &'f str,
    is_voice: bool,
    as_document: bool,
    caption: Option<&'f str>,
    form: &'f Value,
    is_html: bool,
    route: &'f Map<String, Value>,
}

impl File<'_> {
    /// The word for the method of the bot and for its argument.
    fn way(&self, ending: &str) -> &'static str {
        if !self.as_document && PICTURES.contains(&ending) {
            "photo"
        } else if VIDEOS.contains(&ending) {
            "video"
        } else if self.is_voice && VOICES.contains(&ending) {
            "voice"
        } else if SONGS.contains(&ending) {
            "audio"
        } else {
            "document"
        }
    }
}

/// A chat with its own client.
struct Alone<'a> {
    bot: Live<'a>,
    chat: Value,
    outcome: Option<Live<'a>>,
}

impl<'a> Alone<'a> {
    async fn send_as(
        &self,
        text: &str,
        form: &Value,
        route: &Map<String, Value>,
    ) -> Done<Option<Live<'a>>> {
        let mut named = route.clone();
        named.insert("chat_id".to_owned(), self.chat.clone());
        named.insert("text".to_owned(), text.into());
        named.insert("parse_mode".to_owned(), form.clone());
        send(&self.bot, self.outcome.as_ref(), TRIES, &named).await
    }

    /// Sends one message. A topic that is gone leaves the route, also for the next messages. When Telegram does not
    /// understand the signs, the text goes out in a simpler form.
    async fn send_part(
        &self,
        part: &Part<'_>,
        route: &mut Map<String, Value>,
    ) -> Done<Option<Live<'a>>> {
        let near = &self.bot;
        let error = match caught(self.send_as(part.text, part.form, route).await)? {
            Ok(message) => return Ok(message),
            Err(error) => error,
        };
        let problem = Problem::new(near, error).await?;
        if problem.is_thread_missing()
            && let Some(thread) = without_topic(route)
        {
            tracing::warn!(
                "Thread {thread} not found in _send_telegram, retrying without message_thread_id"
            );
            return self.send_as(part.text, part.form, route).await;
        }
        if !problem.is_wrong_text(SIGNS).await? {
            return Err(problem.error);
        }
        let (form, text) = (shown(part.form), safe(near, &problem.shown).await?);
        tracing::warn!("Parse mode {form} failed in _send_telegram, falling back: {text}");
        if !part.is_html {
            let text = without_signs(part.text);
            return self.send_as(&text, &Value::Null, route).await;
        }
        let text = to_telegram(near, part.text).await?;
        if units(&text) <= MOST_TEXT {
            match caught(self.send_as(&text, &"MarkdownV2".into(), route).await)? {
                Ok(message) => return Ok(message),
                Err(error) => {
                    let problem = Problem::new(near, error).await?;
                    if !problem.is_wrong_text(SIGNS).await? {
                        return Err(problem.error);
                    }
                }
            }
        }
        self.send_as(part.text, &Value::Null, route).await
    }

    /// Asks a tool of the computer about a file. Without the tool, the file goes out without the answer.
    async fn ask_tool<T: serde::de::DeserializeOwned>(
        &self,
        tool: &str,
        args: Value,
    ) -> Done<Option<T>> {
        let mut all = vec![json!(Object::name(&format!("{ADAPTER}:{tool}")))];
        all.extend(args.as_array().into_iter().flatten().cloned());
        let answer = self.bot.function::<Option<T>>("asyncio:to_thread", all);
        Ok(caught(answer.await)?.ok().flatten())
    }

    /// Sends one file. When Telegram refuses the topic or the signs of the caption, it goes out without them.
    async fn send_file(&self, file: &File<'_>) -> Done<Option<Live<'a>>> {
        let near = &self.bot;
        let ending = ending(file.path);
        let way = file.way(&ending);
        let is_note = file.is_voice && VOICES.contains(&ending.as_str());
        let mut named = file.route.clone();
        if let Some(caption) = file.caption.filter(|_| !is_note) {
            named.insert("caption".to_owned(), caption.into());
            named.insert("parse_mode".to_owned(), file.form.clone());
        }
        if is_note || SONGS.contains(&ending.as_str()) {
            let length =
                self.ask_tool::<Value>("_probe_voice_duration_seconds", json!([file.path]));
            named.extend(length.await?.map(|length| ("duration".to_owned(), length)));
        }
        let mut picture = None;
        if VIDEOS.contains(&ending.as_str())
            && let Some(Dict(shape)) = self
                .ask_tool("_probe_video_geometry", json!([file.path]))
                .await?
            && !shape.is_empty()
        {
            // Telegram looks into small videos only. Without this, a large one shows as a square.
            let args = json!([file.path, shape.get("duration")]);
            named.extend(shape);
            picture = self
                .ask_tool::<String>("_video_thumbnail_jpeg", args)
                .await?;
            named.extend(
                picture
                    .clone()
                    .map(|path| ("thumbnail".to_owned(), path.into())),
            );
        }
        let count = "gateway.platforms.helpers:media_upload_seconds";
        let more: f64 = near
            .function(count, [[Some(file.path), picture.as_deref()]])
            .await?;
        named.insert("read_timeout".to_owned(), (WAIT + more.max(0.0)).into());
        if more > 0.0 {
            named.insert("write_timeout".to_owned(), (WAIT + more).into());
        }
        let open = near.other("builtins:open");
        let result = async {
            let content = open.open("", (file.path, "rb"), json!({})).await?;
            let object = content.object()?;
            let sent = self.upload(&object, way, named, file.is_html).await;
            content.leave(sent).await
        };
        let result = result.await;
        remove(picture).await;
        result
    }

    async fn upload(
        &self,
        content: &Live<'a>,
        way: &str,
        mut named: Map<String, Value>,
        is_html: bool,
    ) -> Done<Option<Live<'a>>> {
        let error = match caught(self.upload_same(content, way, &named).await)? {
            Ok(message) => return Ok(message),
            Err(error) => error,
        };
        let problem = Problem::new(&self.bot, error).await?;
        if problem.is_thread_missing()
            && named.get("message_thread_id").is_some_and(is_true)
            && let Some(thread) = without_topic(&mut named)
        {
            tracing::warn!(
                "Thread {thread} not found for media send, retrying without message_thread_id"
            );
        } else if named.get("parse_mode").is_some_and(is_true)
            && problem.is_wrong_text(&["parse", "caption"]).await?
        {
            let shown = safe(&self.bot, &problem.shown).await?;
            tracing::warn!("Caption parse failed for media send, retrying plain: {shown}");
            named.shift_remove("parse_mode");
            if !is_html && let Some(Value::String(caption)) = named.get_mut("caption") {
                *caption = without_signs(caption);
            }
        } else {
            return Err(problem.error);
        }
        content.call::<Value>("seek", [0]).await?;
        self.upload_same(content, way, &named).await
    }

    /// Sends the same upload again, while surely nothing is in the chat.
    async fn upload_same(
        &self,
        content: &Live<'a>,
        way: &str,
        named: &Map<String, Value>,
    ) -> Done<Option<Live<'a>>> {
        let near = &self.bot;
        let mut named = named.clone();
        named.insert("chat_id".to_owned(), self.chat.clone());
        named.insert(way.to_owned(), json!(content));
        for tries in 1..=TRIES {
            let sent = near.make_named(&format!("send_{way}"), (), named.clone().into());
            let error = match caught(sent.await)? {
                Ok(message) => return Ok(message),
                Err(error) => error,
            };
            let problem = Problem::new(near, error).await?;
            if tries == TRIES || !matches!(problem.kind().await?, Kind::Unsent | Kind::ServerError)
            {
                let sign = (&problem.error, IS_UPLOAD, true);
                near.function::<()>("builtins:setattr", sign).await?;
                return Err(problem.error);
            }
            let (wait, shown) = (1_u32 << (tries - 1), problem.safe_text().await);
            tracing::warn!(
                "[Telegram] media upload not sent (attempt {tries}/{TRIES}), retrying in {wait}s: {shown}"
            );
            let sleep = "plugins.platforms.telegram.telegram_media_retry:asyncio.sleep";
            near.function::<()>(sleep, [f64::from(wait)]).await?;
            content.call::<Value>("seek", [0]).await?;
        }
        Ok(None)
    }
}

/// Takes the topic out of a route, and gives its number.
fn without_topic(route: &mut Map<String, Value>) -> Option<String> {
    let thread = route.get("message_thread_id")?;
    if thread.is_null() {
        return None;
    }
    let thread = shown(thread);
    route.shift_remove("message_thread_id");
    Some(thread)
}

/// Telegram refuses the whole message for one wrong sign, so all signs that are no tag become text.
fn with_safe_signs(text: &str) -> String {
    fn safe(text: &str, result: &mut String) {
        let (mut done, end) = (0, text.len()..text.len());
        let ends = ENTITY.all(text).map(|found| place(&found)).chain([end]);
        for entity in ends {
            for letter in text[done..entity.start].chars() {
                match letter {
                    '&' => result.push_str("&amp;"),
                    '<' => result.push_str("&lt;"),
                    '>' => result.push_str("&gt;"),
                    letter => result.push(letter),
                }
            }
            result.push_str(&text[entity.clone()]);
            done = entity.end;
        }
    }
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    for tag in TAG.all(text).map(|found| place(&found)) {
        safe(&text[done..tag.start], &mut result);
        result.push_str(&text[tag.clone()]);
        done = tag.end;
    }
    safe(&text[done..], &mut result);
    result
}

/// The text without its Markdown code. A tag in code is only an example.
fn without_code(text: &str) -> String {
    let (mut result, mut done) = (String::new(), 0);
    for code in super::code::regions(text, false) {
        result.push_str(&text[done..code.start]);
        done = code.end;
    }
    result + &text[done..]
}

/// The addresses of Telegram for one send. It does not ask other name servers, because that takes time.
async fn addresses(near: &Live<'_>, extra: &Value) -> Done<Vec<String>> {
    let is_off: String = near
        .function(
            &here("os.getenv"),
            ("HERMES_TELEGRAM_DISABLE_FALLBACK_IPS", ""),
        )
        .await?;
    if matches!(
        strip(&is_off).to_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    ) {
        return Ok(Vec::new());
    }
    let own = extra.get("fallback_ips").unwrap_or(&Value::Null);
    let own: Vec<String> = match own {
        Value::String(own) => own.split(',').map(str::to_owned).collect(),
        own => members(own).into_iter().flatten().map(str_of).collect(),
    };
    let own = own.iter().flat_map(|own| own.split(','));
    let own = public(own);
    if own.is_empty() {
        let seeds = "plugins.platforms.telegram.telegram_network:SEED_FALLBACK_IPS";
        return near.other(seeds).field("").await;
    }
    Ok(own)
}

/// The client of one send. It is the same as the one of the gateway. If this fails, it is the normal one of the library.
async fn make_bot(call: &Call) -> Done<Live<'_>> {
    let network = |name: &str| format!("plugins.platforms.telegram.telegram_network:{name}");
    let near = Live::name(call, "telegram:Bot");
    let extra: Value = call.get("extra").unwrap_or_default();
    // Without the library, there is no such name, and the caller tells the person.
    near.function::<bool>("builtins:callable", [&near]).await?;
    let mut named: Map<String, Value> = near.function(&network("bot_api_urls"), [&extra]).await?;
    named.insert("token".to_owned(), json!(Object::argument("token")));
    let mut proxy = Value::Null;
    let work = async {
        let server = extra.get("base_url").cloned().unwrap_or_default();
        let addresses = if is_true(&server) {
            Vec::new()
        } else {
            addresses(&near, &extra).await?
        };
        let hosts = nested(&network("proxy_target_hosts"), &json!([server, addresses]));
        let wish = json!({"target_hosts": hosts, "configured": extra.get("proxy_url")});
        let find = near.other(&format!("{BASE}:resolve_proxy_url"));
        proxy = find.call_named("", ["TELEGRAM_PROXY"], wish).await?;
        if is_true(&proxy) {
            let shown =
                near.function::<String>(&format!("{BASE}:safe_proxy_url_for_log"), [&proxy]);
            let shown = shown.await?;
            tracing::info!("send_message: standalone Telegram send routed through proxy {shown}");
        }
        let check = nested(&network("telegram_verify"), &json!([extra, null]));
        let wish = json!({"fallback_ips": addresses, "proxy_url": proxy, "verify": check});
        let make = near.other(&network("build_ptb_requests"));
        let class = Object::name("telegram.request:HTTPXRequest");
        let both = make.part_of_named("", [class], wish).await?;
        let mut named = named.clone();
        named.insert("request".to_owned(), json!(both.item(0).await?));
        named.insert("get_updates_request".to_owned(), json!(both.item(1).await?));
        near.part_of_named("", (), named.into()).await
    };
    let error = match caught(work.await)? {
        Ok(bot) => return Ok(bot),
        Err(error) => error,
    };
    // The address of the proxy can have a password. Then the log gets a text without it, and not the place of the error.
    let hidden: Option<String> = near
        .function(&format!("{BASE}:describe_proxy_error"), (&error, &proxy))
        .await?;
    let trace = hidden.is_none().then(|| error.clone());
    let shown = match hidden.filter(|hidden| !hidden.is_empty()) {
        Some(hidden) => hidden,
        None => safe(&near, &Problem::new(&near, error).await?.shown).await?,
    };
    let line = "send_message: failed to build the Telegram request (%s), using PTB defaults";
    let trace = trace.map_or_else(|| false.into(), |error| json!(error));
    near.other(&here("logger"))
        .call_named::<()>("warning", (line, shown), json!({"exc_info": trace}))
        .await?;
    near.part_of_named("", (), named.into()).await
}

/// What the caller wants to send.
struct Wish<'a> {
    near: Live<'a>,
    call: &'a Call,
    text: String,
    files: Vec<Value>,
    topic: Value,
    as_document: bool,
    without_previews: bool,
    rings: Value,
    outcome: Live<'a>,
    /// The number of the last message, if there is one. An upload without an answer has no number.
    last: Option<Value>,
    warnings: Vec<Value>,
}

/// The path of a file, and whether it is a voice message.
fn file_of(file: &Value) -> Done<(&str, bool)> {
    let parts = members(file).ok_or_else(for_python)?;
    let path = parts.first().and_then(Value::as_str);
    Ok((
        path.ok_or_else(for_python)?,
        parts.get(1).is_some_and(is_true),
    ))
}

/// The full paths, if these are only photos and two or more. Else it is empty.
fn photos(files: &[Value]) -> Done<Vec<String>> {
    let mut paths = Vec::new();
    for file in files.iter().filter(|_| files.len() > 1) {
        let (path, is_voice) = file_of(file)?;
        let ending = ending(path);
        let is_photo = PICTURES.contains(&ending.as_str()) && ending != ".gif";
        if is_voice || !is_photo || !Path::new(path).exists() {
            return Ok(Vec::new());
        }
        let path = std::path::absolute(path).map_err(|_| for_python())?;
        paths.push(path.to_str().ok_or_else(for_python)?.to_owned());
    }
    Ok(paths)
}

impl<'a> Wish<'a> {
    async fn note(&mut self, message: Option<Live<'a>>) -> Done<Value> {
        self.last = match message {
            Some(message) => Some(message.known_field("message_id").await?.unwrap_or_default()),
            None => None,
        };
        Ok(self.last.clone().unwrap_or_default())
    }

    fn warn(&mut self, warning: String) {
        self.warnings.push(warning.into());
    }

    fn with_warnings(&self, mut answer: Map<String, Value>) -> Map<String, Value> {
        if !self.warnings.is_empty() {
            answer.insert("warnings".to_owned(), self.warnings.clone().into());
        }
        answer
    }

    fn success(&self, more: Map<String, Value>) -> Map<String, Value> {
        let mut answer = Map::new();
        answer.insert("success".to_owned(), true.into());
        answer.insert("platform".to_owned(), "telegram".into());
        answer.insert(
            "chat_id".to_owned(),
            self.call.get("chat_id").unwrap_or_default(),
        );
        answer.extend(more);
        self.with_warnings(answer)
    }

    async fn failure(&self, text: &str, never_sent: bool) -> Done<Map<String, Value>> {
        let error = error_of(safe(&self.near, text).await?);
        let named = json!({"never_sent": never_sent});
        let answer = self.outcome.call_named::<Dict>("failure", [error], named);
        Ok(answer.await?.0)
    }

    /// The names that the messages of this send have: the topic and the sound.
    async fn route(&self) -> Done<Map<String, Value>> {
        let mut route = Map::new();
        if let Some(topic) = topic(
            (!self.topic.is_null())
                .then(|| str_of(&self.topic))
                .as_deref(),
        )? {
            route.insert("message_thread_id".to_owned(), topic.into());
        }
        let mode: String = self
            .near
            .function(&outbound("resolve_notifications_mode"), ())
            .await?;
        if mode == "important" && !is_true(&self.rings) {
            route.insert("disable_notification".to_owned(), true.into());
        }
        Ok(route)
    }

    /// Sends the text as a rich message, if the settings and the text allow it.
    async fn send_rich(&self, bot: &Live<'a>) -> Done<Option<Map<String, Value>>> {
        let own: Value = self.call.get("extra").unwrap_or_default();
        let own = if is_true(&own) {
            json!([Object::argument("extra")])
        } else {
            json!([])
        };
        let more = json!({"disable_link_previews": self.without_previews});
        let extra = json!({(NEW.as_str()): "builtins:dict", "args": own, "named": more});
        let named = json!({"thread_id": self.topic, "notify": self.rings});
        let send = self.near.other(&outbound("send_rich_standalone"));
        let args = (bot, extra, Object::argument("chat_id"), &self.text);
        let Some(result) = send.make_named("", args, named).await? else {
            return Ok(None);
        };
        let details: Value = result.field("raw_response").await?;
        if !result.field::<bool>("success").await? {
            let error = str_of(&result.field("error").await?);
            let is_clear = details.get("never_sent") == Some(&Value::Bool(true));
            let text = format!("Telegram send failed: {error}");
            return self.failure(&text, is_clear).await.map(Some);
        }
        let id: Value = result.field("message_id").await?;
        let mut answer = self.success([("message_id".to_owned(), id)].into_iter().collect());
        if details.get("sent_as_file").is_some_and(is_true) {
            let warning = "Message was longer than the Telegram split cap; sent it as a file";
            answer.insert("warnings".to_owned(), json!([warning]));
        }
        Ok(Some(answer))
    }

    /// Two or more photos go out as an album. The ones that Telegram refuses come back, and go out one by one.
    async fn send_album(&mut self, bot: &Live<'a>, has_caption: bool) -> Done<()> {
        if self.as_document || has_caption {
            return Ok(());
        }
        let paths = photos(&self.files)?;
        if paths.is_empty() {
            return Ok(());
        }
        let named = json!({"thread_id": self.topic, "notify": self.rings});
        let extra: Value = self.call.get("extra").unwrap_or_default();
        let extra = if is_true(&extra) {
            json!(Object::argument("extra"))
        } else {
            json!({})
        };
        let send = self.near.other(&outbound("send_album_standalone"));
        let args = (bot, extra, Object::argument("chat_id"), paths);
        let result = send.part_of_named("", args, named).await?;
        let details: Value = result.field("raw_response").await?;
        let rows = |name: &str| {
            details
                .get(name)
                .and_then(members)
                .cloned()
                .unwrap_or_default()
        };
        let (failed, refused) = (rows("failed"), rows("refused"));
        for row in &failed {
            let row = members(row).ok_or_else(for_python)?;
            let [path, error] = [0, 1].map(|index| row.get(index).map_or_default(str_of));
            let text = format!("Failed to send Telegram photo {path}: {error}");
            self.warn(safe(&self.near, &text).await?);
        }
        if details.get("ambiguous").is_some_and(is_true) {
            self.outcome.call::<()>("ambiguous", ()).await?;
            let warning = "Telegram never confirmed a photo album; it may already be in the chat, so it was not resent";
            self.warn(warning.to_owned());
        }
        let is_sent: bool = result.field("success").await?;
        if !is_sent && failed.is_empty() && refused.is_empty() {
            let error = str_of(&result.field("error").await?);
            let text = format!("Failed to send Telegram photo album: {error}");
            self.warn(safe(&self.near, &text).await?);
        }
        self.files = refused
            .into_iter()
            .map(|path| json!([path, false]))
            .collect();
        if is_sent && self.last.is_none() {
            self.last = Some(Value::Null);
        }
        Ok(())
    }

    /// Notes that a file did not get through. One that can be in the chat counts as sent.
    async fn note_failure(&mut self, path: &str, error: HermesError) -> Done<()> {
        let problem = Problem::new(&self.near, error).await?;
        let is_upload = problem.field(IS_UPLOAD).await?;
        let is_maybe_sent = is_true(&is_upload) && problem.kind().await? == Kind::Lost;
        let more = if is_maybe_sent {
            " (Telegram may still deliver it; do not resend)"
        } else {
            ""
        };
        let text = format!("Failed to send media {path}: {}{more}", problem.shown);
        let text = safe(&self.near, &text).await?;
        tracing::error!("{text}");
        self.warn(text);
        if is_maybe_sent && self.last.is_none() {
            self.last = Some(Value::Null);
        }
        Ok(())
    }

    async fn send(&mut self) -> Done<Map<String, Value>> {
        let near = self.near.clone();
        if shows_nothing(&self.text) {
            self.text.clear();
        }
        let format = near.function(&here("_telegram_format"), [&self.text]);
        let Tuple {
            items: (mut text, form, is_html),
        }: Tuple<(String, Value, bool)> = format.await?;
        let args = ["token", "extra"].map(Object::argument);
        let bot = near.other(&here("_telegram_bot")).part_of("", args).await?;
        let chat: Value = self.call.get("chat_id").ok_or_else(for_python)?;
        let alone = Alone {
            chat: ids::chat(&chat).ok_or_else(for_python)?,
            outcome: Some(self.outcome.clone()),
            bot,
        };
        let route = self.route().await?;
        let mut texts = route.clone();
        if self.without_previews {
            texts.insert("disable_web_page_preview".to_owned(), true.into());
        }
        if !self.text.is_empty()
            && self.files.is_empty()
            && let Some(answer) = self.send_rich(&alone.bot).await?
        {
            return Ok(answer);
        }
        let mut caption = None;
        if caption_of(Some(&self.text), &self.files, MOST_CAPTION).is_some() && units(&text) <= 1024
        {
            caption = Some(std::mem::take(&mut text));
        }
        let parts = if strip(&text).is_empty() {
            Vec::new()
        } else if is_html {
            let cut = near.other(&format!("{BASE}:BasePlatformAdapter.truncate_message"));
            let count = json!({"len_fn": Object::name(&format!("{BASE}:utf16_len"))});
            cut.call_named("", (&text, MOST_TEXT), count).await?
        } else {
            formatted(&text, MOST_TEXT, Measure::Utf16)
        };
        for text in &parts {
            let form = &form;
            let message = alone
                .send_part(
                    &Part {
                        text,
                        form,
                        is_html,
                    },
                    &mut texts,
                )
                .await?;
            let id = self.note(message).await?;
            self.outcome.call::<()>("landed", [id]).await?;
        }
        self.send_album(&alone.bot, caption.is_some()).await?;
        for file in std::mem::take(&mut self.files) {
            let (path, is_voice) = file_of(&file)?;
            if !Path::new(path).exists() {
                let warning = format!("Media file not found, skipping: {path}");
                tracing::warn!("{warning}");
                self.warn(warning);
                if self.last.is_none() {
                    // The file is gone, but the person must still get its text.
                    self.send_caption(&alone, &mut caption, &form, &texts)
                        .await?;
                }
                continue;
            }
            let args = (&alone.bot, &alone.chat, path, is_voice);
            let named = json!({
                "caption": caption, "parse_mode": form, "has_html": is_html, "thread_kwargs": route,
                "force_document": self.as_document,
            });
            let send = near.other(&here("_telegram_send_one_media"));
            match caught(send.make_named("", args, named).await)? {
                Ok(message) => {
                    self.note(message).await?;
                }
                Err(error) => self.note_failure(path, error).await?,
            }
        }
        let Some(last) = &self.last else {
            let error = "No deliverable text or media remained after processing MEDIA tags";
            return Ok(self.with_warnings(error_of(error.to_owned())));
        };
        let mut more = Map::new();
        if !last.is_null() {
            more.insert("message_id".to_owned(), str_of(last).into());
        }
        let Dict(all) = self.outcome.call("split_fields", ()).await?;
        more.extend(all);
        Ok(self.success(more))
    }

    /// Sends the text of a file that is not there.
    async fn send_caption(
        &mut self,
        alone: &Alone<'a>,
        caption: &mut Option<String>,
        form: &Value,
        route: &Map<String, Value>,
    ) -> Done<()> {
        let Some(text) = caption.as_deref() else {
            return Ok(());
        };
        let alone = Alone {
            bot: alone.bot.clone(),
            chat: alone.chat.clone(),
            outcome: None,
        };
        match caught(alone.send_as(text, form, route).await)? {
            Ok(message) => {
                self.note(message).await?;
                *caption = None;
            }
            Err(error) => {
                let problem = Problem::new(&self.near, error).await?;
                let shown = safe(&self.near, &problem.shown).await?;
                tracing::warn!("Telegram caption-fallback send failed for missing media: {shown}");
            }
        }
        Ok(())
    }

    /// The answer for an error. `retryable` says that surely nothing is in the chat.
    async fn refusal(&self, error: HermesError) -> Done<Map<String, Value>> {
        let near = &self.near;
        if is_a(near, &error, &["builtins:ImportError"]).await? {
            let how: String = near.function(&here("install_hint"), ["telegram"]).await?;
            let mut answer = error_of(format!("python-telegram-bot not installed. Run: {how}"));
            answer.insert("retryable".to_owned(), true.into());
            return Ok(answer);
        }
        let problem = Problem::new(near, error).await?;
        let is_clear = matches!(
            problem.kind().await?,
            Kind::Refused | Kind::Flood | Kind::Unsent
        );
        let text = format!("Telegram send failed: {}", problem.shown);
        self.failure(&text, self.last.is_none() && is_clear).await
    }
}

async fn send_all(call: &Call) -> Done<Map<String, Value>> {
    let near = Live::name(call, MODULE);
    let topic: Value = call.get("thread_id").unwrap_or_default();
    if is_true(&topic) {
        let shown = str_of(&topic);
        let number = strip(&shown).trim_start_matches('-');
        let is_number = !number.is_empty() && number.chars().all(char::is_numeric);
        if !strip(&shown).is_empty() && !is_number {
            let text = format!(
                "Telegram topic '{shown}' is a name, not a thread id: a direct send cannot resolve named topics. Use \
                 telegram:<chat_id>:<numeric thread id>, or deliver through a cron job while the gateway is running."
            );
            let mut answer = error_of(safe(&near, &text).await?);
            answer.insert("retryable".to_owned(), true.into());
            return Ok(answer);
        }
    }
    let yes = |name: &str| call.get::<Value>(name).is_some_and(|value| is_true(&value));
    let outcome = near.other("gateway.platforms._shared:DeliveryOutcome");
    let mut wish = Wish {
        text: call
            .get::<Option<String>>("message")
            .ok_or_else(for_python)?
            .unwrap_or_default(),
        files: call
            .get::<Option<Vec<Value>>>("media_files")
            .ok_or_else(for_python)?
            .unwrap_or_default(),
        topic,
        as_document: yes("force_document"),
        without_previews: yes("disable_link_previews"),
        rings: call.get("notify").unwrap_or_default(),
        outcome: outcome.part_of("", ()).await?,
        last: None,
        warnings: Vec::new(),
        near,
        call,
    };
    let result = wish.send().await;
    match caught(result)? {
        Ok(answer) => Ok(answer),
        Err(error) => wish.refusal(error).await,
    }
}

/// The send that the other parts of Hermes call. The token is the one of the profile that sends, and it stays in Python.
async fn send_for_profile(call: &Call) -> Done<Value> {
    let near = Live::argument(call, "pconfig");
    let token = nested("builtins:getattr", &json!([near, "token", null]));
    let token = if near.function("builtins:bool", [&token]).await? {
        token
    } else {
        nested(
            "agent.secret_scope:get_secret",
            &json!(["TELEGRAM_BOT_TOKEN", ""]),
        )
    };
    let extra = near
        .known_field::<Value>("extra")
        .await?
        .unwrap_or_default();
    let extra = if is_true(&extra) { extra } else { json!({}) };
    let without_previews = extra.get("disable_link_previews").is_some_and(is_true);
    let own = if extra.as_object().is_some_and(Map::is_empty) {
        extra
    } else {
        json!(Object::argument("pconfig.extra"))
    };
    let args = (
        token,
        Object::argument("chat_id"),
        Object::argument("message"),
    );
    let mut named = json!({"disable_link_previews": without_previews, "extra": own});
    for name in ["media_files", "thread_id", "force_document", "notify"] {
        named[name] = json!(Object::argument(name));
    }
    let send = near.other(&here("_send_telegram"));
    let Dict(mut answer) = send.call_named("", args, named).await?;
    let chat: Value = call.get("chat_id").unwrap_or_default();
    if let (Some(error), Some(chat)) = (
        answer.get("error").filter(|error| is_true(error)),
        to_text(&chat),
    ) && let Some(text) = explained(&str_of(error), &chat)
    {
        answer.insert("error".to_owned(), text.into());
    }
    Ok(answer.into())
}

/// A bot of the gateway without a connection, for the parts of a send that are the same there.
async fn adapter_for(call: &Call) -> Done<Live<'_>> {
    let near = Live::name(call, OUTBOUND);
    let extra: Value = call.get("extra").unwrap_or_default();
    let extra = if is_true(&extra) {
        json!([Object::argument("extra")])
    } else {
        json!([])
    };
    let settings = json!({"enabled": true, "extra": nested("builtins:dict", &extra)});
    let settings = near
        .other("gateway.config:PlatformConfig")
        .part_of_named("", (), settings)
        .await?;
    let class = near.other(&format!("{ADAPTER}:TelegramAdapter"));
    let adapter = class.part_of("", [settings]).await?;
    adapter.set("_bot", Object::argument("bot")).await?;
    let mode = nested(&outbound("resolve_notifications_mode"), &json!([]));
    adapter.set("_notifications_mode", mode).await?;
    Ok(adapter)
}

fn metadata(call: &Call) -> Value {
    let mut metadata = Map::new();
    let topic: Value = call.get("thread_id").unwrap_or_default();
    if !topic.is_null() {
        metadata.insert("thread_id".to_owned(), str_of(&topic).into());
    }
    if call
        .get::<Value>("notify")
        .is_some_and(|rings| is_true(&rings))
    {
        metadata.insert("notify".to_owned(), true.into());
    }
    metadata.into()
}

/// Sends the text as a rich message, or as a file if it is too long for messages.
async fn send_rich<'a>(call: &'a Call, text: &str) -> Done<Option<Live<'a>>> {
    let (adapter, metadata) = (adapter_for(call).await?, metadata(call));
    let chat = chat_text(call)?;
    let file = adapter.other("gateway.platforms.helpers:send_long_reply_as_file");
    let more = json!({"metadata": metadata});
    if let Some(sent) = file.make_named("", (&adapter, &chat, text), more).await? {
        return Ok(Some(sent));
    }
    let parts = adapter.other("plugins.platforms.telegram.rich_parts:send_rich_parts");
    parts
        .make("", (&adapter, chat, text, None::<()>, metadata))
        .await
}

/// Sends photos as albums. The refused ones come back as paths.
async fn send_album<'a>(call: &'a Call, paths: &[String]) -> Done<Live<'a>> {
    let adapter = adapter_for(call).await?;
    let address = |path: &String| Tuple {
        items: (file_address(path), None::<()>),
    };
    let photos: Vec<_> = paths.iter().map(address).collect();
    let send = adapter.other("plugins.platforms.telegram.telegram_album:send_photo_album");
    let args = (&adapter, chat_text(call)?, photos, metadata(call));
    let named = json!({"per_photo_fallback": false});
    let result = send.part_of_named("", args, named).await?;
    let details: Value = result.field("raw_response").await?;
    if is_true(&details) {
        let refused = details
            .get("refused")
            .and_then(members)
            .ok_or_else(for_python)?;
        let path = |photo: &Value| {
            let address = members(photo)?.first()?.as_str()?.strip_prefix("file://")?;
            Some(percent_decode_str(address).decode_utf8_lossy().into_owned())
        };
        let refused: Option<Vec<_>> = refused.iter().map(path).collect();
        result
            .put("raw_response", "refused", refused.ok_or_else(for_python)?)
            .await?;
    }
    Ok(result)
}

fn chat_text(call: &Call) -> Done<String> {
    let chat = call.get::<Value>("chat_id");
    chat.as_ref().and_then(to_text).ok_or_else(for_python)
}

/// `all` or `important`: how loud the bot is. The variable comes before the settings.
async fn loudness(call: &Call) -> Done<String> {
    let own = call.need::<String>(LOUDNESS).unwrap_or_default();
    let mut mode = strip(&own).to_lowercase();
    if mode.is_empty() {
        let settings = nested("hermes_cli.config:load_config_readonly", &json!([]));
        let path = (
            settings,
            "display",
            "platforms",
            "telegram",
            "notifications",
        );
        let own: Value = Live::name(call, OUTBOUND)
            .function("hermes_cli.config:cfg_get", path)
            .await?;
        if !own.is_null() {
            mode = strip(&str_of(&own)).to_lowercase();
        }
    }
    if !matches!(mode.as_str(), "" | "all" | "important") {
        tracing::warn!(
            "Unknown telegram notifications mode '{mode}', defaulting to 'important' (valid: all, important)"
        );
    }
    Ok(if mode == "all" {
        mode
    } else {
        "important".to_owned()
    })
}

/// The text in the form for Telegram. A text with a tag of Telegram goes out as HTML.
async fn form(near: &Live<'_>, text: &str) -> Done<Tuple<(String, Value, bool)>> {
    let forms = near.other("telegram.constants:ParseMode");
    let is_html = TAG.is_in(&without_code(text));
    let (text, name) = if is_html {
        (with_safe_signs(text), "HTML")
    } else {
        (to_telegram(near, text).await?, "MARKDOWN_V2")
    };
    Ok(Tuple {
        items: (text, forms.field(name).await?, is_html),
    })
}

/// The chat of this call.
fn alone(call: &Call) -> Option<Alone<'_>> {
    let outcome = call
        .get::<Value>("outcome")
        .filter(|outcome| !outcome.is_null());
    Some(Alone {
        bot: Live::argument(call, "bot"),
        chat: call.get("chat_id")?,
        outcome: outcome.map(|_| Live::argument(call, "outcome")),
    })
}

/// Sends one part, and takes a dead topic out of the arguments of the caller too.
async fn send_part<'a>(
    call: &'a Call,
    part: Part<'_>,
    mut route: Map<String, Value>,
) -> Done<Option<Live<'a>>> {
    const TOPIC: &str = "message_thread_id";
    let had_topic = route.contains_key(TOPIC);
    let result = alone(call)
        .ok_or_else(for_python)?
        .send_part(&part, &mut route)
        .await;
    if had_topic && !route.contains_key(TOPIC) {
        let all = Live::argument(call, "text_kwargs");
        all.call::<Value>("pop", (TOPIC, None::<()>)).await?;
    }
    result
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.telegram_outbound:_metadata` of Hermes
/// - `plugins.platforms.telegram.telegram_outbound:_standalone_adapter` of Hermes
/// - `plugins.platforms.telegram.telegram_outbound:notification_kwargs` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.standalone:_telegram_retry_delay",
        |call, attempt: u32| async { wait_after(&given(call, "exc").await?, attempt).await }
    ),
    flow!(
        "plugins.platforms.telegram.standalone:_telegram_bot",
        |call| make_bot(call)
    ),
    flow!(
        "plugins.platforms.telegram.standalone:_telegram_send_text_chunk",
        |call, chunk: String, parse_mode: Value, has_html: Value, text_kwargs: Dict| {
            let is_html = is_true(&has_html);
            let part = Part {
                text: &chunk,
                form: &parse_mode,
                is_html,
            };
            send_part(call, part, text_kwargs.0)
        }
    ),
    flow!(
        "plugins.platforms.telegram.standalone:_telegram_send_one_media",
        |call,
         media_path: String,
         is_voice: Value,
         caption: Option<String>,
         parse_mode: Value,
         has_html: Value,
         thread_kwargs: Dict,
         force_document: Value| async {
            let file = File {
                path: &media_path,
                is_voice: is_true(&is_voice),
                as_document: is_true(&force_document),
                caption: caption.as_deref(),
                form: &parse_mode,
                is_html: is_true(&has_html),
                route: &thread_kwargs.0,
            };
            alone(call).ok_or_else(for_python)?.send_file(&file).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.standalone:_telegram_format",
        |call, message: String| async { form(&Live::argument(call, "message"), &message).await }
    ),
    flow!(
        "plugins.platforms.telegram.standalone:_send_telegram",
        |call| send_all(call)
    ),
    flow!(
        "plugins.platforms.telegram.standalone:standalone_send",
        |call| send_for_profile(call)
    ),
    flow!(
        "plugins.platforms.telegram.telegram_outbound:resolve_notifications_mode",
        &[LOUDNESS],
        |call| loudness(call)
    ),
    flow!(
        "plugins.platforms.telegram.telegram_outbound:send_rich_standalone",
        |call, content: String| send_rich(call, &content)
    ),
    flow!(
        "plugins.platforms.telegram.telegram_outbound:send_album_standalone",
        |call, paths: Vec<String>| send_album(call, &paths)
    ),
];
