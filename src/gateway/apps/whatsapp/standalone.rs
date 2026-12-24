//! What a program sends through the bridge without a gateway, such as a timed job, and small questions about WhatsApp.

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::gateway::{
    access::{
        adapters::text,
        ask::is_a,
        whatsapp::{address, mention},
    },
    apps::kit::{is_set, text_of},
    commands::step::{Step, except},
    python::{is_true as is_on, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyText, HermesPath, Items, Truth, Tuple, is_true},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.whatsapp.adapter:_session_dir",
        |call| async {
            let extra = Live::argument(call, "extra");
            let normal = "plugins.platforms.whatsapp.adapter:get_hermes_dir";
            let place = ("platforms/whatsapp/session", "whatsapp/session");
            let normal: Value = extra.function(normal, place).await?;
            let given = if extra.is_true().await? {
                extra.call("get", ("session_path", &normal)).await?
            } else {
                normal
            };
            let given = text(&extra, &given).await?;
            let given: String = extra.function("os.path:expanduser", [given]).await?;
            let given: String = extra.function("os.path:abspath", [given]).await?;
            Ok(HermesPath { path: given.into() })
        }
    ),
    plain!(
        "plugins.platforms.whatsapp.adapter:_bridge_media_type",
        &[],
        |call, file_path: String, is_voice: Truth, force_document: Truth| {
            media_type(&file_path, is_voice.0, force_document.0)
        }
    ),
    plain!(
        "plugins.platforms.whatsapp.adapter:_normalize_outbound_mentions",
        &[],
        |call, mentions: Option<Items<AnyText>>| people(mentions)
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_standalone_send",
        |call,
         chat_id: AnyText,
         message: AnyText,
         media_files: Option<Items<Items<Value>>>,
         force_document: Truth,
         caption: AnyText,
         mentions: Option<Items<AnyText>>| async {
            let config = &Live::argument(call, "pconfig");
            let load = config.function::<Value>("builtins:__import__", ["aiohttp"]);
            match load.await {
                Err(error) if is_a(config, &error, &["builtins:ImportError"]).await? => {
                    let why = "aiohttp not installed. Run: pip install aiohttp";
                    return refused(config, why.into()).await;
                }
                there => drop(there?),
            }
            let files = media_files.map_or_default(|files| files.0);
            let files = files
                .into_iter()
                .filter_map(|file| match file.0.as_slice() {
                    [path, is_voice] => Some((text_of(Some(path)), is_true(is_voice))),
                    _ => None,
                });
            let files: Vec<_> = files.collect();
            let post = Post {
                chat: address(&chat_id.0),
                text: message.0,
                // It belongs to one file. The bot does not repeat it at each file.
                caption: Some(caption.0).filter(|text| files.len() == 1 && !text.is_empty()),
                files,
                mentions: people(mentions),
                is_document: force_document.0,
            };
            match except(send(config, post).await)? {
                Ok(answer) => Ok(answer),
                Err(error) => {
                    refused(config, format!("WhatsApp send failed: {}", error.text())).await
                }
            }
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_is_connected",
        |call| async {
            let config = Live::optional(call, "config");
            if let Some(config) = &config {
                let is_on = config.known_field::<Truth>("enabled").await?;
                if is_on.unwrap_or_default().0
                    && let Some(extra) = config.child("extra").await?
                    && extra.is_true().await?
                {
                    return Ok(true);
                }
            }
            let read = Live::name(call, "hermes_cli.gateway:get_env_value");
            let value: Value = read.call("", ["WHATSAPP_ENABLED"]).await?;
            let value = text_of(Some(&value)).to_lowercase();
            Ok(["true", "1", "yes"].contains(&strip(&value)))
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.gateway_env:_enabled_flag",
        |call| async {
            let config = Live::argument(call, "config");
            let word: String = {
                let read = "plugins.platforms.whatsapp.gateway_env:getenv";
                config.function(read, ["WHATSAPP_ENABLED"]).await?
            };
            let name = "plugins.platforms.whatsapp.gateway_env:Platform.WHATSAPP";
            let name = config.other(name);
            let app = config.make("platforms.get", [&name]).await?;
            if let Some(app) = app
                && ["false", "0", "no"].contains(&word.to_lowercase().as_str())
            {
                return app.set("enabled", false).await;
            }
            if is_on(&json!(word)) {
                let start = "plugins.platforms.whatsapp.gateway_env:enable_from_env";
                config.function::<Value>(start, (&config, name)).await?;
            }
            Ok(())
        }
    ),
];

/// The kind of a file for the bridge.
fn media_type(path: &str, is_voice: bool, is_document: bool) -> &'static str {
    let ending = Path::new(path).extension().unwrap_or_default();
    let ending = ending.to_string_lossy().to_lowercase();
    match ending.as_str() {
        _ if is_document => "document",
        _ if is_voice => "audio",
        "jpg" | "jpeg" | "png" | "webp" | "gif" => "image",
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "3gp" => "video",
        "ogg" | "opus" | "mp3" | "wav" | "m4a" | "flac" => "audio",
        _ => "document",
    }
}

