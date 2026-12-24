//! A post that comes in: whether it is for the bot, who wrote it, and what the agent gets.

use serde_json::{Map, Value, json};

use super::{app, outgoing::kind_of, own};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    apps::kit::quote,
    commands::step::{Step, is_a},
    pattern::{Pattern, escape},
    python::{NoValue, is_space, is_true, parse, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::plain,
        values::{Dict, Items, Object, Set, Truth, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.mattermost.adapter:_channel_id_set",
        &[],
        |call, raw: Value| Set {
            items: ids(&raw),
            is_frozen: false
        }
    ),
    app!("_is_configured_bot_user", |bot, user_id: Value| async {
        is_known_bot(bot, &str_of(&user_id)).await
    }),
    app!("_sender_is_bot", |bot, user_id: Value| async {
        match user_id.as_str().filter(|id| !id.is_empty()) {
            Some(id) if bot.child("_session").await?.is_some() => is_bot(bot, id).await,
            _ => Ok(false),
        }
    }),
    app!(
        "_apply_channel_gating",
        |bot, channel_id: String, message_text: String| async {
            for_the_bot(bot, &channel_id, message_text).await
        }
    ),
    app!("_handle_ws_event", |bot, event: Dict| async {
        receive(bot, &event.0).await
    }),
];

/// A person can become a bot at the server, so the answer about an account counts only for some seconds.
const ANSWER_COUNTS: f64 = 60.0;
const NO_ANSWER_COUNTS: f64 = 10.0;
/// The posts come one after the other, so the bot does not wait long for this answer.
const LONGEST_WAIT: f64 = 1.0;
const MOST_ACCOUNTS: usize = 4096;
const ACCOUNTS: &str = "_user_is_bot_cache";

/// The ids in a list, or in a text with commas.
fn ids(raw: &Value) -> Vec<String> {
    let all: Vec<String> = match raw {
        Value::Array(all) => all.iter().map(str_of).collect(),
        raw => str_of(raw).split(',').map(str::to_owned).collect(),
    };
    let mut ids = Vec::new();
    for id in all {
        let id = strip(&id);
        if !id.is_empty() && !ids.iter().any(|other| other == id) {
            ids.push(id.to_owned());
        }
    }
    ids
}

/// Whether the person wrote in the settings that this account is a bot.
async fn is_known_bot(bot: &Live<'_>, id: &str) -> Step<bool> {
    let secret = own(bot, "_get_scoped_secret");
    let list: Value = secret.call("", ("MATTERMOST_BOT_USERS", "")).await?;
    Ok(ids(&list).iter().any(|other| other == id))
}

/// Asks the server whether the account is a bot. A post itself can say anything.
async fn is_bot(bot: &Live<'_>, id: &str) -> Step<bool> {
    let now = async || own(bot, "monotonic").call::<f64>("", ()).await;
    let known: Option<Items<Value>> = bot.call("_user_is_bot_cache.get", [id]).await?;
    if let Some([end, is_bot]) = known.as_ref().map(|known| known.0.as_slice())
        && end.as_f64().is_some_and(|end| end > 0.0)
        && now().await? < end.as_f64().unwrap_or_default()
    {
        return Ok(is_true(is_bot));
    }
    let path = format!("users/{}", quote(id));
    let ask = async { bot.call::<Value>("_api_get", [path]).await };
    let limit = own(bot, "asyncio.timeout");
    let user = match limit.within("", [LONGEST_WAIT], ask).await {
        Err(error)
            if is_a(
                bot,
                &error,
                &["builtins:TimeoutError", "builtins:ValueError"],
            )
            .await? =>
        {
            Value::Null
        }
        user => user?,
    };
    let is_right = user.get("id").is_some_and(|other| other == id);
    let is_bot = is_right.then(|| user.get("is_bot").cloned().unwrap_or(json!(false)));
    let is_bot = is_bot.and_then(|is_bot| is_bot.as_bool());
    let time = if is_bot.is_some() {
        ANSWER_COUNTS
    } else {
        NO_ANSWER_COUNTS
    };
    let accounts = bot.part(ACCOUNTS).await?;
    if known.is_none() && accounts.length().await? >= MOST_ACCOUNTS {
        let first: Vec<Value> = accounts.function("builtins:list", [&accounts]).await?;
        accounts.call::<Value>("pop", [first.first()]).await?;
    }
    let is_bot = is_bot == Some(true);
    let note = Tuple {
        items: (now().await? + time, is_bot),
    };
    accounts.call::<Value>("__setitem__", (id, note)).await?;
    Ok(is_bot)
}

