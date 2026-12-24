//! The files that a person adds to a message in Discord.

use serde_json::{Map, Value, json};

use super::{HERE, id};
use crate::gateway::{
    commands::{
        function,
        step::{Step, except, is_a, new},
    },
    pattern::Pattern,
    python::{is_true, str_of, whole_number},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._read_attachment_bytes",
        |call| {
            let kind: String = call.get("media_type")?;
            content(&Live::argument(&call, "att"), &kind)
                .await
                .map(|content| json!(content))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._cache_discord_image",
        |call| {
            keep(
                &Live::argument(&call, "self"),
                "image",
                "cache_image_from_bytes_async",
                "cache_image_from_url",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._cache_discord_audio",
        |call| {
            keep(
                &Live::argument(&call, "self"),
                "audio",
                "cache_audio_from_bytes_async",
                "cache_audio_from_url",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._cache_discord_document",
        |call| {
            document(&Live::argument(&call, "self"))
                .await
                .map(|content| json!(content))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._cache_simple_media",
        |call| {
            let (kind, name): (String, String) = (call.get("content_type")?, call.get("kind")?);
            simple(&Live::argument(&call, "self"), &kind, &name).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._collect_attachment_media",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let mut found = Found::default();
                let files = me.given("all_attachments");
                for index in 0..files.length().await? {
                    if let Some(file) = files.item(index).await? {
                        found.add(&me, &file).await?;
                    }
                }
                Step::Ok(found.result())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._attachment_message_type",
        |call| {
            kind_of_message(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "att"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:files_not_the_senders",
        |call| {
            let (message, other) = (
                Live::argument(&call, "message"),
                Live::optional(&call, "replied_to"),
            );
            async {
                let author: Value = message.field("author.id").await?;
                let other: Value = match &other {
                    Some(other) => other.known_field("author.id").await?.unwrap_or_default(),
                    None => Value::Null,
                };
                let none = message.other("builtins:list").part_of("", ()).await?;
                let own = if other == author {
                    none
                } else {
                    message.given("replied_files")
                };
                message
                    .function::<Value>("operator:add", (message.given("snapshot_files"), own))
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_media:replied_files_for_turn",
        |call| {
            of_an_answer(
                &Live::argument(&call, "client"),
                Live::optional(&call, "replied_to").as_ref(),
            )
            .await
        }
    ),
];

/// The content of a file from Discord. `None` means that the address of the file has to do. A file that is too large
/// is an error before the bot reads it.
async fn content<'a>(file: &Live<'a>, kind: &str) -> Step<Option<Live<'a>>> {
    let check = file.other(&format!("{HERE}validate_inbound_media_size"));
    let size: Option<Value> = file.known_field("size").await?;
    if let Some(size) = size.filter(is_true) {
        let size: Value = file.function("builtins:int", [size]).await?;
        check
            .call_named::<Value>("", [size], json!({"media_type": kind}))
            .await?;
    }
    let Some(reader) = file.child("read").await? else {
        return Ok(None);
    };
    if !file
        .function::<bool>("builtins:callable", [&reader])
        .await?
    {
        return Ok(None);
    }
    match except(reader.part_of("", ()).await)? {
        Ok(content) => {
            let size: Value = file.function("builtins:len", [&content]).await?;
            check
                .call_named::<Value>("", [size], json!({"media_type": kind}))
                .await?;
            Ok(Some(content))
        }
        Err(error) => {
            let mut name = id(file.known_field("filename").await?.as_ref());
            if name.is_empty() {
                name = file
                    .known_field::<Value>("url")
                    .await?
                    .map_or_else(|| "<unknown>".to_owned(), |url| str_of(&url));
            }
            tracing::warn!(
                "[Discord] Authenticated attachment read failed for {name}: {}",
                error.text()
            );
            Ok(None)
        }
    }
}

/// Keeps a picture or a sound on the disk: from the bot's own connection, or else from its address.
async fn keep(me: &Live<'_>, kind: &str, from_content: &str, from_address: &str) -> Step<Value> {
    let (file, ending) = (me.given("att"), me.given("ext"));
    let named = json!({"ext": ending});
    if let Some(content) = me
        .make_named(
            "_read_attachment_bytes",
            [&file],
            json!({"media_type": kind}),
        )
        .await?
    {
        let write = me.other(&format!("{HERE}{from_content}"));
        match except(
            write
                .call_named::<Value>("", [content], named.clone())
                .await,
        )? {
            Ok(path) => return Ok(path),
            Err(error) => tracing::debug!(
                "[Discord] cache_{kind}_from_bytes rejected att.read() data; falling back to URL: {}",
                error.text()
            ),
        }
    }
    let load = me.other(&format!("{HERE}{from_address}"));
    load.call_named("", [file.part("url").await?], named).await
}

/// The content of a document. The bot loads it from its address only when that is no place inside the own network.
async fn document<'a>(me: &Live<'a>) -> Step<Live<'a>> {
    let file = me.given("att");
    if let Some(content) = me
        .make_named(
            "_read_attachment_bytes",
            [&file],
            json!({"media_type": "document"}),
        )
        .await?
    {
        return Ok(content);
    }
    let address: String = file.field("url").await?;
    if !me
        .function::<bool>(&format!("{HERE}is_safe_url"), [&address])
        .await?
    {
        let text = format!("Blocked unsafe attachment URL (SSRF protection): {address}");
        return Err(HermesError::new("builtins:ValueError", text));
    }
    let Way { session, request } = Way::to_discord(me).await?;
    let mut request = request;
    request.insert(
        "timeout".to_owned(),
        new("aiohttp:ClientTimeout", (), json!({"total": 30})),
    );
    let load = async |session: &Live<'a>| {
        let answer = session.open("get", [&address], request.into()).await?;
        let read = async {
            let answer = answer.object()?;
            let status: i64 = answer.field("status").await?;
            if status != 200 {
                return Err(HermesError::new(
                    "builtins:Exception",
                    format!("HTTP {status}"),
                ));
            }
            answer.part_of("read", ()).await
        };
        let content = read.await;
        answer.leave(content).await
    };
    let session = me
        .other("aiohttp:ClientSession")
        .open("", (), session.into())
        .await?;
    let content = load(&session.object()?).await;
    session.leave(content).await
}

/// The arguments for a connection to Discord through the proxy of the owner.
pub(super) struct Way {
    pub(super) session: Map<String, Value>,
    pub(super) request: Map<String, Value>,
}

impl Way {
    pub(super) async fn to_discord(me: &Live<'_>) -> Step<Self> {
        let find = me.other("gateway.platforms.base:resolve_proxy_url");
        let proxy: Value = find
            .call_named("", (), json!({"platform_env_var": "DISCORD_PROXY"}))
            .await?;
        let read = "gateway.platforms.base:proxy_kwargs_for_aiohttp";
        let Tuple {
            items: (session, request),
        } = me
            .function::<Tuple<(Map<String, Value>, Map<String, Value>)>>(read, [proxy])
            .await?;
        Ok(Self { session, request })
    }
}

/// Keeps a picture or a sound. When that fails, the agent gets the address of the file.
async fn simple(me: &Live<'_>, content_type: &str, kind: &str) -> Step<Value> {
    let file = me.given("att");
    let work = async {
        let ending = content_type
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default();
        let mut ending = Value::from(format!(".{ending}"));
        if !me
            .given("exts")
            .call::<bool>("__contains__", [&ending])
            .await?
        {
            ending = me.given("default_ext").field("").await?;
        }
        let method = if kind == "image" {
            "_cache_discord_image"
        } else {
            "_cache_discord_audio"
        };
        me.call::<Value>(method, (&file, ending)).await
    };
    let show = me.other("builtins:print");
    let named = json!({"flush": true});
    match except(work.await)? {
        Ok(path) => {
            let line = format!("[Discord] Cached user {kind}: {}", str_of(&path));
            show.call_named::<()>("", [line], named).await?;
            Ok(path)
        }
        Err(error) => {
            let line = format!(
                "[Discord] Failed to cache {kind} attachment: {}",
                error.text()
            );
            show.call_named::<()>("", [line], named).await?;
            file.field("url").await
        }
    }
}

/// The files of a message on the disk.
#[derive(Default)]
struct Found {
    paths: Vec<Value>,
    types: Vec<Value>,
    are_in_the_text: Vec<bool>,
    text: Option<String>,
    notices: Vec<String>,
}

/// A text file up to this size goes into the message for the agent.
const MOST_IN_A_MESSAGE: usize = 100 * 1024;
/// A letter that the bot does not show in the name of a file.
static OTHER: Pattern = Pattern::new(r"[^\w.\- ]", "");

impl Found {
    fn put(&mut self, path: Value, content_type: impl Into<Value>) {
        self.paths.push(path);
        self.types.push(content_type.into());
        self.are_in_the_text.push(false);
    }

    async fn add(&mut self, me: &Live<'_>, file: &Live<'_>) -> Step<()> {
        let content_type: Option<String> = file.field("content_type").await?;
        let content_type = content_type
            .filter(|kind| !kind.is_empty())
            .unwrap_or_else(|| "unknown".to_owned());
        for (kind, endings, usual) in [
            ("image", [".jpg", ".jpeg", ".png", ".gif", ".webp"], ".jpg"),
            ("audio", [".ogg", ".mp3", ".wav", ".webm", ".m4a"], ".ogg"),
        ] {
            if content_type
                .strip_prefix(kind)
                .is_some_and(|rest| rest.starts_with('/'))
            {
                let endings = json!({"$set": endings});
                let path = me
                    .call(
                        "_cache_simple_media",
                        (file, &content_type, kind, endings, usual),
                    )
                    .await?;
                self.put(path, content_type);
                return Ok(());
            }
        }
        self.add_document(me, file, &content_type).await
    }

    /// Any kind of file is fine. Who may write to the bot may also give it files.
    async fn add_document(
        &mut self,
        me: &Live<'_>,
        file: &Live<'_>,
        content_type: &str,
    ) -> Step<()> {
        let name = id(Some(&file.field("filename").await?));
        let mut ending = String::new();
        if !name.is_empty() {
            let Tuple { items: (_, own) } = me
                .function::<Tuple<(String, String)>>("os.path:splitext", [&name])
                .await?;
            ending = own.to_lowercase();
        }
        let known: Map<String, Value> = me
            .other(&format!("{HERE}SUPPORTED_DOCUMENT_TYPES"))
            .field("")
            .await?;
        if ending.is_empty() {
            // The last ending wins, as in a dictionary that Hermes turns around.
            let own = known.iter().rev().find(|(_, kind)| *kind == content_type);
            ending = own.map_or_default(|(ending, _)| ending.clone());
        }
        let most: u64 = me.call("_discord_max_attachment_bytes", ()).await?;
        let size: Value = file.field("size").await?;
        if most > 0 && whole_number(&size).is_some_and(|size| size.unsigned_abs() > most) {
            let size_shown = str_of(&size);
            tracing::warn!(
                "[Discord] Document too large ({size_shown} bytes > cap {most}), skipping: {name}"
            );
            let shown = if name.is_empty() {
                "this attachment"
            } else {
                &name
            };
            let write = format!("{HERE}skipped_attachment_notice");
            self.notices.push(
                me.function(&write, ("Discord", shown, size, most, content_type))
                    .await?,
            );
            return Ok(());
        }
        if let Err(error) = except(
            self.keep(me, file, &name, &ending, content_type, known.get(&ending))
                .await,
        )? {
            tracing::warn!(
                "[Discord] Failed to cache document {name}: {}",
                error.text()
            );
        }
        Ok(())
    }

    async fn keep(
        &mut self,
        me: &Live<'_>,
        file: &Live<'_>,
        name: &str,
        ending: &str,
        content_type: &str,
        known: Option<&Value>,
    ) -> Step<()> {
        let content = me
            .part_of("_cache_discord_document", (file, ending))
            .await?;
        let name_for = |usual: &str| {
            if name.is_empty() {
                format!("document{}", if ending.is_empty() { usual } else { ending })
            } else {
                name.to_owned()
            }
        };
        let write = format!("{HERE}cache_document_from_bytes_async");
        let path: Value = me.function(&write, (&content, name_for(".bin"))).await?;
        let kind = if known.is_some() {
            "document"
        } else {
            "attachment"
        };
        tracing::info!("[Discord] Cached user {kind}: {}", str_of(&path));
        let unknown = if content_type == "unknown" {
            "application/octet-stream"
        } else {
            content_type
        };
        self.put(path, known.cloned().unwrap_or_else(|| unknown.into()));
        let is_text = content_type.starts_with("text/")
            || me
                .other(&format!("{HERE}_TEXT_INJECT_EXTENSIONS"))
                .call("__contains__", [ending])
                .await?;
        if !is_text
            || content.length().await? > MOST_IN_A_MESSAGE
            || is_only_a_file(me, file).await?
        {
            return Ok(());
        }
        let text: String = match content.call("decode", ["utf-8"]).await {
            Ok(text) => text,
            Err(error) if is_a(me, &error, &["builtins:UnicodeDecodeError"]).await? => {
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let shown = OTHER.replace(&name_for(".txt"), |_| "_".to_owned());
        let part = format!("[Content of {shown}]:\n{text}");
        self.text = Some(match self.text.take() {
            Some(before) => format!("{before}\n\n{part}"),
            None => part,
        });
        if let Some(last) = self.are_in_the_text.last_mut() {
            *last = true;
        }
        Ok(())
    }

    fn result(self) -> Value {
        let mut text = self.text;
        if !self.notices.is_empty() {
            let lines: Vec<String> = self
                .notices
                .iter()
                .map(|notice| format!("- {notice}"))
                .collect();
            let notices = format!("[Discord attachment notice]\n{}", lines.join("\n"));
            text = Some(match text {
                Some(text) => format!("{notices}\n\n{text}"),
                None => notices,
            });
        }
        json!({"$tuple": [self.paths, self.types, self.are_in_the_text, text]})
    }
}

/// Whether a file comes from another person. Its text does not go into the message, because the agent would take it
/// for the words of the sender.
async fn is_only_a_file(me: &Live<'_>, file: &Live<'_>) -> Step<bool> {
    let others = me.given("files_only");
    for index in 0..others.length().await? {
        if let Some(other) = others.item(index).await?
            && other.same(file).await?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The kind of a message, from its first file.
async fn kind_of_message(me: &Live<'_>, file: &Live<'_>) -> Step<Value> {
    let kind: Option<String> = file.field("content_type").await?;
    let kind = kind.unwrap_or_default();
    let word = match kind.split_once('/').map(|(start, _)| start) {
        Some("image") => "PHOTO",
        Some("video") => "VIDEO",
        Some("audio")
            if me
                .call("_is_discord_voice_message_attachment", [file])
                .await? =>
        {
            "VOICE"
        }
        Some("audio") => "AUDIO",
        _ => "DOCUMENT",
    };
    Ok(json!(Object::name(&format!(
        "gateway.platforms.event:MessageType.{word}"
    ))))
}

/// The files of the message that a person answers, and whether the bot wrote that message. A voice message of the bot
/// does not count, because the bot would hear its own words as words of the person.
async fn of_an_answer(client: &Live<'_>, message: Option<&Live<'_>>) -> Step<Value> {
    let list = client.other("builtins:list");
    let files = match message {
        Some(message) => message.child("attachments").await?,
        None => None,
    };
    let files = match files {
        Some(files) if files.is_true().await? => list.part_of("", [files]).await?,
        _ => list.part_of("", ()).await?,
    };
    let own: Option<Value> = client.known_field("user.id").await?;
    let author: Option<Value> = match message {
        Some(message) => message.known_field("author.id").await?,
        None => None,
    };
    if own.as_ref().is_none_or(Value::is_null) || own != author {
        return Ok(json!({"$tuple": [files, false]}));
    }
    let mut kept = Vec::new();
    for index in 0..files.length().await? {
        if let Some(file) = files.item(index).await?
            && !id(Some(&file.field("content_type").await?)).starts_with("audio/")
        {
            kept.push(file);
        }
    }
    Ok(json!({"$tuple": [kept, true]}))
}
