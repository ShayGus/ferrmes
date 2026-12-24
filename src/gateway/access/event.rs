//! A message that came in, with all that the app says about it. It is `gateway/platforms/event.py` of Hermes. The
//! object stays in Python, and these are its methods.

use regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::LazyLock;

use super::{
    adapters::text,
    ask::{Done, ask},
};
use crate::gateway::{
    python::{is_space, pattern, strip, words},
    rules::{
        Answer, Call, Rule,
        live::Live,
        values::{Object, Set, Truth, Tuple, is_true, members, to_text},
    },
};

const LONGEST_NAME: usize = 255;
const LONGEST_ENDING: usize = 16;
/// Another event that a plugin made this one from.
const BEFORE: &str = "_rewritten_from";

/// The files that the desktop app writes before the text of a person, such as `@image:/tmp/foo.png`.
static FILES: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?i:@(?:image|file|url):[^\n]+\n?)+"));
/// Letters without a picture, such as a line end or a change of the direction of the text.
static HIDDEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{Cc}\p{Cf}]"));

const TEXT: &[&str] = &[".self.text", ".self.allow_gateway_control"];
const TWO_REPLIES: &[&str] = &[
    ".self.reply_to_message_id",
    ".self.reply_to_text",
    ".self.reply_to_author_id",
    ".self.reply_to_author_name",
    ".self.reply_to_is_own_message",
    ".other.reply_to_message_id",
    ".other.reply_to_text",
    ".other.reply_to_author_id",
    ".other.reply_to_author_name",
    ".other.reply_to_is_own_message",
];
const TWO_SENDERS: &[&str] = &[
    ".self.source.platform.value",
    ".self.source.platform",
    ".self.source.user_id_alt",
    ".self.source.user_id",
    ".self.source.chat_type",
    ".self.source.chat_id",
    ".other.source.platform.value",
    ".other.source.platform",
    ".other.source.user_id_alt",
    ".other.source.user_id",
    ".other.source.chat_type",
    ".other.source.chat_id",
];

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.event:clean_attachment_filename",
        &[],
        |call| {
            let name: Value = call.get("name")?;
            Some(clean_name(name.as_str().unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent._command_text",
        TEXT,
        |call| Some(command_text(&written(call)?).into()),
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent.is_command",
        TEXT,
        |call| {
            let Truth(may_command) = call.need(TEXT[1])?;
            Some((may_command && command_text(&written(call)?).starts_with('/')).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent.get_command",
        TEXT,
        |call| {
            let Truth(may_command) = call.need(TEXT[1])?;
            let written = written(call)?;
            Some(
                command(command_text(&written))
                    .filter(|_| may_command)
                    .into(),
            )
        },
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent.get_command_args",
        TEXT,
        |call| {
            let Truth(may_command) = call.need(TEXT[1])?;
            let written = written(call)?;
            let words = command_text(&written);
            if !may_command || !words.starts_with('/') {
                return Some(call.need::<Value>(TEXT[0])?.into());
            }
            let first = words.find(is_space);
            let rest = first.map_or("", |end| words[end..].trim_start_matches(is_space));
            // The keyboard of an iPhone makes other lines of `--` and `-`.
            Some(
                rest.replace("\u{2014}\u{2014}", "--")
                    .replace('\u{2014}', "--")
                    .replace('\u{2013}', "-")
                    .into(),
            )
        },
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent._replies_to_message",
        &[".self.reply_to_text"],
        |call| Some(is_true(&call.need(".self.reply_to_text")?).into()),
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent.reply_context",
        TWO_REPLIES,
        |call| Answer::of(&Reply::of(call, "self")?.0),
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent.reply_context_conflicts",
        TWO_REPLIES,
        |call| {
            let [mine, other] = [Reply::of(call, "self")?, Reply::of(call, "other")?];
            Some((mine.has_text() && other.has_text() && mine.0.items != other.0.items).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent._burst_sender",
        TWO_SENDERS,
        |call| {
            let sender = Some(sender(call, "self")?).filter(|sender| !sender.is_empty());
            Answer::of(&sender.map(|items| Tuple { items }))
        },
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent.same_burst_sender",
        TWO_SENDERS,
        |call| {
            let mine = sender(call, "self")?;
            Some((!mine.is_empty() && mine == sender(call, "other")?).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.event:MessageEvent.sender_id",
        &[".self.user_id", ".self.source.user_id"],
        |call| {
            let own: Value = call.need(".self.user_id")?;
            let place = || call.need(".self.source.user_id").unwrap_or_default();
            Some(if own.is_null() { place() } else { own }.into())
        },
    ),
    function!(
        "gateway.platforms.event:MessageEvent.set_turn_origin",
        &[":TURN_ORIGINS"],
        |call| {
            let origin: Value = call.get("origin")?;
            let known: Set<Value> = call.need(":TURN_ORIGINS")?;
            let origin = known.items.contains(&origin).then_some(origin);
            let event = Live::argument(&call, "self");
            event.set("_turn_origin", origin).await
        }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.turn_origin",
        &[],
        |call| { first_known(&call, "_turn_origin").await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.clear_turn_origin",
        &[],
        |call| { mark_all(&call, "_turn_origin", Value::Null).await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.accept_interrupt",
        &[],
        |call| { mark_all(&call, "_interrupt_accepted", true).await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.webhook_delivery_platforms",
        &[],
        |call| { first_known(&call, "_webhook_delivery_platforms").await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.turn_client",
        &[],
        |call| { first_known(&call, "_turn_client").await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.set_webhook_delivery_platforms",
        &[],
        |call| {
            let event = Live::argument(&call, "self");
            let targets = targets(&call.get("deliver")?).map(|items| Tuple { items });
            event.set("_webhook_delivery_platforms", targets).await
        }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.set_turn_client",
        &[],
        |call| { set_client(&call, &call.get("client")?).await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.absorb_reply_expected",
        &[],
        |call| { Two::of(&call).take_expected().await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.absorb_reply_context",
        TWO_REPLIES,
        |call| {
            let [mine, other] = [Reply::of(&call, "self")?, Reply::of(&call, "other")?];
            Two::of(&call).take_reply(&mine, other).await
        }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.absorb_debounced_text",
        TWO_REPLIES,
        |call| {
            let [mine, other] = [Reply::of(&call, "self")?, Reply::of(&call, "other")?];
            Two::of(&call).take_text(&mine, other).await
        }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.absorb_turn_input",
        &[],
        |call| { Two::of(&call).take_input().await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent._absorb_voice_consult",
        &[],
        |call| { Two::of(&call).take_voice().await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.extend_media",
        &[],
        |call| { Two::of(&call).take_files().await }
    ),
    function!(
        "gateway.platforms.event:MessageEvent.forget_pending_stt",
        &[],
        |call| {
            let event = Live::argument(&call, "self");
            forget_speech(&event).await
        }
    ),
    Rule::plain(
        "gateway.platforms.event:shared_sender_suffix",
        &[".event.user_id", ".event.source", ".event.source.user_id"],
        |call| {
            call.need::<Value>(".event.source")?;
            let place = call.need(".event.source.user_id").unwrap_or_default();
            let sender = [call.need(".event.user_id").unwrap_or_default(), place];
            let sender = sender.iter().find(|sender: &&Value| is_true(sender));
            Some(match sender {
                Some(sender) => format!(":from:{}", to_text(sender)?).into(),
                None => "".into(),
            })
        },
    ),
    Rule::flow("gateway.platforms.event:text_batch_slot", &[], |call| {
        Box::pin(async move { Some(Answer::result(slot(&call).await)) })
    }),
];

/// The last part of a path without hidden letters. It is empty for a name that nobody can use.
pub(super) fn clean_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = HIDDEN.replace_all(name, "");
    let name = strip(&name);
    if matches!(name, "." | "..") {
        return String::new();
    }
    let letters: Vec<char> = name.chars().collect();
    if letters.len() <= LONGEST_NAME {
        return name.to_owned();
    }
    let ending = match name.rsplit_once('.') {
        Some((start, ending)) if !start.is_empty() && ending.chars().count() <= LONGEST_ENDING => {
            format!(".{ending}")
        }
        _ => String::new(),
    };
    let start = letters.iter().take(LONGEST_NAME - ending.chars().count());
    start.collect::<String>() + &ending
}

/// The text of the event. `None` counts as an empty text.
fn written(call: &Call) -> Option<String> {
    call.need::<Option<String>>(TEXT[0])
        .map(Option::unwrap_or_default)
}

/// The text without the files before it.
fn command_text(written: &str) -> &str {
    let words = written.trim_start_matches(is_space);
    let files = FILES.find(words).map_or(0, |files| files.end());
    words[files..].trim_start_matches(is_space)
}

/// Whether the text of a message is a command.
pub(in crate::gateway) fn is_command(text: &str) -> bool {
    command(command_text(text)).is_some()
}

/// The name of the command in the text. A path of a file is no command.
fn command(text: &str) -> Option<String> {
    let first = words(text).next()?.strip_prefix('/')?.to_lowercase();
    let name = first.split('@').next().unwrap_or_default();
    (!name.contains('/')).then(|| name.to_owned())
}

/// The message that a person answers: its id, its text, the id and the name of its writer, and whether it is from
/// this bot.
struct Reply(Tuple<[Value; 5]>);

impl Reply {
    fn of(call: &Call, event: &str) -> Option<Self> {
        let need = |name: &str| call.need::<Value>(&format!(".{event}.reply_to_{name}"));
        let is_own = is_true(&need("is_own_message")?);
        let items = [
            need("message_id")?,
            need("text")?,
            need("author_id")?,
            need("author_name")?,
            is_own.into(),
        ];
        Some(Self(Tuple { items }))
    }

    /// Only the text comes to the model, so an id alone does not count.
    fn has_text(&self) -> bool {
        is_true(&self.0.items[1])
    }
}

/// The app and the person, or the app and the private chat. It is empty when nobody knows the sender.
fn sender(call: &Call, event: &str) -> Option<Vec<String>> {
    let need = |name: &str| {
        let value = call.need::<Value>(&format!(".{event}.source.{name}"));
        value.filter(is_true)
    };
    let app = need("platform.value").or_else(|| need("platform"));
    let app = app.map_or(Some(String::new()), |app| to_text(&app))?;
    let app = app.to_lowercase();
    if let Some(person) = need("user_id_alt").or_else(|| need("user_id")) {
        return Some(vec![app, to_text(&person)?]);
    }
    let is_private = need("chat_type").is_some_and(|kind| kind == "dm" || kind == "private");
    match need("chat_id").filter(|_| is_private) {
        Some(chat) => Some(vec![app, "dm".to_owned(), to_text(&chat)?]),
        None => Some(Vec::new()),
    }
}

/// The apps where the answer of a webhook goes. `log` is no app.
fn targets(deliver: &Value) -> Option<Vec<String>> {
    let names = match deliver {
        Value::String(name) => vec![name.as_str()],
        other => {
            let names = members(other)?;
            names.iter().map(Value::as_str).collect::<Option<_>>()?
        }
    };
    let mut targets = Vec::new();
    for name in names {
        let name = strip(name).to_lowercase();
        if !name.is_empty() && name != "log" && !targets.contains(&name) {
            targets.push(name);
        }
    }
    Some(targets)
}

/// The first value of a field in this event and in those that it comes from.
async fn first_known(call: &Call, field: &str) -> Done<Value> {
    let mut event = Some(Live::argument(call, "self"));
    while let Some(one) = event {
        let value: Value = one.field(field).await?;
        if !value.is_null() {
            return Ok(value);
        }
        event = one.child(BEFORE).await?;
    }
    Ok(Value::Null)
}

/// Sets a field of this event and of those that it comes from.
async fn mark_all(call: &Call, field: &str, value: impl Serialize) -> Done<()> {
    let mut event = Some(Live::argument(call, "self"));
    while let Some(one) = event {
        one.set(field, &value).await?;
        event = one.child(BEFORE).await?;
    }
    Ok(())
}

/// Another client writes in this turn now. A wrong name of a client changes nothing.
async fn set_client(call: &Call, client: &Value) -> Done<()> {
    let near = Live::argument(call, "self");
    let given = json!([Object::argument("client")]);
    if client.is_null() {
        return Ok(());
    }
    let problem = "gateway.session_client:client_problem";
    if !ask::<Value>(&near, problem, given.clone()).await?.is_null() {
        return Ok(());
    }
    let client: Value = ask(&near, "gateway.session_client:normalized_client", given).await?;
    mark_all(call, "_turn_client", client).await
}

/// The event forgets the text of its voice message. The list of the texts that the chat already saw stays.
async fn forget_speech(event: &Live<'_>) -> Done<()> {
    for name in [
        "_gateway_pending_stt_text",
        "_gateway_pending_stt_transcripts",
    ] {
        if event.function("builtins:hasattr", (event, name)).await? {
            event.call::<Value>("__delattr__", [name]).await?;
        }
    }
    Ok(())
}

/// The key of a message that waits for more text. Two people in one chat do not share a turn.
async fn slot(call: &Call) -> Done<Value> {
    let waiting = Live::argument(call, "pending");
    let key: Value = call.get("key").unwrap_or_default();
    let suffix = "gateway.platforms.event:shared_sender_suffix";
    let sender: String = ask(&waiting, suffix, json!([Object::argument("event")])).await?;
    let own = json!(Tuple {
        items: (&key, &sender)
    });
    if waiting.call("__contains__", [&own]).await? {
        return Ok(own);
    }
    if let Some(held) = waiting.make("get", [&key]).await?
        && ask::<String>(&waiting, suffix, json!([held])).await? != sender
    {
        return Ok(own);
    }
    Ok(key)
}

/// One turn answers two messages. `mine` gets what `other` has.
struct Two<'a> {
    mine: Live<'a>,
    other: Live<'a>,
}

impl<'a> Two<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            mine: Live::argument(call, "self"),
            other: Live::argument(call, "other"),
        }
    }

    async fn both<T: serde::de::DeserializeOwned>(&self, field: &str) -> Done<[T; 2]> {
        Ok([
            self.mine.field(field).await?,
            self.other.field(field).await?,
        ])
    }

    /// A message to the bot wins, then one where nobody knows.
    async fn take_expected(&self) -> Done<()> {
        let [mine, other]: [Value; 2] = self.both("reply_expected").await?;
        if mine != true && other != false {
            self.mine.set("reply_expected", other).await?;
        }
        Ok(())
    }

    /// The text can give an order to Hermes only when both can.
    async fn take_control(&self) -> Done<()> {
        let [mine, other]: [Value; 2] = self.both("allow_gateway_control").await?;
        let both = if is_true(&mine) { other } else { mine };
        self.mine.set("allow_gateway_control", both).await
    }

    async fn take_reply(&self, mine: &Reply, other: Reply) -> Done<()> {
        if mine.has_text() || !other.has_text() {
            return Ok(());
        }
        let fields = [
            "message_id",
            "text",
            "author_id",
            "author_name",
            "is_own_message",
        ];
        for (name, value) in fields.into_iter().zip(other.0.items) {
            self.mine.set(&format!("reply_to_{name}"), value).await?;
        }
        Ok(())
    }

    async fn take_text(&self, mine: &Reply, other: Reply) -> Done<()> {
        let [own, more]: [Value; 2] = self.both("text").await?;
        if is_true(&more) {
            let both = if is_true(&own) {
                let [own, more] = [
                    text(&self.mine, &own).await?,
                    text(&self.mine, &more).await?,
                ];
                format!("{own}\n{more}").into()
            } else {
                more
            };
            self.mine.set("text", both).await?;
        }
        self.take_control().await?;
        self.take_expected().await?;
        self.take_reply(mine, other).await?;
        match self.other.known_field::<Value>("message_id").await? {
            None | Some(Value::Null) => Ok(()),
            Some(id) => {
                self.mine
                    .set("message_id", text(&self.mine, &id).await?)
                    .await
            }
        }
    }

    /// A turn of two people belongs to nobody, so neither of them can approve something alone.
    async fn take_input(&self) -> Done<()> {
        self.take_expected().await?;
        self.take_control().await?;
        let mine: Value = self.mine.call("sender_id", ()).await?;
        if mine != self.other.call::<Value>("sender_id", ()).await? {
            self.mine.set("user_name", "").await?;
            self.mine.set("user_id", "").await?;
        }
        self.take_voice().await
    }

    /// A turn from a voice talk and from a written message answers in both ways.
    async fn take_voice(&self) -> Done<()> {
        let [mine, other]: [Value; 2] = self.both("voice_consult").await?;
        if mine != other {
            self.mine.set("voice_text_mirror", true).await?;
            return self.mine.set("voice_consult", true).await;
        }
        let [mine, other]: [Value; 2] = self.both("voice_text_mirror").await?;
        let either = if is_true(&mine) { mine } else { other };
        self.mine.set("voice_text_mirror", either).await
    }

    /// The files of the other message come after the own ones. Each name stays with its file.
    async fn take_files(&self) -> Done<()> {
        let [mine, other]: [Vec<Value>; 2] = self.both("media_filenames").await?;
        if !mine.is_empty() || !other.is_empty() {
            let mut all = Vec::new();
            for (event, mut names) in [(&self.mine, mine), (&self.other, other)] {
                names.resize(event.call("media_urls.__len__", ()).await?, "".into());
                all.extend(names);
            }
            self.mine.set("media_filenames", all).await?;
        }
        for list in ["media_urls", "media_types"] {
            let more = Object::argument(&format!("other.{list}"));
            let extend = format!("{list}.extend");
            self.mine.call::<Value>(&extend, [more]).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_file_is_safe_to_show() {
        assert_eq!(clean_name("C:\\a\\..\\b\u{202e}c.txt\r\n"), "bc.txt");
        assert_eq!(clean_name("a/.."), "");
        let long = clean_name(&format!("{}.jpeg", "é".repeat(300)));
        assert_eq!(long.chars().count(), LONGEST_NAME);
        assert!(long.ends_with("é.jpeg"));
    }

    #[test]
    fn a_command_can_come_after_files() {
        let text = command_text("  @image:/tmp/a b.png\n@FILE:c\n\n/Moa@Bot ask");
        assert_eq!(command(text).as_deref(), Some("moa"));
        assert_eq!(command("/usr/bin"), None);
        assert_eq!(command_text("see @image:x"), "see @image:x");
    }

    #[test]
    fn the_log_is_no_target_of_a_webhook() {
        let deliver = json!([" Slack", "log", "slack", ""]);
        assert_eq!(targets(&deliver), Some(vec!["slack".to_owned()]));
        assert_eq!(targets(&json!({"a": 1})), None);
    }
}