/// A setting of the app: the one of the profile, or the one in its file.
async fn setting(bot: &Live<'_>, key: &str, name: &str, normal: &str) -> Step<Value> {
    let extra = bot.child("config.extra").await?;
    let named = json!({"blank_is_unset": false});
    own(bot, "_extra_or_secret")
        .call_named("", (extra, key, name, normal), named)
        .await
}

/// The text of a post in a channel without the name of the bot, or `None` when it is not for the bot.
async fn for_the_bot(bot: &Live<'_>, channel: &str, mut text: String) -> Step<Option<String>> {
    let has = |list: &Value| ids(list).iter().any(|id| id == channel);
    let allowed = setting(bot, "allowed_channels", "MATTERMOST_ALLOWED_CHANNELS", "").await?;
    if !ids(&allowed).is_empty() && !has(&allowed) {
        tracing::debug!("Mattermost: ignoring message in non-allowed channel: {channel}");
        return Ok(None);
    }
    let needs = setting(bot, "require_mention", "MATTERMOST_REQUIRE_MENTION", "true").await?;
    let needs = !["false", "0", "no"].contains(&str_of(&needs).to_lowercase().as_str());
    let free = "MATTERMOST_FREE_RESPONSE_CHANNELS";
    let free = has(&setting(bot, "free_response_channels", free, "").await?);
    let mut names = Vec::with_capacity(2);
    for field in ["_bot_username", "_bot_user_id"] {
        let name: Value = bot.field(field).await?;
        names.push(format!("@{}", str_of(&name)));
    }
    let lower = text.to_lowercase();
    let is_named = names
        .iter()
        .any(|name| lower.contains(&name.to_lowercase()));
    if needs && !free && !is_named {
        tracing::debug!("Mattermost: skipping non-DM message without @mention (channel={channel})");
        return Ok(None);
    }
    if is_named {
        for name in names {
            let others = Pattern::built(escape(&name), "i").remove(&text);
            strip(&others).clone_into(&mut text);
        }
    }
    Ok(Some(text))
}

/// The fields of a new post.
struct Post {
    fields: Map<String, Value>,
    text: String,
    channel: Value,
    sender: Value,
    id: Value,
    thread: Value,
    /// The kind of the chat, such as `dm`.
    kind: &'static str,
}

impl Post {
    fn field(fields: &Map<String, Value>, name: &str) -> Value {
        fields.get(name).cloned().unwrap_or_else(|| json!(""))
    }

    /// Whether the gateway lets the sender write here. `is_bot` is the answer about the account, if there is one.
    async fn may_write(&self, bot: &Live<'_>, is_bot: Option<&Value>) -> Step<bool> {
        let mut named = json!({"thread_id": self.thread});
        if let Some(is_bot) = is_bot {
            named["is_bot"] = is_bot.clone();
        }
        let who = (&self.sender, self.kind, &self.channel);
        let may: Value = bot.call_named("_is_sender_authorized", who, named).await?;
        Ok(may == true)
    }
}

/// Reads an event of the server. Only a new post of another account counts.
async fn receive(bot: &Live<'_>, event: &Map<String, Value>) -> Step<()> {
    if event.get("event").is_none_or(|name| name != "posted") {
        return Ok(());
    }
    let nothing = Value::Null;
    let data = event.get("data").unwrap_or(&nothing);
    let text = data.get("post").and_then(Value::as_str).unwrap_or_default();
    let post = match parse(text) {
        Ok(post) => post,
        Err(NoValue::Broken) => return Ok(()),
        Err(NoValue::OnlyPython) => bot.function("json:loads", [text]).await?,
    };
    let Value::Object(fields) = post else {
        let text = "the post has no fields";
        return Err(HermesError::new("builtins:AttributeError", text));
    };
    let (sender, id) = (Post::field(&fields, "user_id"), Post::field(&fields, "id"));
    if sender == bot.field::<Value>("_bot_user_id").await?
        || fields.get("type").is_some_and(is_true)
        || bot.call::<Truth>("_dedup.is_duplicate", [&id]).await?.0
    {
        return Ok(());
    }
    let channel = Post::field(&fields, "channel_id");
    let letter = data
        .get("channel_type")
        .and_then(Value::as_str)
        .unwrap_or("O");
    let mut text = str_of(&Post::field(&fields, "message"));
    if letter != "D" {
        match for_the_bot(bot, &str_of(&channel), text).await? {
            Some(rest) => text = rest,
            None => return Ok(()),
        }
    }
    let mut thread = fields.get("root_id").filter(|id| is_true(id)).cloned();
    if thread.is_none()
        && letter != "D"
        && is_true(&id)
        && bot.field::<Value>("_reply_mode").await? == "thread"
    {
        // The post itself becomes the start of a thread.
        thread = Some(id.clone());
    }
    // A phone puts a space before a command.
    let start = text.trim_start_matches(is_space);
    if start.len() < text.len() && start.starts_with('/') {
        text = start.to_owned();
    }
    let kind = kind_of(letter);
    let thread = thread.unwrap_or_default();
    let post = Post {
        fields,
        text,
        channel,
        sender,
        id,
        thread,
        kind,
    };
    hand_over(bot, data, post).await
}

