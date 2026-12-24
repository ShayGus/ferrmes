//! The settings for one chat app behind the relay, and the topic of a message in Slack.

use serde_json::{Map, Value, json};

use super::{
    FILE, bot,
    chats::{Able, app_of, app_or_first, fields_of, ids_of, name_of},
};
use crate::gateway::{
    apps::kit::is_set,
    commands::step::{Step, except, log_error},
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, macros::plain},
};

const YES: [&str; 4] = ["1", "true", "yes", "on"];
const NO: [&str; 4] = ["0", "false", "no", "off"];

type Known = Map<String, Value>;

pub(in crate::gateway) const RULES: &[Rule] = &[
    bot!("_relay_platform_extra", |bot, platform: String| async {
        settings(bot, &platform).await
    }),
    bot!("_relay_slack_extra", |bot| async {
        settings(bot, "slack").await
    }),
    plain!(
        "gateway.relay.adapter:RelayAdapter._coerce_flag",
        &[],
        |call, raw: Value, default: bool| is_on(Some(&raw), default)
    ),
    bot!("_slack_flag", |bot, knob: String, default: bool| async {
        flag(bot, &knob, default).await
    }),
    bot!("_effective_reply_in_thread", |bot| async {
        flag(bot, "reply_in_thread", true).await
    }),
    bot!("_dm_top_level_threads_as_sessions", |bot| async {
        flag(bot, "dm_top_level_threads_as_sessions", true).await
    }),
    bot!(
        "_slack_unfurl_hints",
        |bot, platform: Option<String>| async {
            let hints = hints(bot, &platform.unwrap_or_default()).await?;
            Ok((!hints.is_empty()).then_some(hints))
        }
    ),
    bot!(
        "_stamp_slack_unfurl",
        |bot, platform: Option<String>| async {
            let hints = hints(bot, &platform.unwrap_or_default()).await?;
            if !hints.is_empty() {
                bot.given("metadata")
                    .call::<Value>("update", [hints])
                    .await?;
            }
            Ok(())
        }
    ),
    bot!("_stamp_slack_session_thread", |bot| async {
        let marked = mark_session(bot, &bot.given("event")).await;
        if let Err(error) = except(marked)? {
            log_error(
                bot,
                FILE,
                "debug",
                "slack session-thread stamp failed",
                &error,
            )
            .await?;
        }
        Ok(())
    }),
    bot!("_format_hints", |bot, platform: Option<String>| async {
        let Some(able) = bot.given_or_none("descriptor") else {
            return Ok(None);
        };
        let can = able
            .known_field::<Value>("supports_block_formatting")
            .await?;
        if !can.is_some_and(|can| is_true(&can)) {
            return Ok(None);
        }
        let hints = blocks(bot, &platform.unwrap_or_default()).await?;
        Ok((!hints.is_empty()).then_some(hints))
    }),
    bot!(
        "_stamp_format_hints",
        |bot, platform: Option<String>, metadata: Option<Known>| async {
            let app = platform.unwrap_or_default();
            let able = match bot.given_or_none("descriptor") {
                Some(able) => {
                    able.known_field::<Value>("supports_block_formatting")
                        .await?
                }
                None => None,
            };
            let can = able.is_some_and(|can| is_true(&can));
            with_blocks(bot, can, &app, metadata).await
        }
    ),
    bot!(
        "_with_format_hints_for_chat",
        |bot, chat_id: Value, metadata: Option<Known>| async {
            formatted(bot, &str_of(&chat_id), metadata).await
        }
    ),
    bot!(
        "_with_format_hints_for_platform",
        |bot, platform_value: Value, metadata: Option<Known>| async {
            formatted_for(bot, &str_of(&platform_value), metadata).await
        }
    ),
    bot!(
        "_resolve_reply_to_for_send",
        |bot, chat_id: Value, reply_to: Value, metadata: Option<Known>| async {
            let known = metadata.unwrap_or_default();
            Ok(anchor(bot, &str_of(&chat_id), &reply_to, &known).await?.0)
        }
    ),
    bot!(
        "_apply_slack_thread_anchor",
        |bot, chat_id: Value, reply_to: Value, metadata: Known, mirror_key: String| async {
            let mut known = metadata.clone();
            let chat = str_of(&chat_id);
            let found = hang(bot, &chat, reply_to, &mut known, &mirror_key).await?;
            tell_changes(bot, &metadata, &known).await?;
            Ok(found.0)
        }
    ),
    bot!(
        "_prepare_slack_egress",
        |bot, chat_id: Value, reply_to: Value, metadata: Known| async {
            let mut known = metadata.clone();
            let found = prepare(bot, &str_of(&chat_id), reply_to, &mut known).await?;
            tell_changes(bot, &metadata, &known).await?;
            Ok(found)
        }
    ),
    bot!(
        "_with_status_thread_anchor",
        |bot, chat_id: Value, metadata: Option<Known>, anchor: Value| async {
            let known = metadata.unwrap_or_default();
            with_status(bot, &str_of(&chat_id), known, anchor).await
        }
    ),
    bot!(
        "status_metadata_for_turn",
        |bot, chat_id: Value, anchor: Value, metadata: Option<Known>| async {
            let known = metadata.unwrap_or_default();
            with_status(bot, &str_of(&chat_id), known, anchor).await
        }
    ),
];

