//! What an event of Slack says: its workspace, its sender, its text and its files.

use serde_json::{Map, Value, json};

use super::{blocks, forwards};
use crate::gateway::{
    apps::text::{elide, ending, length, longest_mark, text_of},
    commands::loose::{Items, dict, to_text},
    python::{first_letters, is_true, strip},
    rules::{Answer, Rule, values::Object},
};

const MOST_IN_A_PREVIEW: usize = 500;
const MOST_IN_ALL_PREVIEWS: usize = 6000;

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._event_team_id",
        &[],
        |call| {
            let (event, body, installed): (Value, Value, Value) = (
                call.get("event")?,
                call.get("body")?,
                call.get("install_set")?,
            );
            let installed = if installed.is_null() {
                Vec::new()
            } else {
                keys(&installed)?
            };
            Some(workspace(&event, &body, &installed).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._context_channel_id",
        &[],
        |call| Some(shown_channel(&call.get("context")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._parse_users_info",
        &[],
        |call| {
            let (name, is_bot) = person(&call.get("payload")?, &call.get("user_id")?)?;
            Some(json!({"$tuple": [name, is_bot]}).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._workspace_thread_key",
        &[],
        |call| {
            let thread: [Value; 3] = [
                call.get("team_id")?,
                call.get("channel_id")?,
                call.get("thread_ts")?,
            ];
            Some(thread_key(&thread).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._agent_view_context_key",
        &[],
        |call| {
            let (team, user): (Value, Value) = (call.get("team_id")?, call.get("user_id")?);
            Some(view_key(&team, &user).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._interaction_fields",
        &[],
        |call| {
            let (body, action): (Value, Value) = (call.get("body")?, call.get("action")?);
            Some(json!({"$tuple": press(dict(&body)?, dict(&action)?)?}).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._section_text",
        &[],
        |call| {
            let (message, limit): (Value, Option<usize>) =
                (call.get("message")?, call.get("limit")?);
            section(dict(&message)?, limit).map(Answer::from)
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._thread_cache_key",
        &[],
        |call| {
            let (channel, thread, team): (String, String, String) = (
                call.get("channel_id")?,
                call.get("thread_ts")?,
                call.get("team_id")?,
            );
            Some(format!("{channel}:{thread}:{team}").into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._thread_root_message",
        &[],
        |call| {
            let (messages, thread): (Vec<Value>, String) =
                (call.get("messages")?, call.get("thread_ts")?);
            Some(root(&messages, &thread).cloned().into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._first_file_share",
        &[],
        |call| {
            let (file, channel): (Value, String) = (call.get("file_obj")?, call.get("channel_id")?);
            Some(first_share(dict(&file)?, &channel)?.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._append_block_text",
        &[],
        |call| {
            let (text, blocks, bot): (String, Value, String) =
                (call.get("text")?, call.get("blocks")?, call.get("bot_uid")?);
            with_blocks(&text, &blocks, &bot).map(Answer::from)
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._append_link_unfurls",
        &[],
        |call| {
            let (text, attachments): (String, Vec<Value>) =
                (call.get("text")?, call.get("slack_attachments")?);
            with_previews(&text, &attachments).map(Answer::from)
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._render_message_text",
        &[],
        |call| {
            let message: Value = call.get("msg")?;
            let bot: Option<String> = call.get("bot_uid")?;
            let own = call.get::<Items<String>>("own_ids")?.into_vec();
            whole_text(dict(&message)?, &bot.unwrap_or_default(), &own).map(Answer::from)
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._media_message_type",
        &[],
        |call| {
            let types: Vec<String> = call.get("media_types")?;
            Some(kind_of_message(&types, call.get("voice_clip")?).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_file_kind",
        &[],
        |call| {
            let (file, kind): (Value, String) = (call.get("f")?, call.get("mimetype")?);
            Some(kind_of_file(dict(&file)?, &kind)?.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_is_slack_voice_clip",
        &[],
        |call| {
            let file: Value = call.get("file_obj")?;
            Some(is_voice(dict(&file)?)?.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_resolve_slack_audio_ext",
        &[],
        |call| {
            let (file, kind): (Value, Option<String>) =
                (call.get("file_obj")?, call.get("mimetype")?);
            Some(sound_ending(dict(&file)?, &kind.unwrap_or_default())?.into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._button",
        &[],
        |call| {
            let of = |name| call.get::<String>(name);
            let (style, has_emoji): (Option<String>, bool) =
                (call.get("style")?, call.get("emoji")?);
            let button = button(
                &of("text")?,
                &of("action_id")?,
                &of("value")?,
                &style.unwrap_or_default(),
                has_emoji,
            );
            Some(button.into())
        },
    ),
];

/// The names in a dictionary or in a set.
fn keys(value: &Value) -> Option<Vec<String>> {
    if let Some(members) = value
        .get("$set")
        .or(value.get("$tuple"))
        .unwrap_or(value)
        .as_array()
    {
        return Some(members.iter().map(to_text).collect());
    }
    Some(dict(value)?.keys().cloned().collect())
}

/// `value[name]` for a value that can be of another kind. A false one is none.
fn part<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    dict(value)?.get(name).filter(|part| is_true(part))
}

/// The workspace of the bot that an event is for. In a chat that two companies share, a field can name the company of
/// the sender, so a name counts only when the bot has a login there. An empty text is an event for nobody here.
pub(super) fn workspace(event: &Value, body: &Value, installed: &[String]) -> String {
    let team = |value: &Value| match value {
        Value::String(team) => Some(team.clone()),
        team => part(team, "id").map(to_text),
    };
    let allowed = part(body, "authorizations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let allowed = allowed
        .filter_map(|entry| part(entry, "team_id"))
        .map(to_text)
        .next();
    let of = |from| {
        part(from, "team_id")
            .or_else(|| part(from, "team"))
            .and_then(team)
    };
    let mut names = [
        allowed,
        part(body, "team_id").and_then(team),
        of(event),
        of(body),
    ]
    .into_iter()
    .flatten();
    match installed {
        [] => names.next().unwrap_or_default(),
        installed => {
            names
                .find(|name| installed.contains(name))
                .unwrap_or_else(|| match installed {
                    [only] => only.clone(),
                    _ => String::new(),
                })
        }
    }
}

/// The channel that a person looks at while they write to the bot.
pub(super) fn shown_channel(context: &Value) -> String {
    if let Some(channel) = part(context, "channel_id") {
        return to_text(channel);
    }
    let entities = part(context, "entities")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let mut channels = entities.filter_map(|entity| match dict(entity)?.get("value")? {
        Value::String(channel) => text_of(dict(entity)?.get("type"))
            .ends_with("channel_id")
            .then(|| channel.clone()),
        value => part(value, "channel_id").map(to_text),
    });
    channels.next().unwrap_or_default()
}

/// The name of a person and whether it is a bot.
pub(super) fn person(answer: &Value, id: &Value) -> Option<(Value, bool)> {
    let nothing = Map::new();
    let user = match dict(answer)?.get("user") {
        Some(user) => dict(user)?,
        None => &nothing,
    };
    let profile = match user.get("profile") {
        Some(profile) => dict(profile)?,
        None => &nothing,
    };
    let has = |from: &Map<String, Value>, name: &str| from.get(name).is_some_and(is_true);
    let is_bot = has(user, "is_bot") || has(user, "is_workflow_bot") || has(profile, "bot_id");
    let names = [
        profile.get("display_name"),
        profile.get("real_name"),
        user.get("real_name"),
        user.get("name"),
    ];
    let name = names.into_iter().flatten().find(|name| is_true(name));
    Some((name.unwrap_or(id).clone(), is_bot))
}

/// The key of a thread: workspace, channel and thread. Two workspaces can have the same numbers.
pub(super) fn thread_key([team, channel, thread]: &[Value; 3]) -> Value {
    if !is_true(channel) || !is_true(thread) {
        return Value::Null;
    }
    json!({"$tuple": [text_of(Some(team)), to_text(channel), to_text(thread)]})
}

pub(super) fn view_key(team: &Value, user: &Value) -> Value {
    if !is_true(team) || !is_true(user) {
        return Value::Null;
    }
    json!({"$tuple": [to_text(team), to_text(user)]})
}

/// What a person pressed: the button, its value, the message with its number, the channel, and the person.
pub(super) fn press<'a>(
    body: &'a Map<String, Value>,
    action: &'a Map<String, Value>,
) -> Option<[Value; 7]> {
    let inner = |name: &str| match body.get(name) {
        Some(value) => dict(value),
        None => None,
    };
    let is_there = |name: &str| body.get(name).is_none() || inner(name).is_some();
    if !["message", "channel", "user"].into_iter().all(is_there) {
        return None;
    }
    let of = |from: Option<&Map<String, Value>>, name: &str, default: Value| {
        from.and_then(|from| from.get(name))
            .cloned()
            .unwrap_or(default)
    };
    let message = inner("message");
    Some([
        of(Some(action), "action_id", "".into()),
        of(Some(action), "value", "".into()),
        message.cloned().unwrap_or_default().into(),
        of(message, "ts", "".into()),
        of(inner("channel"), "id", "".into()),
        of(inner("user"), "name", "unknown".into()),
        of(inner("user"), "id", "".into()),
    ])
}

/// The text of a card. Slack writes `&amp;` for `&`, so the text can be longer than it was.
pub(super) fn section(message: &Map<String, Value>, limit: Option<usize>) -> Option<String> {
    let blocks = match message.get("blocks") {
        Some(blocks) => blocks.as_array()?.as_slice(),
        None => &[],
    };
    let mut text = "";
    for block in blocks {
        let block = dict(block)?;
        if block.get("type").is_some_and(|kind| kind == "section") {
            let inner = block.get("text").filter(|text| is_true(text));
            text = match inner.map(|inner| dict(inner)?.get("text").map_or(Some(""), Value::as_str))
            {
                Some(text) => text?,
                None => "",
            };
            break;
        }
    }
    Some(
        limit
            .map_or(text, |limit| first_letters(text, limit))
            .to_owned(),
    )
}

/// The first message of a thread.
pub(super) fn root<'a>(messages: &'a [Value], thread: &str) -> Option<&'a Value> {
    messages.iter().find(|message| {
        message
            .get("ts")
            .map_or(thread.is_empty(), |time| time == thread)
    })
}

/// Where a file is in a channel, or else in the first place that has it.
pub(super) fn first_share(file: &Map<String, Value>, channel: &str) -> Option<Map<String, Value>> {
    let places = file.get("shares").filter(|places| is_true(places));
    let places = places
        .map_or_default(dict)
        .into_iter()
        .flat_map(Map::values)
        .filter_map(dict);
    let first = |shares: &Value| -> Option<Value> { shares.as_array()?.first().cloned() };
    let mut other = None;
    for place in places {
        if let Some(shares) = place.get(channel).filter(|shares| is_true(shares)) {
            other = Some(first(shares)?);
            break;
        }
        other = other.or_else(|| {
            place
                .values()
                .find(|shares| is_true(shares))
                .and_then(first)
        });
    }
    match other {
        Some(share) if is_true(&share) => dict(&share).cloned(),
        _ => Some(Map::new()),
    }
}

/// Adds what the blocks of a message say and what its flat text does not have.
pub(super) fn with_blocks(text: &str, parts: &Value, bot: &str) -> Option<String> {
    let mut text = text.to_owned();
    let more = blocks::more_text(parts, &text, bot)?;
    let more = strip(&more);
    if !more.is_empty() {
        let length = length(more);
        tracing::debug!(
            "Slack: extracted additional text from blocks (likely quoted/forwarded content; chars={length})"
        );
        text = String::from(strip(&format!("{}\n{more}", strip(&text))));
    }
    let payload = blocks::payload(parts, blocks::MOST_IN_A_PAYLOAD)?;
    if !payload.is_empty() {
        text = String::from(strip(&format!("{}\n\n{payload}", strip(&text))));
    }
    Some(text)
}

/// Adds the previews of links. A forwarded message is no preview, and one of the bot itself is only an echo.
pub(super) fn with_previews(text: &str, attachments: &[Value]) -> Option<String> {
    let mut parts = Vec::new();
    let mut room = MOST_IN_ALL_PREVIEWS;
    for attachment in attachments {
        let whole = attachment;
        let attachment = dict(attachment)?;
        let has = |name: &str| attachment.get(name).is_some_and(is_true);
        let of = |name: &str| text_of(attachment.get(name));
        if has("is_msg_unfurl") || forwards::is_forward(whole) {
            continue;
        }
        let (title, footer) = (of("title"), of("footer"));
        let link = if has("title_link") {
            of("title_link")
        } else {
            of("from_url")
        };
        let header = match (title.is_empty(), link.is_empty()) {
            (false, false) => format!("📎 [{title}]({link})"),
            (true, true) => String::new(),
            _ => format!("📎 {title}{link}"),
        };
        let written = ["text", "fallback"].into_iter().find(|name| has(name));
        let mut body = match written {
            Some(name) => strip(attachment.get(name)?.as_str()?).to_owned(),
            None => String::new(),
        };
        if length(&body) > MOST_IN_A_PREVIEW {
            body = format!("{}...", first_letters(&body, MOST_IN_A_PREVIEW - 3));
        }
        if room > 0 {
            let nothing = json!([]);
            let inner = blocks::text(
                attachment
                    .get("blocks")
                    .filter(|blocks| is_true(blocks))
                    .unwrap_or(&nothing),
            )?;
            let has_room = length(&inner) <= room || room > longest_mark();
            let inner = if has_room {
                elide(&inner, room)
            } else {
                String::new()
            };
            if !inner.is_empty() && !body.contains(&inner) {
                room = room.saturating_sub(length(&inner));
                body = if body.is_empty() {
                    inner
                } else {
                    strip(&format!("{body}\n{inner}")).to_owned()
                };
            }
        }
        let mut section = match (header.is_empty(), body.is_empty()) {
            (false, false) => format!("{header}\n   {body}"),
            (false, true) => header.clone(),
            (true, false) => format!("📎 {body}"),
            (true, true) => continue,
        };
        if text.contains(&section) {
            continue;
        }
        if !footer.is_empty() {
            section = format!("{section}\n   _{footer}_");
        }
        let has_text = !header.is_empty() || written.is_some() || !footer.is_empty();
        parts.push(forwards::preview(attachment, &section, has_text)?);
    }
    if parts.is_empty() {
        return Some(text.to_owned());
    }
    tracing::debug!(
        "Slack: appended {} link unfurl(s) to message text",
        parts.len()
    );
    Some(strip(&format!("{}\n\n{}", strip(text), parts.join("\n\n"))).to_owned())
}

/// The text of a message in a thread, with what its blocks, attachments and files say.
pub(super) fn whole_text(
    message: &Map<String, Value>,
    bot: &str,
    own: &[String],
) -> Option<String> {
    let nothing = json!([]);
    let of = |name: &str| message.get(name).filter(|value| is_true(value));
    let text = match of("text") {
        Some(text) => strip(text.as_str()?),
        None => "",
    };
    let text = match bot {
        "" => text.to_owned(),
        bot => strip(&text.replace(&format!("<@{bot}>"), "")).to_owned(),
    };
    let parts = of("blocks");
    let mut more: Vec<String> = Vec::new();
    let is_new = |piece: &str, base: &str, more: &[String]| {
        !base.contains(piece) && more.iter().all(|known| !known.contains(piece))
    };
    if let Some(parts) = parts {
        let rich = blocks::more_text(parts, &text, bot)?;
        let rich = strip(&rich);
        if !rich.is_empty() {
            more.push(rich.to_owned());
        }
        for block in parts.as_array()? {
            let Some(block) = dict(block) else {
                if is_true(block) {
                    return None;
                }
                continue;
            };
            let kind = block
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let inner = block
                .get("text")
                .and_then(dict)
                .and_then(|inner| inner.get("text"));
            if let Some(inner) = inner.filter(|inner| is_true(inner))
                && ["section", "header", "context"].contains(&kind)
            {
                let inner = strip(inner.as_str()?);
                if !inner.is_empty() && is_new(inner, &text, &more) {
                    more.push(inner.to_owned());
                }
            }
        }
    }
    let bot_alone = [bot.to_owned()];
    let own = match own {
        [] if !bot.is_empty() => &bot_alone,
        own => own,
    };
    let attached = blocks::text_of_attachments(of("attachments").unwrap_or(&nothing), own, &text)?;
    let attached = strip(&attached);
    if !attached.is_empty() && is_new(attached, &text, &more) {
        more.push(attached.to_owned());
    }
    if let Some(parts) = parts {
        let shown = blocks::unescape(&text);
        let links = blocks::links(parts);
        let links: Vec<_> = links
            .into_iter()
            .filter(|link| is_new(link, &shown, &more))
            .collect();
        if !links.is_empty() {
            more.push(format!("URLs: {}", links.join(", ")));
        }
    }
    let files = message
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let marks: Vec<_> = files.filter_map(dict).map(forwards::marker).collect();
    if !marks.is_empty() {
        more.push(marks.join(" "));
    }
    let more = more.join("\n");
    Some(match (text.is_empty(), more.is_empty()) {
        (_, true) => text,
        (true, false) => more,
        (false, false) => strip(&format!("{text}\n{more}")).to_owned(),
    })
}

/// The class of a message with files. A sound is a message to the agent when the person recorded it.
pub(super) fn kind_of_message(types: &[String], is_voice: bool) -> Object {
    let has = |start: &str| types.iter().any(|kind| kind.starts_with(start));
    let kind = match () {
        () if types.is_empty() => "TEXT",
        () if has("image/") => "PHOTO",
        () if has("video/") => "VIDEO",
        () if has("audio/") && is_voice => "VOICE",
        () if has("audio/") => "AUDIO",
        () => "DOCUMENT",
    };
    Object::name(&format!("gateway.platforms.event:MessageType.{kind}"))
}

pub(super) fn kind_of_file(file: &Map<String, Value>, kind: &str) -> Option<&'static str> {
    Some(match kind.split_once('/') {
        Some(("image", _)) => "image",
        Some(("audio", _)) => "audio",
        Some(("video", _)) if is_voice(file)? => "voice clip",
        Some(("video", _)) => "video",
        _ => "document",
    })
}

/// `(file.get(name) or "").strip()`. Another kind of value is none.
fn word<'a>(file: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    match file.get(name).filter(|value| is_true(value)) {
        Some(value) => value.as_str().map(strip),
        None => Some(""),
    }
}

/// Whether a person recorded this file in Slack. Slack can say that it is a video, but it has only sound.
pub(super) fn is_voice(file: &Map<String, Value>) -> Option<bool> {
    let is_sound = word(file, "subtype")?.to_lowercase() == "slack_audio";
    Some(
        is_sound
            || word(file, "name")?
                .to_lowercase()
                .starts_with("audio_message"),
    )
}

/// The ending for a sound file. A program that writes down speech looks at the ending, so it must fit to the content:
/// Slack records MP4, and `.ogg` would be wrong for it.
pub(super) fn sound_ending(file: &Map<String, Value>, kind: &str) -> Option<String> {
    const KNOWN: [&str; 10] = [
        ".mp3", ".mp4", ".mpeg", ".mpga", ".m4a", ".wav", ".webm", ".ogg", ".aac", ".flac",
    ];
    let ending = ending(word(file, "name")?).to_lowercase();
    if KNOWN.contains(&ending.as_str()) {
        return Some(ending);
    }
    let kind = strip(kind.split(';').next()?).to_lowercase();
    let ending = match kind.as_str() {
        "audio/ogg" | "audio/opus" => ".ogg",
        "audio/mpeg" | "audio/mp3" => ".mp3",
        "audio/wav" | "audio/x-wav" => ".wav",
        "audio/webm" => ".webm",
        "audio/flac" | "audio/x-flac" => ".flac",
        _ => ".m4a",
    };
    Some(ending.to_owned())
}

/// The class of a sound file with this ending.
pub(super) fn sound_kind(ending: &str) -> &'static str {
    match ending {
        ".mp3" | ".mpeg" | ".mpga" => "audio/mpeg",
        ".wav" => "audio/wav",
        ".webm" => "audio/webm",
        ".ogg" => "audio/ogg",
        ".aac" => "audio/aac",
        ".flac" => "audio/flac",
        _ => "audio/mp4",
    }
}

pub(super) fn button(text: &str, action: &str, value: &str, style: &str, has_emoji: bool) -> Value {
    let mut label = json!({"type": "plain_text", "text": text});
    if has_emoji {
        label["emoji"] = true.into();
    }
    let mut button = json!({"type": "button", "text": label});
    if !style.is_empty() {
        button["style"] = style.into();
    }
    button["action_id"] = action.into();
    button["value"] = value.into();
    button
}