/// Gives a post to the agent.
async fn hand_over(bot: &Live<'_>, data: &Value, post: Post) -> Step<()> {
    let name = data
        .get("sender_name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let name = name.trim_start_matches('@');
    let source = json!({
        "chat_id": post.channel,
        "chat_type": post.kind,
        "user_id": post.sender,
        "user_name": if name.is_empty() { post.sender.clone() } else { json!(name) },
        "thread_id": post.thread,
        "message_id": post.id,
        "is_bot": is_known_bot(bot, &str_of(&post.sender)).await?,
    });
    let source = bot.part_of_named("build_source", (), source).await?;
    look_at_sender(bot, &source, &post).await?;
    let files = post.fields.get("file_ids").filter(|files| is_true(files));
    let is_bot: Value = source.field("is_bot").await?;
    // The files cost the disk of the person, so only somebody who may write can send them.
    let (paths, kinds) = match files {
        Some(files) if post.may_write(bot, Some(&is_bot)).await? => {
            let files: Items<Items<Value>> = bot.call("_download_attachments", [files]).await?;
            let mut files = files.0.into_iter().map(|Items(items)| items);
            (
                files.next().unwrap_or_default(),
                files.next().unwrap_or_default(),
            )
        }
        _ => Default::default(),
    };
    let has = |start: &str| {
        kinds
            .iter()
            .filter_map(Value::as_str)
            .any(|kind| kind.starts_with(start))
    };
    let kind = if post.text.starts_with('/') {
        "gateway.platforms.event:MessageType.COMMAND"
    } else if kinds.is_empty() {
        "gateway.platforms.event:MessageType.TEXT"
    } else if has("image/") {
        "gateway.platforms.event:MessageType.PHOTO"
    } else if has("audio/") {
        "gateway.platforms.event:MessageType.VOICE"
    } else {
        "gateway.platforms.event:MessageType.DOCUMENT"
    };
    let prompt = bot.other("gateway.platforms.base:resolve_channel_prompt");
    let extra = bot.child("config.extra").await?;
    let prompt: Value = prompt.call("", (extra, &post.channel, Value::Null)).await?;
    let event = json!({
        (NEW.as_str()): "plugins.platforms.mattermost.adapter:MessageEvent", "args": [], "named": {
            "text": post.text,
            "message_type": Object::name(kind),
            "source": source,
            "raw_message": post.fields,
            "message_id": post.id,
            "media_urls": paths,
            "media_types": kinds,
            "channel_prompt": prompt,
        },
    });
    bot.call::<Value>("handle_message", [event]).await?;
    Ok(())
}

/// Asks the server about the sender when a bot could have written the post. A mark in the post is only a hint.
async fn look_at_sender(bot: &Live<'_>, source: &Live<'_>, post: &Post) -> Step<()> {
    let extra = bot.child("config.extra").await?;
    let setting = own(bot, "_extra_or_secret");
    let bots = (extra, "allow_bots", "MATTERMOST_ALLOW_BOTS", "none");
    let bots = str_of(&setting.call::<Value>("", bots).await?);
    let bots = strip(&bots).to_lowercase();
    let takes_bots = ["all", "mentions"].contains(&bots.as_str());
    let hint = post
        .fields
        .get("props")
        .and_then(|extra| extra.get("from_bot"));
    let has_hint = hint.is_some_and(|hint| str_of(hint).to_lowercase() == "true");
    if !(has_hint || takes_bots)
        || source.field::<Truth>("is_bot").await?.0
        || source.field::<Truth>("profile_route_rejected").await?.0
    {
        return Ok(());
    }
    let is_ready: Truth = own(bot, "authorization_ready").call("", [bot]).await?;
    let may = is_ready.0 && post.may_write(bot, None).await?;
    if may && has_hint || !may && takes_bots {
        let is_bot: Value = bot.call("_sender_is_bot", [&post.sender]).await?;
        source.set("is_bot", is_bot).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_and_a_text_give_the_same_ids() {
        assert_eq!(ids(&json!(" a, b,,a ")), ["a", "b"]);
        assert_eq!(ids(&json!(["a ", 7, ""])), ["a", "7"]);
    }
}