pub(super) fn is_slack(app: &str) -> bool {
    app.eq_ignore_ascii_case("slack")
}

/// A setting with yes or no. A text such as `"false"` means no.
fn is_on(raw: Option<&Value>, usual: bool) -> bool {
    match raw {
        None | Some(Value::Null) => usual,
        Some(Value::Bool(is_on)) => *is_on,
        Some(raw) => YES.contains(&strip(&str_of(raw)).to_lowercase().as_str()),
    }
}

/// The settings of the relay for one chat app, or those for all of them in an old file.
async fn settings(bot: &Live<'_>, app: &str) -> Step<Known> {
    let all: Option<Option<Known>> = bot.known_field("config.extra").await?;
    let all = all.flatten().unwrap_or_default();
    Ok(match all.get(app) {
        Some(Value::Object(own)) => own.clone(),
        _ => all,
    })
}

async fn flag(bot: &Live<'_>, name: &str, usual: bool) -> Step<bool> {
    let settings = except(settings(bot, "slack").await)?;
    Ok(settings.map_or(usual, |settings| is_on(settings.get(name), usual)))
}

/// Which previews of links the person wants or does not want in Slack. It is empty for another chat app.
pub(super) async fn hints(bot: &Live<'_>, app: &str) -> Step<Known> {
    let mut hints = Known::new();
    if !is_slack(app) {
        return Ok(hints);
    }
    let settings = settings(bot, "slack").await?;
    for name in ["unfurl_links", "unfurl_media"] {
        let hint = match settings.get(name) {
            Some(Value::Bool(hint)) => *hint,
            Some(Value::String(word)) => {
                let word = strip(word).to_lowercase();
                if !YES.contains(&word.as_str()) && !NO.contains(&word.as_str()) {
                    continue;
                }
                YES.contains(&word.as_str())
            }
            _ => continue,
        };
        hints.insert(name.to_owned(), json!(hint));
    }
    Ok(hints)
}

/// Which blocks the person wants, for example tables.
async fn blocks(bot: &Live<'_>, app: &str) -> Step<Known> {
    let settings = except(settings(bot, &app.to_lowercase()).await)?.unwrap_or_default();
    let names = ["rich_blocks", "markdown_blocks"];
    let names = names
        .into_iter()
        .filter(|name| is_on(settings.get(*name), false));
    Ok(names.map(|name| (name.to_owned(), json!(true))).collect())
}

async fn with_blocks(
    bot: &Live<'_>,
    can: bool,
    app: &str,
    known: Option<Known>,
) -> Step<Option<Known>> {
    if !can {
        return Ok(known);
    }
    let hints = blocks(bot, app).await?;
    if hints.is_empty() {
        return Ok(known);
    }
    let mut known = known.unwrap_or_default();
    known.entry("format_hints").or_insert_with(|| json!(hints));
    Ok(Some(known))
}

/// Adds the blocks for the chat app of this chat.
pub(super) async fn formatted(
    bot: &Live<'_>,
    chat: &str,
    known: Option<Known>,
) -> Step<Option<Known>> {
    let app = app_of(bot, chat).await?;
    let able = match &app {
        Some(app) => Able::of_app(bot, app).await?,
        None => None,
    };
    let first = Able::first(bot).await?;
    let app = app.unwrap_or_else(|| first.text("platform"));
    let can = able.unwrap_or(first).is("supports_block_formatting");
    with_blocks(bot, can, &app, known).await
}

/// Adds the blocks for this chat app.
pub(super) async fn formatted_for(
    bot: &Live<'_>,
    app: &str,
    known: Option<Known>,
) -> Step<Option<Known>> {
    let able = match Able::of_app(bot, app).await? {
        Some(able) => Some(able),
        // What the first chat app can do says nothing about another one.
        None => Some(Able::first(bot).await?).filter(|first| first.text("platform") == app),
    };
    let can = able.is_some_and(|able| able.is("supports_block_formatting"));
    with_blocks(bot, can, app, known).await
}