/// The people that a message names, each one time.
fn people(names: Option<Items<AnyText>>) -> Vec<String> {
    let mut people = Vec::new();
    for AnyText(name) in names.map_or_default(|names| names.0) {
        if let Some(person) = mention(&name)
            && !people.contains(&person)
        {
            people.push(person);
        }
    }
    people
}

/// The error of a message, without the secrets that can be in its text.
async fn refused(any: &Live<'_>, why: String) -> Step<Value> {
    let error = "plugins.platforms.whatsapp.adapter:send_error";
    any.function(error, [why]).await
}

struct Post {
    chat: String,
    text: String,
    /// The path of each file, and whether it is a voice message.
    files: Vec<(String, bool)>,
    caption: Option<String>,
    mentions: Vec<String>,
    is_document: bool,
}

impl Post {
    /// The content of the next request. The first one has the names of the people.
    fn content(&mut self, fields: &[(&str, &str)]) -> Value {
        let mut content = Map::from_iter([("chatId".to_owned(), json!(self.chat))]);
        for (name, value) in fields {
            content.insert((*name).to_owned(), json!(value));
        }
        let people = std::mem::take(&mut self.mentions);
        if !people.is_empty() {
            content.insert("mentions".to_owned(), json!(people));
        }
        content.into()
    }
}

/// The bridge of this profile. A program that sends only reads its secret: the gateway made it for the bridge.
struct Bridge<'a> {
    session: Live<'a>,
    place: String,
    token: String,
}

async fn send(config: &Live<'_>, message: Post) -> Step<Value> {
    let extra = match config.child("extra").await? {
        Some(extra) if extra.is_true().await? => Some(extra),
        _ => None,
    };
    let given: Value = match &extra {
        Some(extra) => extra.call("get", ["bridge_port"]).await?,
        None => Value::Null,
    };
    let home: Value = config
        .function("hermes_constants:get_hermes_home", ())
        .await?;
    let find = "plugins.platforms.whatsapp.bridge_ownership:standalone_bridge_port";
    let port: Value = config.function(find, (home, given)).await?;
    let port = str_of(&port);
    let find = config.other("plugins.platforms.whatsapp.adapter:_session_dir");
    let session: HermesPath = match &extra {
        Some(extra) => find.call("", [extra]).await?,
        None => find.call("", [json!({})]).await?,
    };
    let read = "plugins.platforms.whatsapp.adapter:_read_bridge_token";
    let token: String = config.function(read, [&session]).await?;
    if token.is_empty() {
        let why = format!(
            "No WhatsApp bridge token at {}; start the gateway once so it spawns an authenticated bridge. Nothing was \
             sent.",
            session.path.join(super::bridge::TOKEN_FILE).display()
        );
        return refused(config, why).await;
    }
    let scope = config
        .other("aiohttp:ClientSession")
        .open("", (), json!({}))
        .await?;
    let work = async {
        let bridge = Bridge {
            session: scope.object()?,
            place: format!("http://127.0.0.1:{port}"),
            token,
        };
        if let Some(why) = bridge
            .problem(&session, &port, !message.mentions.is_empty())
            .await?
        {
            return match why {
                Problem::Hidden(why) => refused(config, why).await,
                Problem::Plain(why) => Ok(json!({"error": why})),
            };
        }
        bridge.send(message).await
    };
    let answer = work.await;
    scope.leave(answer).await
}

