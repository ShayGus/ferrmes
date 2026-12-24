//! Which messages of WhatsApp the bot answers: from whom, in which groups, and whether a message in a group means it.

use std::{collections::BTreeSet, sync::LazyLock};

use serde_json::{Map, Value, json};

use crate::gateway::{
    access::{
        ask::{is_a, things},
        whatsapp::{FOLDERS, HOME, LAUNCH_HOME, Names, normalize},
    },
    apps::kit::{is_set, text_of},
    commands::step::Step,
    delivery::python_text::lines,
    pattern::{Pattern, escape},
    python::{NoValue, class_name, parse, quoted, str_of, strip},
    rules::{
        Answer, Call, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{AnyText, Dict, HermesPath, Object, Set, Tuple, is_true, members, to_text},
    },
};

/// A function of the class for both ways to WhatsApp.
macro_rules! shared {
    ($name:literal, $needs:expr, |$bot:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        flow!(
            concat!("gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin.", $name),
            $needs,
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

/// The same for a function that needs nothing from Python while it works.
macro_rules! plain_shared {
    ($name:literal, $($rest:tt)+) => {
        plain!(concat!("gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin.", $name), $($rest)+)
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    shared!("_effective_reply_prefix", &[], |bot| first_words(bot)),
    shared!("_outgoing_chunk_limit", &[], |bot| async {
        let first: String = bot.call("_effective_reply_prefix", ()).await?;
        let most: i64 = bot.field("MAX_MESSAGE_LENGTH").await?;
        let size = i64::try_from(first.chars().count()).unwrap_or(i64::MAX);
        Ok((most - size).max(LEAST_SIZE))
    }),
    shared!("_whatsapp_require_mention", &[], |bot| async {
        let mut value: Value = bot.call("config.extra.get", ["require_mention"]).await?;
        if value.is_null() {
            let read = bot.other(READ);
            let normal = json!({"default": "false"});
            value = read
                .call_named("", ["WHATSAPP_REQUIRE_MENTION"], normal)
                .await?;
        }
        Ok(match value.as_str() {
            Some(text) => is_yes(text),
            None => is_true(&value),
        })
    }),
    shared!("_whatsapp_free_response_chats", &[], |bot| async {
        let read = bot.other("gateway.platforms.whatsapp_common:_extra_or_wsecret");
        let extra = bot.part("config.extra").await?;
        let names = (extra, "free_response_chats", "WHATSAPP_FREE_RESPONSE_CHATS");
        let raw: Value = read.call("", names).await?;
        Ok(set(ids(&raw).ok_or_else(for_python)?))
    }),
    plain!(
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._coerce_allow_list",
        &[],
        |call, raw: Value| set(ids(&raw)?)
    ),
    flow!(
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._select_allowlist",
        |call, extra: Dict, config_keys: Value, env_keys: Value| async {
            let read = Live::argument(call, "read_env");
            let items = chosen(&read, &extra.0, &config_keys, &env_keys).await?;
            Ok(Tuple { items })
        }
    ),
    shared!(
        "_select_dm_allowlist",
        &[],
        |bot, extra: Dict, env_keys: Value| async {
            let keys = json!(["allow_from", "allowFrom"]);
            let read = bot.given("read_env");
            let (source, raw) = chosen(&read, &extra.0, &keys, &env_keys).await?;
            bot.set("_dm_allowlist_source", source).await?;
            Ok(raw)
        }
    ),
    shared!("_live_dm_allow_from", &[], |bot| async {
        let source: Option<Value> = bot.known_field("_dm_allowlist_source").await?;
        let source = source.unwrap_or_default();
        let Some(source) = source.as_str().filter(|source| *source != "config") else {
            let own = bot.child("_allow_from").await?;
            let own = own.map_or_else(|| json!([]), |own| json!([own]));
            return Ok(json!(bot.made_by("builtins:set", own).await?));
        };
        // The profile can lose a person at any time, so this reads the variable again.
        let now: Value = bot.function(READ, [source]).await?;
        Ok(json!(set(ids(&now).ok_or_else(for_python)?)))
    }),
    plain_shared!("_normalize_whatsapp_id", &[], |call, value: AnyText| {
        bare_id(&value.0)
    }),
    plain_shared!("_is_broadcast_chat", &[], |call, chat_id: AnyText| {
        is_broadcast(&chat_id.0)
    }),
    flow!(
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._register_lid_mapping_dir",
        |call, profile_home: Value, session_dir: Value| async {
            let note = "gateway.whatsapp_identity:register_bridge_session_dir";
            let note = Live::name(call, note);
            note.call::<()>("", (profile_home, session_dir)).await
        }
    ),
    Rule::plain(
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._matches_whatsapp_allowlist",
        &[FOLDERS, HOME, LAUNCH_HOME],
        |call| {
            let person: String = call.get("candidate")?;
            let list: Value = call.get("allow_from")?;
            Answer::of(&is_listed(call, &person, &list, call.get("bridge_home")?)?)
        },
    )
    .alone(),
    Rule::plain(
        "gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin._entry_matches",
        &[FOLDERS, HOME, LAUNCH_HOME, "_profile_home"],
        |call| {
            let person: String = call.get("target")?;
            let list: Value = call.get("entries")?;
            let home: Option<HermesPath> = match call.need::<Value>("_profile_home") {
                Some(Value::Null) | None => None,
                Some(_) => Some(call.need("_profile_home")?),
            };
            Answer::of(&is_listed(call, &person, &list, home)?)
        },
    )
    .alone(),
    shared!("_compile_mention_patterns", &[], |bot| patterns(bot)),
    plain_shared!("_bot_ids_from_message", &[], |call, data: Dict| set(
        own_ids(&data.0)
    )),
    plain_shared!("_message_is_reply_to_bot", &[], |call, data: Dict| {
        is_answer_to_bot(&data.0)
    }),
    plain_shared!("_message_mentions_bot", &[], |call, data: Dict| names_bot(
        &data.0
    )),
    shared!(
        "_message_matches_mention_patterns",
        &[],
        |bot, data: Dict| calls_bot(bot, &data.0)
    ),
    plain_shared!(
        "_clean_bot_mention_text",
        &[],
        |call, text: Option<String>, data: Dict| { text.map(|text| without_bot(&text, &data.0)) }
    ),
    shared!(
        "_should_process_message",
        &[],
        |bot, data: Dict, spoken_mention: Value| is_for_bot(bot, &data.0, &spoken_mention)
    ),
];

const READ: &str = "gateway.platforms.whatsapp_common:_get_wsecret";
/// The room for one message is never smaller, or else the numbers of the parts would not fit.
const LEAST_SIZE: i64 = 1024;
/// `re.IGNORECASE`.
const ANY_CASE: u8 = 2;

fn is_yes(text: &str) -> bool {
    ["true", "1", "yes", "on"].contains(&text.to_lowercase().as_str())
}

fn set(items: impl IntoIterator<Item = String>) -> Set<String> {
    Set {
        items: items.into_iter().collect(),
        is_frozen: false,
    }
}

/// The words before each answer, when the owner writes to the own number and so both sides look the same.
async fn first_words(bot: &Live<'_>) -> Step<String> {
    let read = bot.other(READ);
    let normal = json!({"default": "self-chat"});
    let mode: Value = read.call_named("", ["WHATSAPP_MODE"], normal).await?;
    if is_true(&mode) && mode != "self-chat" {
        return Ok(String::new());
    }
    let mut words: Option<String> = bot.field("_reply_prefix").await?;
    if words.is_none() {
        words = read.call("", ["WHATSAPP_REPLY_PREFIX"]).await?;
    }
    match words {
        Some(words) => Ok(words.replace("\\n", "\n")),
        None => bot.field("DEFAULT_REPLY_PREFIX").await,
    }
}

/// The ids in a list of the settings: a list, the text of a list, or words with commas. `None` means that only Python
/// can read it.
fn ids(raw: &Value) -> Option<BTreeSet<String>> {
    let read;
    let mut raw = raw;
    if let Some(text) = raw.as_str().filter(|text| strip(text).starts_with('[')) {
        match parse(text) {
            Ok(list @ Value::Array(_)) => {
                read = list;
                raw = &read;
            }
            Ok(_) | Err(NoValue::Broken) => {}
            Err(NoValue::OnlyPython) => return None,
        }
    }
    let parts: Vec<String> = match raw {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().map(to_text).collect::<Option<_>>()?,
        other => to_text(other)?.split(',').map(str::to_owned).collect(),
    };
    let parts = parts.iter().map(|part| strip(part));
    Some(
        parts
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// The list of people that counts, and where it is from. A list in the settings wins, also an empty one.
async fn chosen(
    read: &Live<'_>,
    extra: &Map<String, Value>,
    keys: &Value,
    variables: &Value,
) -> Step<(Value, Value)> {
    let names = |list: &Value| {
        let names = members(list).cloned().unwrap_or_default();
        names.iter().map(str_of).collect::<Vec<_>>()
    };
    if let Some(raw) = names(keys).iter().find_map(|key| extra.get(key)) {
        return Ok(("config".into(), raw.clone()));
    }
    for name in names(variables) {
        let raw: Value = read.call("", [&name]).await?;
        if is_true(&raw) {
            return Ok((name.into(), raw));
        }
    }
    Ok((Value::Null, Value::Null))
}

static DEVICE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r":\d+(?=@)", ""));

/// The id without the number of the device: `6012@lid` for `6012:4@lid`.
pub(super) fn bare_id(id: &str) -> String {
    DEVICE.remove(strip(id))
}

/// Whether the chat is a story or a channel. The bot never answers there.
fn is_broadcast(chat: &str) -> bool {
    let chat = strip(chat).to_lowercase();
    ["@broadcast", "@newsletter"]
        .iter()
        .any(|end| chat.ends_with(end))
}

/// Whether the list has the person, under the phone number or under the number that hides it. The files of the bridge
/// that got the message say which numbers belong together.
fn is_listed(call: &Call, person: &str, list: &Value, home: Option<HermesPath>) -> Option<bool> {
    if !is_true(list) {
        return Some(false);
    }
    let entries: Vec<&str> = members(list)?
        .iter()
        .map(Value::as_str)
        .collect::<Option<_>>()?;
    if entries.contains(&person) {
        return Some(true);
    }
    let names = Names::of(call, home)?;
    let all = names.all(person);
    if all.is_empty() {
        return Some(false);
    }
    Some(entries.iter().any(|entry| {
        *entry == "*" || all.contains(&normalize(entry)) || !names.all(entry).is_disjoint(&all)
    }))
}

/// The patterns of the owner that call the bot, ready for the search. A broken one only gives a line in the log.
async fn patterns<'a>(bot: &Live<'a>) -> Step<Vec<Live<'a>>> {
    let mut given: Value = bot.call("config.extra.get", ["mention_patterns"]).await?;
    if given.is_null() {
        let normal = json!({"default": ""});
        let read = bot.other(READ);
        let raw: Value = read
            .call_named("", ["WHATSAPP_MENTION_PATTERNS"], normal)
            .await?;
        given = written(strip(&text_of(Some(&raw))))?;
    }
    let given = match given {
        Value::Null => return Ok(Vec::new()),
        Value::String(one) => vec![one.into()],
        Value::Array(list) => list,
        other => {
            let name: String = bot.field("name").await?;
            let class = class_name(&other);
            tracing::warn!(
                "[{name}] whatsapp mention_patterns must be a list or string; got {class}"
            );
            return Ok(Vec::new());
        }
    };
    let compile = bot.other("re:compile");
    let mut ready = Vec::new();
    for pattern in given.iter().filter_map(Value::as_str) {
        if strip(pattern).is_empty() {
            continue;
        }
        match compile.make("", (pattern, ANY_CASE)).await {
            Err(error) if is_a(bot, &error, &["re:error"]).await? => {
                let name: String = bot.field("name").await?;
                let (pattern, error) = (quoted(pattern), error.text());
                tracing::warn!("[{name}] Invalid WhatsApp mention pattern {pattern}: {error}");
            }
            pattern => ready.extend(pattern?),
        }
    }
    if !ready.is_empty() {
        let name: String = bot.field("name").await?;
        tracing::info!(
            "[{name}] Loaded {} WhatsApp mention pattern(s)",
            ready.len()
        );
    }
    Ok(ready)
}

/// The patterns in a variable: JSON, one in each line, or words with commas.
fn written(raw: &str) -> Step<Value> {
    if raw.is_empty() {
        return Ok(Value::Null);
    }
    match parse(raw) {
        Ok(value) => Ok(value),
        Err(NoValue::OnlyPython) => Err(for_python()),
        Err(NoValue::Broken) => {
            // A text with a letter always has one line, so the commas are only a part of a pattern.
            let lines = lines(raw).into_iter().map(strip);
            Ok(json!(
                lines.filter(|line| !line.is_empty()).collect::<Vec<_>>()
            ))
        }
    }
}

/// The ids in a list of the message, without the numbers of the devices.
fn ids_in(data: &Map<String, Value>, key: &str) -> BTreeSet<String> {
    let all = data.get(key).and_then(members).into_iter().flatten();
    let all = all.map(|id| bare_id(&text_of(Some(id))));
    all.filter(|id| !id.is_empty()).collect()
}

fn own_ids(data: &Map<String, Value>) -> BTreeSet<String> {
    ids_in(data, "botIds")
}

/// Whether the message quotes one of the bot.
pub(super) fn is_answer_to_bot(data: &Map<String, Value>) -> bool {
    let quoted = bare_id(&text_of(data.get("quotedParticipant")));
    !quoted.is_empty() && own_ids(data).contains(&quoted)
}

/// Whether the message names the bot, with `@` or by its number.
fn names_bot(data: &Map<String, Value>) -> bool {
    let own = own_ids(data);
    if own.is_empty() {
        return false;
    }
    let text = text_of(data.get("body")).to_lowercase();
    !own.is_disjoint(&ids_in(data, "mentionedIds"))
        || own.iter().any(|id| {
            let number = number_of(id).to_lowercase();
            !number.is_empty() && text.contains(&number)
        })
}

fn number_of(id: &str) -> &str {
    id.split('@').next().unwrap_or_default()
}

/// Whether one of the patterns of the owner fits the text.
async fn calls_bot(bot: &Live<'_>, data: &Map<String, Value>) -> Step<bool> {
    let Some(patterns) = bot.child("_mention_patterns").await? else {
        return Ok(false);
    };
    let text = text_of(data.get("body"));
    for pattern in things(bot, json!(patterns)).await? {
        if pattern.make("search", [&text]).await?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The text without the name of the bot. A text that is only the name stays.
pub(super) fn without_bot(text: &str, data: &Map<String, Value>) -> String {
    let mut clean = text.to_owned();
    for id in own_ids(data) {
        let number = number_of(&id);
        if !number.is_empty() {
            let name = format!(r"@{}\b[,:\-]*\s*", escape(number));
            clean = Pattern::built(name, "").remove(&clean);
        }
    }
    let clean = strip(&clean);
    if clean.is_empty() { text } else { clean }.to_owned()
}

/// Whether the bot answers the message. `is_spoken` says that a voice message called the bot by its name.
async fn is_for_bot(bot: &Live<'_>, data: &Map<String, Value>, is_spoken: &Value) -> Step<Value> {
    let chat = text_of(data.get("chatId"));
    if is_broadcast(&chat) {
        return Ok(false.into());
    }
    if !is_set(data, "isGroup") {
        let sender = data.get("senderId").filter(|sender| is_true(sender));
        let sender = text_of(sender.or_else(|| data.get("from")));
        return bot.call("_is_dm_intake_allowed", [sender]).await;
    }
    if !is_true(&bot.call("_is_group_allowed", [&chat]).await?) {
        return Ok(false.into());
    }
    let free: Value = bot.call("_whatsapp_free_response_chats", ()).await?;
    if members(&free).is_some_and(|free| free.contains(&json!(chat)))
        || !is_true(&bot.call("_whatsapp_require_mention", ()).await?)
    {
        return Ok(true.into());
    }
    if strip(&text_of(data.get("body"))).starts_with('/')
        || is_answer_to_bot(data)
        || names_bot(data)
    {
        return Ok(true.into());
    }
    if is_true(is_spoken) {
        return Ok(is_spoken.clone());
    }
    let data = Object::argument("data");
    bot.call("_message_matches_mention_patterns", [data]).await
}
