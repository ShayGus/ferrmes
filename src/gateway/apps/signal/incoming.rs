//! What comes from Signal: the messages of people and groups, the messages to oneself, and who a person is.

use serde_json::{Map, Value, json};

use super::{people, text::with_names};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::app_text::hidden_phone,
    apps::kit::text_of,
    commands::step::{Step, except, is_a, log_error},
    python::{first_letters, number, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Object, Set, Truth, Tuple, is_true},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.signal.adapter:SignalAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_unwrap_sync_message", |bot, envelope_data: Dict| async {
        let Some(sent) = sent_by_oneself(&envelope_data.0)? else {
            return Ok(None);
        };
        let own: Value = bot.field("_account_normalized").await?;
        if !is_new(bot, sent, &own).await? {
            return Ok(None);
        }
        let mut data = envelope_data.0.clone();
        data.insert("dataMessage".to_owned(), json!(sent));
        Ok(Some(data))
    }),
    app!(
        "_apply_group_mention_rules",
        |bot, text: Option<String>, data_message: Dict| async {
            let own: String = bot.field("_account_normalized").await?;
            let must = bot.field::<Truth>("require_mention").await?.0;
            let mentions = list_of(&data_message.0, "mentions")?;
            let said = to_the_bot(bot, &own, must, text.clone(), &mentions).await?;
            let is_for_us = said.is_some();
            Ok(Tuple {
                items: (is_for_us, said.unwrap_or(text)),
            })
        }
    ),
    app!(
        "_collect_attachments",
        |bot, attachments_data: Vec<Dict>| async {
            let files: Vec<_> = attachments_data.into_iter().map(|file| file.0).collect();
            let items = collect(bot, &files).await?;
            Ok(Tuple { items })
        }
    ),
    app!("_handle_envelope", |bot, envelope: Dict| async {
        let data = match envelope.0.get("envelope") {
            Some(Value::Object(data)) => data,
            Some(_) => return Err(for_python()),
            None => &envelope.0,
        };
        handle(bot, data).await
    }),
    app!("_group_allowed", |bot, group_id: Value| is_open(
        bot, &group_id
    )),
];

const MODULE: &str = "plugins.platforms.signal.adapter";
/// The gateway does not load a larger file.
const LARGEST: &str = "plugins.platforms.signal.adapter:SIGNAL_MAX_ATTACHMENT_SIZE";

type Fields = Map<String, Value>;

/// A dictionary in a message. An empty one is the same as none.
fn part<'a>(fields: &'a Fields, name: &str) -> Step<Option<&'a Fields>> {
    match fields.get(name).filter(|part| is_true(part)) {
        None => Ok(None),
        Some(Value::Object(part)) => Ok(Some(part)),
        Some(_) => Err(for_python()),
    }
}

/// A list of dictionaries in a message.
fn list_of(fields: &Fields, name: &str) -> Step<Vec<Fields>> {
    let list = match fields.get(name).filter(|list| is_true(list)) {
        None => return Ok(Vec::new()),
        Some(Value::Array(list)) => list.iter(),
        Some(_) => return Err(for_python()),
    };
    let list = list.map(|item| item.as_object().cloned());
    list.collect::<Option<_>>().ok_or_else(for_python)
}

/// The first of the names that has a value.
fn first<'a>(fields: &'a Fields, names: &[&str]) -> Option<&'a Value> {
    let mut values = names.iter().filter_map(|name| fields.get(*name));
    values.find(|value| is_true(value))
}

/// The message that the person wrote on another device of the same account.
fn sent_by_oneself(data: &Fields) -> Step<Option<&Fields>> {
    let sync = data.get("syncMessage").and_then(Value::as_object);
    let sent = sync.and_then(|sync| sync.get("sentMessage"));
    let sent = sent
        .and_then(Value::as_object)
        .filter(|sent| !sent.is_empty());
    if let Some(sent) = sent {
        part(sent, "groupInfo")?;
    }
    Ok(sent)
}

/// Whether a message of one's own account is for the bot. Its own answers come back this way too.
async fn is_new(bot: &Live<'_>, sent: &Fields, own: &Value) -> Step<bool> {
    let to = first(sent, &["destinationNumber", "destination"]);
    let group = part(sent, "groupInfo")?.and_then(|group| first(group, &["groupId"]));
    if to != Some(own) && group.is_none() {
        return Ok(false);
    }
    let time = sent.get("timestamp").unwrap_or(&Value::Null);
    Ok(!people::is_echo(bot, time).await?)
}