/// The message under which an answer goes, and whether the chat is in Slack. An answer in a private chat of Slack
/// opens a topic below the message of the person, and a setting can switch this off.
async fn anchor(
    bot: &Live<'_>,
    chat: &str,
    reply_to: &Value,
    known: &Known,
) -> Step<(Value, bool)> {
    if reply_to.is_null() {
        return Ok((Value::Null, false));
    }
    let is_in_slack = app_of(bot, chat).await?.is_some_and(|app| app == "slack");
    let keeps = !is_in_slack
        || has_topic(known)
        || !is_private(bot, chat).await?
        || flag(bot, "reply_in_thread", true).await?;
    let reply_to = if keeps { reply_to.clone() } else { Value::Null };
    Ok((reply_to, is_in_slack))
}

fn has_topic(known: &Known) -> bool {
    is_set(known, "thread_id") || is_set(known, "thread_ts")
}

async fn is_private(bot: &Live<'_>, chat: &str) -> Step<bool> {
    let kind: Value = bot.call("_chat_type_by_chat.get", [chat]).await?;
    Ok(kind == "dm")
}

/// The same, and the other data of the message say it too. The connector reads the topic only there.
async fn hang(
    bot: &Live<'_>,
    chat: &str,
    reply_to: Value,
    known: &mut Known,
    mirror: &str,
) -> Step<(Value, bool)> {
    let (found, is_in_slack) = anchor(bot, chat, &reply_to, known).await?;
    if found.is_null() && !reply_to.is_null() {
        known.shift_remove(mirror);
    }
    if !found.is_null() && is_in_slack && !has_topic(known) {
        known.insert("thread_id".to_owned(), json!(str_of(&found)));
    }
    Ok((found, is_in_slack))
}

/// Makes the data of a message ready for Slack. The result is the message under which it goes.
pub(super) async fn prepare(
    bot: &Live<'_>,
    chat: &str,
    reply_to: Value,
    known: &mut Known,
) -> Step<Value> {
    let (found, _) = hang(bot, chat, reply_to, known, "reply_to_message_id").await?;
    let app = app_or_first(bot, chat).await?;
    known.extend(hints(bot, &app).await?);
    Ok(found)
}

/// The dictionary of the caller gets the changes.
async fn tell_changes(bot: &Live<'_>, old: &Known, new: &Known) -> Step<()> {
    let owner = bot.given("metadata");
    for name in old.keys().filter(|name| !new.contains_key(*name)) {
        owner.call::<Value>("pop", [name]).await?;
    }
    let new = new
        .iter()
        .filter(|(name, value)| old.get(*name) != Some(value));
    let new: Vec<_> = new.collect();
    for (name, value) in new {
        owner.put("", name, value).await?;
    }
    Ok(())
}

/// The place of the line "is typing" in Slack. It belongs to a topic, and a private chat without one uses the message
/// of the person.
pub(super) async fn with_status(
    bot: &Live<'_>,
    chat: &str,
    mut known: Known,
    message: Value,
) -> Step<Known> {
    if !has_topic(&known)
        && app_of(bot, chat).await?.is_some_and(|app| app == "slack")
        && is_private(bot, chat).await?
    {
        let message = if is_true(&message) {
            message
        } else {
            bot.call("_last_inbound_ts_by_chat.get", [chat]).await?
        };
        if is_true(&message) {
            known.insert("thread_id".to_owned(), json!(str_of(&message)));
        }
    }
    Ok(known)
}

/// In Slack, each new message in a private chat opens its own conversation, as with the bot of Hermes itself.
async fn mark_session(bot: &Live<'_>, event: &Live<'_>) -> Step<()> {
    let Some(source) = event.child("source").await? else {
        return Ok(());
    };
    let known = fields_of(&source, &["platform", "thread_id"]).await?;
    let [app, topic] = known.as_slice() else {
        return Ok(());
    };
    if name_of(app) != "slack" || is_true(topic) {
        return Ok(());
    }
    let (message, _) = ids_of(event).await?;
    if is_true(&message)
        && flag(bot, "reply_in_thread", true).await?
        && flag(bot, "dm_top_level_threads_as_sessions", true).await?
    {
        source.set("thread_id", str_of(&message)).await?;
    }
    Ok(())
}