enum Problem {
    /// The text can have a secret of the server.
    Hidden(String),
    Plain(&'static str),
}

impl Bridge<'_> {
    /// Why this bridge must not get the message. On a port of another profile it would send it from the account of that
    /// profile.
    async fn problem(
        &self,
        session: &HermesPath,
        port: &str,
        has_people: bool,
    ) -> Step<Option<Problem>> {
        let limit = self.limit(5).await?;
        let ask = "plugins.platforms.whatsapp.adapter:_authenticated_bridge_health";
        let ask = self.session.other(ask);
        let args = (&self.session, &self.place, &self.token, limit);
        let (is_right, health) = ask.call::<Tuple<(Truth, Value)>>("", args).await?.items;
        if !is_right.0 {
            return Ok(Some(Problem::Hidden(format!(
                "WhatsApp bridge on port {port} failed authentication or answered /health with an error; nothing was \
                 sent."
            ))));
        }
        let health = health.as_object().cloned().unwrap_or_default();
        let theirs = health.get("session").filter(|theirs| is_true(theirs));
        let own = session.path.to_string_lossy();
        if let Some(theirs) = theirs.filter(|theirs| **theirs != own.as_ref()) {
            return Ok(Some(Problem::Hidden(format!(
                "WhatsApp bridge on port {port} serves another profile's session ({}); nothing was sent. Give each \
                 profile its own platforms.whatsapp.extra.bridge_port.",
                str_of(theirs)
            ))));
        }
        let abilities = health.get("capabilities").and_then(Value::as_object);
        let can_name = abilities.is_some_and(|abilities| is_set(abilities, "outboundMentions"));
        Ok((has_people && !can_name).then_some(Problem::Plain(
            "WhatsApp bridge does not support native mentions; restart it from the same Hermes version.",
        )))
    }

    async fn limit(&self, seconds: u8) -> Step<Value> {
        let limit = self.session.other("aiohttp:ClientTimeout");
        limit
            .make_named("", (), json!({"total": seconds}))
            .await
            .map(|limit| json!(limit))
    }

    /// The number of the message, or the error. Without a `label` nobody reads the error.
    async fn post(
        &self,
        path: &str,
        content: Value,
        seconds: u8,
        label: Option<&str>,
    ) -> Step<Result<Value, Value>> {
        let named = json!({
            "json": content, "headers": super::bridge::headers(&self.token), "timeout": self.limit(seconds).await?,
        });
        let place = format!("{}/{path}", self.place);
        let scope = self.session.open("post", [place], named).await?;
        let work = async {
            let answer = scope.object()?;
            let status: Value = answer.field("status").await?;
            if status == 200 {
                let answer = answer.part_of("json", ()).await?;
                return answer.call("get", ["messageId"]).await.map(Ok);
            }
            let Some(label) = label else {
                return Ok(Err(json!({})));
            };
            let words: Value = answer.call("text", ()).await?;
            let words = text(&answer, &words).await?;
            let why = format!("WhatsApp {label} error ({}): {words}", str_of(&status));
            refused(&answer, why).await.map(Err)
        };
        let answer = work.await;
        scope.leave(answer).await
    }

    async fn send(&self, mut post: Post) -> Step<Value> {
        let mut last = Value::Null;
        if !strip(&post.text).is_empty() && post.caption.is_none() {
            let words = std::mem::take(&mut post.text);
            let content = post.content(&[("message", &words)]);
            match self.post("send", content, 30, Some("bridge")).await? {
                Ok(id) => last = id,
                Err(error) => return Ok(error),
            }
        }
        for (path, is_voice) in std::mem::take(&mut post.files) {
            let caption = post.caption.clone();
            if !Path::new(&path).exists() {
                // Else the words would be lost with the file.
                if let Some(words) = &caption {
                    let content = post.content(&[("message", words)]);
                    if except(self.post("send", content, 30, None).await)?.is_err() {
                        tracing::warn!("WhatsApp caption-fallback send failed for missing media");
                    }
                }
                return refused(
                    &self.session,
                    format!("WhatsApp media file not found: {path}"),
                )
                .await;
            }
            let kind = media_type(&path, is_voice, post.is_document);
            let mut fields = vec![("filePath", path.as_str()), ("mediaType", kind)];
            let name = path.rsplit('/').next().filter(|name| !name.is_empty());
            fields.extend(
                name.filter(|_| kind == "document")
                    .map(|name| ("fileName", name)),
            );
            fields.extend(caption.as_deref().map(|words| ("caption", words)));
            let content = post.content(&fields);
            match self.post("send-media", content, 120, Some("media")).await? {
                Ok(id) if is_true(&id) => last = id,
                Ok(_) => {}
                Err(error) => return Ok(error),
            }
        }
        Ok(
            json!({"success": true, "platform": "whatsapp", "chat_id": post.chat, "message_id": last}),
        )
    }
}