/// The text without the name of the bot, or `None` when the message in a group is not for the bot. Without the cut,
/// the agent reads `@+155… say hello` as an order to write to this number.
async fn to_the_bot(
    bot: &Live<'_>,
    own: &str,
    must: bool,
    text: Option<String>,
    mentions: &[Fields],
) -> Step<Option<Option<String>>> {
    let name = format!("@{own}");
    let is_in_text = !own.is_empty() && text.as_ref().is_some_and(|text| text.contains(&name));
    let is_named = |mention: &Fields| {
        let mut names = ["number", "uuid"].iter();
        names.any(|name| mention.get(*name).is_some_and(|name| name == own))
    };
    if must && !is_in_text && !mentions.iter().any(is_named) {
        tracing::debug!("Signal: ignoring group message (require_mention=true, bot not mentioned)");
        return Ok(None);
    }
    let text = match text {
        Some(text) if !text.is_empty() && !own.is_empty() => text,
        text => return Ok(Some(text)),
    };
    let mut text = text.replace(&name, "");
    let id: Value = bot.call("_recipient_uuid_by_number.get", [own]).await?;
    if is_true(&id) {
        text = text.replace(&format!("@{}", str_of(&id)), "");
    }
    // The cut leaves two spaces. A new line stays.
    let text = text.replace("  ", " ");
    Ok(Some(Some(strip(&text).to_owned())))
}

/// The paths of the files in a message, and their types.
async fn collect(bot: &Live<'_>, files: &[Fields]) -> Step<(Vec<Value>, Vec<Value>)> {
    let (mut paths, mut types) = (Vec::new(), Vec::new());
    let most: f64 = bot.other(LARGEST).field("").await?;
    for file in files {
        let Some(id) = first(file, &["id"]) else {
            continue;
        };
        let size = file.get("size").cloned().unwrap_or_else(|| json!(0));
        if number(&size).is_some_and(|size| size > most) {
            let size = str_of(&size);
            tracing::warn!("Signal: attachment too large ({size} bytes), skipping");
            continue;
        }
        let load = async {
            let found = bot.call::<Tuple<(Value, String)>>("_fetch_attachment", [id]);
            let (path, ending) = found.await?.items;
            if is_true(&path) {
                paths.push(path);
                types.push(if let Some(kind) = first(file, &["contentType"]) {
                    kind.clone()
                } else {
                    let find = "plugins.platforms.signal.adapter:_ext_to_mime";
                    bot.function(find, [ending]).await?
                });
            }
            Ok(())
        };
        if let Err(error) = except(load.await)? {
            let text = format!("Signal: failed to fetch attachment {}", str_of(id));
            log_error(bot, MODULE, "error", &text, &error).await?;
        }
    }
    Ok((paths, types))
}

/// Whether the bot answers in this group. Without a list it answers in none.
async fn is_open(bot: &Live<'_>, group: &Value) -> Step<bool> {
    let groups: Set<Value> = bot.field("group_allow_from").await?;
    if groups.items.is_empty() {
        tracing::debug!("Signal: ignoring group message (no SIGNAL_GROUP_ALLOWED_USERS)");
        return Ok(false);
    }
    let is_open = groups.items.iter().any(|open| open == "*" || open == group);
    if !is_open {
        let short = Some(text_of(Some(group))).filter(|group| !group.is_empty());
        let short = short
            .as_deref()
            .map_or("?", |group| first_letters(group, 8));
        tracing::debug!("Signal: group {short} not in allowlist");
    }
    Ok(is_open)
}

/// The parts of a message that Rust can read. All of them are known before the first change, so Python can still do
/// the work for a strange message.
struct Message<'a> {
    fields: &'a Fields,
    group: Option<&'a Fields>,
    text: Option<String>,
    mentions: Vec<Fields>,
    quote: Fields,
    files: Vec<Fields>,
}

