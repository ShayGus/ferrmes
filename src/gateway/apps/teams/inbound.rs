//! Messages that people write to the bot in Teams.

use std::collections::HashSet;

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, settings::is_of_microsoft};
use crate::gateway::{
    apps::{
        text::text_of,
        things::{field_of_each, fields},
    },
    commands::{
        function,
        step::{Step, except, read},
    },
    pattern::Pattern,
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._on_message",
        |call| {
            receive(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "ctx"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._activity_mentions_bot",
        |call| {
            let text: String = call.get("text")?;
            let (activity, own) = (
                Live::argument(&call, "activity"),
                Live::argument(&call, "bot_ids"),
            );
            async {
                let own: Vec<Value> = own.function("builtins:list", [&own]).await?;
                let own = own.iter().map(str_of).collect();
                names_the_bot(&activity, &own, &text).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._cache_attachment",
        |call| {
            keep_file(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "att"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._fetch_attachment_bytes",
        |call| { load(&Live::argument(&call, "self")).await }
    ),
];

/// The name of a person or of the bot, as Teams writes it in the text.
static NAME: Pattern = Pattern::new(r"<at>[^<]*</at>\s*", "");

/// `getattr(value, name, None)` for a field with an object.
async fn object<'a>(value: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    value.child(name).await
}

async fn id_in(value: Option<&Live<'_>>) -> Step<Value> {
    Ok(match value {
        Some(value) => fields(value, &["id"]).await?.swap_remove(0),
        None => Value::Null,
    })
}

/// The names of the bot. Teams writes `28:` before the number of the app.
async fn own_names(me: &Live<'_>, activity: &Live<'_>) -> Step<HashSet<String>> {
    let app = match object(me, "_app").await? {
        Some(app) => app.field("id").await?,
        None => Value::Null,
    };
    let receiver = object(activity, "recipient").await?;
    let mut names: HashSet<String> = [app, id_in(receiver.as_ref()).await?]
        .iter()
        .filter_map(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    let with_mark: Vec<_> = names
        .iter()
        .filter(|name| !name.starts_with("28:"))
        .map(|name| format!("28:{name}"))
        .collect();
    names.extend(with_mark);
    Ok(names)
}

/// Whether a message names the bot. A message that names only other people is not for the bot.
async fn names_the_bot(activity: &Live<'_>, own: &HashSet<String>, text: &str) -> Step<bool> {
    let mut is_with_names = false;
    if let Some(all) = object(activity, "entities").await?
        && all.is_true().await?
    {
        let kinds = field_of_each(&all, "type").await?;
        for (index, _) in kinds
            .iter()
            .enumerate()
            .filter(|(_, kind)| **kind == "mention")
        {
            is_with_names = true;
            let Some(entity) = all.item(index).await? else {
                continue;
            };
            let named = object(&entity, "mentioned").await?;
            // Python writes `None` for a name without a number.
            if own.contains(&str_of(&id_in(named.as_ref()).await?)) {
                return Ok(true);
            }
        }
    }
    Ok(!is_with_names && text.contains("<at>"))
}

async fn receive(me: &Live<'_>, ctx: &Live<'_>) -> Step<()> {
    let activity = ctx.part("activity").await?;
    let own = own_names(me, &activity).await?;
    let writer = activity.part("from_").await?;
    let person = fields(&writer, &["id", "aad_object_id", "name"]).await?;
    if person[0].as_str().is_some_and(|id| own.contains(id)) {
        return Ok(());
    }
    let about = fields(&activity, &["id", "text", "reply_to_id"]).await?;
    let id = &about[0];
    if is_true(id) && me.call("_dedup.is_duplicate", [id]).await? {
        return Ok(());
    }
    let chat = activity.part("conversation").await?;
    let place = fields(&chat, &["id", "conversation_type", "name", "tenant_id"]).await?;
    let (place_id, kind) = (&place[0], &place[1]);
    if is_true(place_id) {
        // The bot needs this to write first, for example a question.
        me.put("_conv_refs", place_id, ctx.child("conversation_ref").await?)
            .await?;
    }
    let mut text = text_of(Some(&about[1]));
    if me.field("_require_mention").await? && kind != "personal" {
        let is_for_bot = names_the_bot(&activity, &own, &text).await?
            || me
                .call::<bool>("_sent_ids.__contains__", [&about[2]])
                .await?;
        if !is_for_bot {
            tracing::debug!(
                "[teams] Dropping non-personal message without a bot mention (chat={}, msg={})",
                str_of(place_id),
                str_of(id)
            );
            return Ok(());
        }
    }
    if text.contains("<at>") {
        let other = NAME.remove(&text);
        strip(&other).clone_into(&mut text);
    }
    let user = if is_true(&person[1]) {
        &person[1]
    } else {
        &person[0]
    };
    let tenant = if is_true(&place[3]) {
        place[3].clone()
    } else {
        me.field("_tenant_id").await?
    };
    let named = json!({
        "chat_id": place_id, "chat_name": text_of(Some(&place[2])),
        "chat_type": match kind.as_str() {
            Some("groupChat") => "group",
            Some("channel") => "channel",
            _ => "dm",
        },
        "user_id": str_of(user), "user_name": text_of(Some(&person[2])), "guild_id": tenant, "message_id": id,
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let files = files(me, &activity, &source).await?;
    let kinds: Vec<_> = files.iter().map(|file| file.2.as_str()).collect();
    // The gateway reads documents only from a message of this kind, so it wins over the others.
    let message_kind = [
        ("document", "DOCUMENT"),
        ("image", "PHOTO"),
        ("video", "VIDEO"),
        ("audio", "AUDIO"),
    ]
    .into_iter()
    .find(|(kind, _)| kinds.contains(kind))
    .map_or("TEXT", |(_, name)| name);
    let named = json!({
        "text": text, "source": source, "message_id": id,
        "message_type": me.other(&format!("{HERE}MessageType.{message_kind}")),
        "media_urls": files.iter().map(|file| &file.0).collect::<Vec<_>>(),
        "media_types": files.iter().map(|file| &file.1).collect::<Vec<_>>(),
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    me.call::<IgnoredAny>("handle_message", [event]).await?;
    Ok(())
}

/// The path, the type and the kind of a file.
type File = (Value, Value, String);

/// Loads the files of a message. A person who may not write to the bot chooses no file for this computer.
async fn files(me: &Live<'_>, activity: &Live<'_>, source: &Live<'_>) -> Step<Vec<File>> {
    let Some(all) = object(activity, "attachments").await? else {
        return Ok(Vec::new());
    };
    if !all.is_true().await? {
        return Ok(Vec::new());
    }
    if me
        .function(&format!("{HERE}authorization_ready"), [me])
        .await?
    {
        let names = ["user_id", "chat_type", "chat_id"];
        let who: Tuple<Vec<Value>> = read(source, &names).await?;
        let may: Value = me.call("_is_sender_authorized", who.items).await?;
        if may != true {
            return Ok(Vec::new());
        }
    }
    let mut files = Vec::new();
    for index in 0..all.length().await? {
        let file: Option<Tuple<File>> = me
            .call("_cache_attachment", [all.item(index).await?])
            .await?;
        files.extend(file.map(|file| file.items));
    }
    Ok(files)
}

/// Loads a file and gives it to the store of the gateway.
async fn store<'a>(
    me: &Live<'a>,
    address: &Value,
    name: &str,
    mime: &str,
) -> Step<Option<Live<'a>>> {
    let content = me.part_of("_fetch_attachment_bytes", [address]).await?;
    let named = json!({"filename": name, "mime_type": mime});
    let stored = me
        .other(&format!("{HERE}cache_media_bytes_async"))
        .make_named("", [content], named)
        .await?;
    match stored {
        Some(stored) if stored.is_true().await? => Ok(Some(stored)),
        _ => Ok(None),
    }
}

async fn parts(stored: &Live<'_>) -> Step<Value> {
    let parts: Tuple<Vec<Value>> = read(stored, &["path", "media_type", "kind"]).await?;
    Ok(json!(parts))
}

/// Loads one file of a message. Teams also sends the text of a message and cards as files: those do not count.
async fn keep_file(me: &Live<'_>, file: &Live<'_>) -> Step<Value> {
    let about = fields(file, &["content_url", "content_type", "name"]).await?;
    let address = &about[0];
    let kind = text_of(Some(&about[1])).to_lowercase();
    let name = text_of(Some(&about[2]));
    let is_text = ["text/html", "text/plain"].contains(&kind.as_str());
    if is_text && !is_true(address) || kind.starts_with("application/vnd.microsoft.card") {
        return Ok(Value::Null);
    }
    if kind == "application/vnd.microsoft.teams.file.download.info" {
        return shared_file(me, file, name).await;
    }
    if !is_true(address) {
        return Ok(Value::Null);
    }
    let shown = if name.is_empty() {
        str_of(address)
    } else {
        name.clone()
    };
    if let Some(end) = kind.strip_prefix("image/") {
        let work = picture(me, address, &kind, end, &name, &shown);
        return Ok(except(work.await)?.unwrap_or_else(|error| {
            tracing::warn!("[teams] Failed to cache image attachment: {}", error.text());
            Value::Null
        }));
    }
    let work = async {
        match store(me, address, &name, &kind).await? {
            Some(stored) => parts(&stored).await,
            None => Ok(Value::Null),
        }
    };
    Ok(except(work.await)?.unwrap_or_else(|error| {
        tracing::warn!(
            "[teams] Failed to cache attachment '{shown}' ({kind}): {}",
            error.text()
        );
        Value::Null
    }))
}

/// A file that a person sent from the store of the company. The message has the address and the end of the name.
async fn shared_file(me: &Live<'_>, file: &Live<'_>, name: String) -> Step<Value> {
    let Some(content) = object(file, "content").await? else {
        return Ok(Value::Null);
    };
    let content: Value = if content.is_one_of(&["builtins:dict"]).await? {
        content.field("").await?
    } else {
        content.known_field("__dict__").await?.unwrap_or_default()
    };
    let either = |one: &str, other: &str| {
        let known = |name: &str| content.get(name).filter(|value| is_true(value));
        known(one).or_else(|| known(other)).cloned()
    };
    let Some(address) = either("downloadUrl", "download_url") else {
        return Ok(Value::Null);
    };
    let kind = either("fileType", "file_type").map_or_default(|kind| str_of(&kind));
    let name = match (name.as_str(), kind.trim_start_matches('.')) {
        ("", "") => "document".to_owned(),
        ("", kind) => format!("document.{kind}"),
        _ => name,
    };
    let work = async {
        if let Some(stored) = store(me, &address, &name, "").await? {
            return parts(&stored).await;
        }
        tracing::warn!("[teams] Unsupported document type for attachment '{name}', skipping");
        Ok(Value::Null)
    };
    Ok(except(work.await)?.unwrap_or_else(|error| {
        tracing::warn!(
            "[teams] Failed to cache file attachment '{name}': {}",
            error.text()
        );
        Value::Null
    }))
}

/// A picture. One from the server of Microsoft needs the key of the bot.
async fn picture(
    me: &Live<'_>,
    address: &Value,
    kind: &str,
    end: &str,
    name: &str,
    shown: &str,
) -> Step<Value> {
    if me
        .function(&format!("{HERE}_is_botframework_attachment_url"), [address])
        .await?
    {
        let end = end.rsplit('/').next().unwrap_or_default();
        let end = match end.split(';').next().unwrap_or_default() {
            "" => "png",
            end => end,
        };
        let name = if name.is_empty() {
            format!("image.{end}")
        } else {
            name.to_owned()
        };
        let Some(stored) = store(me, address, &name, kind).await? else {
            tracing::warn!(
                "[teams] Bot Framework attachment '{shown}' returned data that failed image validation, skipping"
            );
            return Ok(Value::Null);
        };
        let names = ["path", "media_type"];
        let Tuple { items } = read::<Tuple<(Value, Value)>>(&stored, &names).await?;
        return Ok(json!({"$tuple": [items.0, items.1, "image"]}));
    }
    let path: Value = me
        .function(&format!("{HERE}cache_image_from_url"), [address])
        .await?;
    Ok(if is_true(&path) {
        json!({"$tuple": [path, kind, "image"]})
    } else {
        Value::Null
    })
}

/// Loads a file from the web. The key of the bot goes only to a server of Microsoft, and it stays in Python.
async fn load(me: &Live<'_>) -> Step<Value> {
    let address = me.given("url");
    if !me
        .function::<bool>("utils.url_safety:is_safe_url", [&address])
        .await?
    {
        return Err(HermesError::new(
            "builtins:ValueError",
            "Blocked unsafe attachment URL (SSRF protection)",
        ));
    }
    let head = json!({"User-Agent": "Mozilla/5.0 (compatible; HermesAgent/1.0)"});
    let head = me.other("builtins:dict").part_of("", [head]).await?;
    if is_of_microsoft(&address, true).await? {
        let work = async {
            let key = me.part_of("_get_botframework_token", ()).await?;
            let line = me
                .other("operator:concat")
                .part_of("", ("Bearer ", key))
                .await?;
            head.put("", "Authorization", line).await
        };
        if let Err(error) = except(work.await)? {
            tracing::warn!(
                "[teams] Could not acquire Bot Framework token for attachment: {}",
                error.text()
            );
        }
    }
    let guard = me.other("gateway.platforms.base:ssrf_redirect_guard");
    let named = json!({
        "timeout": me.given("timeout"), "follow_redirects": true, "event_hooks": {"response": [guard]},
    });
    let client = me
        .other("utils.url_safety:create_ssrf_safe_async_client")
        .open("", (), named)
        .await?;
    let work = async {
        let answer = client
            .object()?
            .open("stream", ("GET", &address), json!({"headers": head}))
            .await?;
        let work = async {
            let body = answer.object()?;
            body.call::<IgnoredAny>("raise_for_status", ()).await?;
            // The server can give a wrong size, so the reader stops at the limit.
            me.other("gateway.platforms.base:read_httpx_body_with_limit")
                .part_of_named("", [body], json!({"media_type": "attachment"}))
                .await
        };
        let done = work.await;
        answer.leave(done).await
    };
    let done = work.await;
    client.leave(done).await.map(|content| json!(content))
}