impl<'a> Message<'a> {
    /// `None` for an event without a message.
    fn of(data: &'a Fields, note: Option<&'a Fields>) -> Step<Option<Self>> {
        let fields = match note {
            Some(note) => Some(note),
            None => match part(data, "dataMessage")? {
                Some(message) => Some(message),
                // A changed message has its new text here.
                None => part(data, "editMessage")?
                    .map(|edit| part(edit, "dataMessage"))
                    .transpose()?
                    .flatten(),
            },
        };
        let Some(fields) = fields else {
            return Ok(None);
        };
        let text = match fields.get("message") {
            None => Some(String::new()),
            Some(Value::Null) => None,
            Some(Value::String(text)) => Some(text.clone()),
            Some(_) => return Err(for_python()),
        };
        if fields
            .get("attachments")
            .is_some_and(|files| !files.is_array())
        {
            return Err(for_python());
        }
        Ok(Some(Self {
            fields,
            group: part(fields, "groupInfo")?,
            text,
            mentions: list_of(fields, "mentions")?,
            quote: part(fields, "quote")?.cloned().unwrap_or_default(),
            files: list_of(fields, "attachments")?,
        }))
    }
}

/// Reads one event of `signal-cli` and gives the message to the gateway.
async fn handle(bot: &Live<'_>, data: &Fields) -> Step<()> {
    let time = data.get("timestamp").cloned().unwrap_or_else(|| json!(0));
    if is_true(&time) && number(&time).is_none() {
        return Err(for_python());
    }
    let is_note = data.contains_key("syncMessage");
    let own: Value = bot.field("_account_normalized").await?;
    let note = if is_note {
        sent_by_oneself(data)?
    } else {
        None
    };
    let message = Message::of(data, note)?;
    if is_note {
        let Some(note) = note else {
            return Ok(()); // for example that the person read a message
        };
        if !is_new(bot, note, &own).await? {
            return Ok(());
        }
    }
    let sender = first(data, &["sourceNumber", "sourceUuid", "source"]);
    let id = data.get("sourceUuid").unwrap_or(&Value::Null);
    let Some(sender) = sender else {
        tracing::debug!("Signal: ignoring envelope with no sender");
        return Ok(());
    };
    people::remember(bot, sender, id).await?;
    // Without this rule the bot answers itself without end.
    if is_true(&own) && *sender == own && !is_note {
        return Ok(());
    }
    if first(data, &["storyMessage"]).is_some() && bot.field::<Truth>("ignore_stories").await?.0 {
        return Ok(());
    }
    let Some(message) = message else {
        return Ok(());
    };
    pass_on(bot, data, sender, message, &time).await
}

/// Who writes and where.
struct Place<'a> {
    source: Live<'a>,
    chat: String,
}

async fn place<'a>(
    bot: &Live<'a>,
    data: &Fields,
    sender: &Value,
    group: Option<&Fields>,
) -> Step<Place<'a>> {
    let id = group.and_then(|group| first(group, &["groupId"]));
    let chat = id.map_or_else(|| str_of(sender), |id| format!("group:{}", str_of(id)));
    let name = data.get("sourceName").cloned().unwrap_or_else(|| json!(""));
    let named = json!({
        "chat_id": chat,
        "chat_name": group.map_or(Some(&name), |group| group.get("groupName")),
        "chat_type": if id.is_some() { "group" } else { "dm" },
        "user_id": sender,
        "user_name": if is_true(&name) { &name } else { sender },
        "user_id_alt": first(data, &["sourceUuid"]),
        "chat_id_alt": id,
    });
    let source = bot.part_of_named("build_source", (), named).await?;
    Ok(Place { source, chat })
}

async fn pass_on(
    bot: &Live<'_>,
    data: &Fields,
    sender: &Value,
    message: Message<'_>,
    time: &Value,
) -> Step<()> {
    let group = message.group.and_then(|group| first(group, &["groupId"]));
    if let Some(group) = group
        && !bot.call::<Truth>("_group_allowed", [group]).await?.0
    {
        return Ok(());
    }
    let mut text = message.text;
    if !message.mentions.is_empty() {
        let named = text.map(|text| with_names(text, message.mentions).ok_or_else(for_python));
        text = named.transpose()?;
    }
    if group.is_some() {
        let rules = bot.call::<Tuple<(Truth, Option<String>)>>(
            "_apply_group_mention_rules",
            (&text, message.fields),
        );
        let (is_for_us, said) = rules.await?.items;
        if !is_for_us.0 {
            return Ok(());
        }
        text = said;
    }
    let place = place(bot, data, sender, message.group).await?;
    let hidden = hidden_phone(&str_of(sender));
    let (paths, types) = if message.files.is_empty() {
        Default::default()
    } else if may_send_files(bot, sender, &place).await? {
        collect(bot, &message.files).await?
    } else {
        tracing::debug!("Signal: skipping attachments for unauthorized sender {hidden}");
        Default::default()
    };
    let text = text.unwrap_or_default();
    if strip(&text).is_empty() && paths.is_empty() {
        // For example a new picture of the person. An empty message must not start the agent.
        tracing::debug!("Signal: skipping contentless envelope from {hidden} (0 attachments)");
        return Ok(());
    }
    let quote = &message.quote;
    let quoted = first(quote, &["id"]).map(str_of);
    let author = people::author_of(quote);
    let is_own = people::is_own(bot, quoted.as_deref(), author.as_deref()).await?;
    let event = json!({
        (NEW.as_str()): "plugins.platforms.signal.adapter:MessageEvent", "args": [], "named": {
            "source": place.source,
            "message_type": kind_of(&types, &message.files),
            "media_urls": paths,
            "media_types": types,
            "timestamp": time_of(bot, time).await?,
            "raw_message": {
                "sender": sender, "timestamp_ms": time, "quote": Some(quote).filter(|quote| !quote.is_empty()),
            },
            "reply_to_message_id": quoted,
            "reply_to_text": quote.get("text"),
            "reply_to_author_id": author,
            "reply_to_author_name": name_of(quote),
            "reply_to_is_own_message": is_own,
            "text": text,
        },
    });
    tracing::debug!(
        "Signal: message from {hidden} in {}: {}",
        first_letters(&place.chat, 20),
        first_letters(&text, 50)
    );
    bot.call::<Value>("handle_message", [event]).await?;
    Ok(())
}

/// `quote.get("authorName") or quote.get("authorProfileName")`.
fn name_of(quote: &Fields) -> Option<&Value> {
    let name = quote.get("authorName").filter(|name| is_true(name));
    name.or_else(|| quote.get("authorProfileName"))
}

/// Whether the gateway may copy the files of this person. The text goes on in any case, because the gateway answers a
/// person that it does not know.
async fn may_send_files(bot: &Live<'_>, sender: &Value, place: &Place<'_>) -> Step<bool> {
    let ready = "plugins.platforms.signal.adapter:authorization_ready";
    if !bot.function::<Truth>(ready, [bot]).await?.0 {
        return Ok(false);
    }
    let kind: Value = place.source.field("chat_type").await?;
    // Another bot gets the verdict for bots.
    let is_bot = json!({"is_bot": place.source.field::<Value>("is_bot").await?});
    let may = bot.call_named::<Value>("_is_sender_authorized", (sender, kind, &place.chat), is_bot);
    Ok(may.await? == true)
}

/// The kind of the message for the gateway. The first kind that fits one of the files wins, and all other files are
/// documents.
fn kind_of(types: &[Value], files: &[Fields]) -> Object {
    let is_kind = |start: &str| {
        let mut types = types.iter().filter_map(Value::as_str);
        types.any(|kind| kind.starts_with(start))
    };
    let is_sound = |file: &&Fields| text_of(file.get("contentType")).starts_with("audio/");
    let mut sounds = files.iter().filter(is_sound).peekable();
    // A new `signal-cli` says which file a person recorded. An old one does not, so a sound is a voice then.
    let is_no_voice = |file: &Fields| file.get("isVoiceNote") == Some(&json!(false));
    Object::name(if types.is_empty() {
        "gateway.platforms.event:MessageType.TEXT"
    } else if is_kind("audio/") {
        if sounds.peek().is_some() && sounds.all(is_no_voice) {
            "gateway.platforms.event:MessageType.AUDIO"
        } else {
            "gateway.platforms.event:MessageType.VOICE"
        }
    } else if is_kind("image/") {
        "gateway.platforms.event:MessageType.PHOTO"
    } else if is_kind("video/") {
        "gateway.platforms.event:MessageType.VIDEO"
    } else {
        "gateway.platforms.event:MessageType.DOCUMENT"
    })
}

/// When the person sent the message. Without a time that Python can read, it is now.
async fn time_of(bot: &Live<'_>, time: &Value) -> Step<Value> {
    let clock = bot.other("plugins.platforms.signal.adapter:datetime");
    let zone = json!({"tz": Object::name("datetime:UTC")});
    if let Some(time) = number(time).filter(|time| *time != 0.0) {
        let made = clock.part_of_named("fromtimestamp", [time / 1000.0], zone.clone());
        match made.await {
            Ok(time) => return Ok(json!(time)),
            Err(error)
                if is_a(bot, &error, &["builtins:ValueError", "builtins:OSError"]).await? => {}
            Err(error) => return Err(error),
        }
    }
    Ok(json!(clock.part_of_named("now", (), zone).await?))
}
