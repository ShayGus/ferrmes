//! What the owner of the bot chose for Slack: who may write, and when the bot answers without its name.

use serde_json::{Map, Value, json};

use super::HERE;
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        loose::{dict, text, to_text},
        step::{Step, except, is_a},
    },
    pattern::{Pattern, group},
    python::{first_letters, is_space, repr, strip},
    rules::{
        Rule,
        live::Live,
        values::{Set, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._extra_flag",
        |call| {
            let (key, default): (String, bool) = (call.get("key")?, call.get("default")?);
            flag(&Live::argument(&call, "self"), &key, default).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._extra_or_env_flag",
        |call| {
            let (key, variable): (String, String) = (call.get("key")?, call.get("env_var")?);
            let strips: bool = call.get("strip")?;
            let value = own_or(&Live::argument(&call, "self"), &key, &variable, "false").await;
            value.map(|value| match &value {
                Value::String(text) => {
                    let text = if strips { strip(text) } else { text };
                    YES.contains(&text.to_lowercase().as_str())
                }
                value => is_true(value),
            })
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._extra_or_env_channel_set",
        |call| {
            let (key, variable): (String, String) = (call.get("key")?, call.get("env_var")?);
            let is_loose: bool = call.get("coerce_scalar")?;
            let value = own_or(&Live::argument(&call, "self"), &key, &variable, "").await;
            value.map(|value| set(channels(&value, is_loose)))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_allow_bots",
        |call| { bots(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_api_human_users",
        |call| { people_with_programs(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._event_declares_bot_sender",
        |call| {
            let event: Value = call.get("event")?;
            says_bot(&Live::argument(&call, "self"), dict(&event)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_require_mention",
        |call| {
            let me = Live::argument(&call, "self");
            let value = own_first(&me, "require_mention", "SLACK_REQUIRE_MENTION", "true").await;
            value.map(|value| match &value {
                Value::String(text) => {
                    !["false", "0", "no", "off"].contains(&text.to_lowercase().as_str())
                }
                value => is_true(value),
            })
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._reactions_enabled",
        |call| {
            let me = Live::argument(&call, "self");
            let read = me.other(&format!("{HERE}_extra_or_secret"));
            let value: Step<Value> = read
                .call(
                    "",
                    (
                        me.given("self.config.extra"),
                        "reactions",
                        "SLACK_REACTIONS",
                        "true",
                    ),
                )
                .await;
            value.map(|value| {
                !["false", "0", "no"].contains(&to_text(&value).to_lowercase().as_str())
            })
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_reaction_triggers",
        |call| { reaction_words(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_reaction_trigger_target",
        |call| {
            let me = Live::argument(&call, "self");
            let value = own_first(
                &me,
                "reaction_trigger_target",
                "SLACK_REACTION_TRIGGER_TARGET",
                "",
            )
            .await;
            value.map(|value| {
                let value = if is_true(&value) {
                    to_text(&value)
                } else {
                    String::new()
                };
                let (channel, thread) =
                    strip(&value).split_once(':').unwrap_or((strip(&value), ""));
                json!({"$tuple": [strip(channel), strip(thread)]})
            })
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_mention_patterns",
        |call| { words_for_the_bot(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_message_matches_mention_patterns",
        |call| {
            let text: Option<String> = call.get("text")?;
            calls_the_bot(&Live::argument(&call, "self"), &text.unwrap_or_default()).await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_message_addressed_to_other_user",
        &[],
        |call| {
            let (text, own): (Option<String>, Set<String>) =
                (call.get("text")?, call.get("self_uids")?);
            Some(is_to_another(&text.unwrap_or_default(), &own.items).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_message_mentions_self",
        &[],
        |call| {
            let (text, own): (Option<String>, Set<String>) =
                (call.get("text")?, call.get("self_uids")?);
            Some(names_the_bot(&text.unwrap_or_default(), &own.items).into())
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_is_free_channel",
        |call| {
            is_free(
                &Live::argument(&call, "self"),
                &call.get::<String>("channel_id")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_reply_expected",
        |call| {
            let (text, bot): (Option<String>, Option<String>) =
                (call.get("routing_text")?, call.get("bot_uid")?);
            let place = Place {
                channel: call.get("channel_id")?,
                is_addressed: call.get("addressed")?,
                is_new: call.get("opens_own_session")?,
                is_in_a_thread: call.get("channel_thread_followup")?,
            };
            waits_for_an_answer(
                &Live::argument(&call, "self"),
                &text.unwrap_or_default(),
                bot,
                &place,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._is_ignored_channel",
        |call| {
            let channel: Value = call.get("channel_id")?;
            is_ignored(&Live::argument(&call, "self"), &channel).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slash_channel_gated",
        |call| {
            let channel: Value = call.get("channel_id")?;
            is_closed(&Live::argument(&call, "self"), &channel).await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._cron_continuable_surface",
        &[".self.config.extra"],
        |call| Some(place_of_jobs(&call.need(".self.config.extra")?).into()),
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._warn_if_inchannel_without_flat_reply",
        |call| {
            warn_about_jobs(
                &Live::argument(&call, "self"),
                &call.get::<String>("team_name")?,
            )
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._assistant_thread_title_enabled",
        &[".self.config.extra"],
        |call| {
            let extra: Map<String, Value> = call.need(".self.config.extra")?;
            Some(
                match extra.get("assistant_thread_titles") {
                    Some(Value::String(text)) => {
                        !["0", "false", "no", "off"].contains(&strip(text).to_lowercase().as_str())
                    }
                    value => value.is_none_or(is_true),
                }
                .into(),
            )
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._assistant_suggested_prompts",
        &[".self.config.extra"],
        |call| {
            let (title, prompts) = suggestions(&call.need(".self.config.extra")?);
            Some(json!({"$tuple": [title, prompts]}).into())
        },
    ),
];

const YES: [&str; 4] = ["true", "1", "yes", "on"];

/// The value for this profile: a variable, then the settings of Slack, then `default`.
async fn own_or(me: &Live<'_>, key: &str, variable: &str, default: &str) -> Step<Value> {
    let args = (me.given("self.config.extra"), key, variable, default);
    let read = me.other(&format!("{HERE}_extra_or_secret"));
    read.call_named("", args, json!({"blank_is_unset": false}))
        .await
}

/// The same with the settings of Slack first.
async fn own_first(
    me: &Live<'_>,
    key: &str,
    variable: &str,
    default: impl Into<Value>,
) -> Step<Value> {
    let value: Value = me.call("config.extra.get", [key]).await?;
    if !value.is_null() {
        return Ok(value);
    }
    me.function(
        &format!("{HERE}_get_scoped_secret"),
        (variable, default.into()),
    )
    .await
}

/// Whether a yes or no in the settings of Slack is a yes.
pub(super) async fn flag(me: &Live<'_>, key: &str, default: bool) -> Step<bool> {
    let value: Value = me.call("config.extra.get", [key]).await?;
    Ok(if value.is_null() {
        default
    } else {
        YES.contains(&strip(&to_text(&value)).to_lowercase().as_str())
    })
}

fn set(items: Vec<String>) -> Value {
    json!(Set {
        items,
        is_frozen: false
    })
}

fn not_empty<'a>(parts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for part in parts.into_iter().map(strip) {
        if !part.is_empty() && !found.iter().any(|known| known == part) {
            found.push(part.to_owned());
        }
    }
    found
}

/// The channels in a setting: a list, or a text with commas. A channel can be a number too.
fn channels(value: &Value, is_loose: bool) -> Vec<String> {
    match value {
        Value::Array(parts) => {
            let parts: Vec<_> = parts.iter().map(to_text).collect();
            not_empty(parts.iter().map(String::as_str))
        }
        Value::String(text) => not_empty(text.split(',')),
        Value::Null => Vec::new(),
        value if is_loose => not_empty(to_text(value).split(',')),
        _ => Vec::new(),
    }
}

/// Which messages of other bots count: `none`, `mentions` or `all`.
async fn bots(me: &Live<'_>) -> Step<&'static str> {
    let read = me.other(&format!("{HERE}_extra_or_secret"));
    let value: Value = read
        .call(
            "",
            (
                me.given("self.config.extra"),
                "allow_bots",
                "SLACK_ALLOW_BOTS",
                "none",
            ),
        )
        .await?;
    let word = to_text(&value).to_lowercase();
    let known = ["none", "mentions", "all"]
        .into_iter()
        .find(|known| *known == strip(&word));
    Ok(known.unwrap_or_else(|| {
        tracing::warn!(
            "[Slack] Unknown allow_bots={}; treating as 'none'",
            repr(&value)
        );
        "none"
    }))
}

/// The people whose own programs write for them. Slack marks such a message like one of a bot.
async fn people_with_programs(me: &Live<'_>) -> Step<Value> {
    if let Some(known) = me.child("_api_human_users_cache").await? {
        return Ok(json!(known));
    }
    let value = own_first(me, "api_human_users", "SLACK_API_HUMAN_USERS", "").await?;
    let parts: Vec<_> = match members(&value) {
        Some(parts) => parts.iter().map(to_text).collect(),
        None => to_text(&value).split(',').map(str::to_owned).collect(),
    };
    let people = Set {
        items: not_empty(parts.iter().map(String::as_str)),
        is_frozen: true,
    };
    me.set("_api_human_users_cache", &people).await?;
    Ok(json!(people))
}

/// Whether an event itself says that a bot wrote it.
pub(super) async fn says_bot(me: &Live<'_>, event: &Map<String, Value>) -> Step<bool> {
    let has = |name: &str| event.get(name).is_some_and(is_true);
    let is_a_bot = |profile: &Value| dict(profile)?.get("is_bot").map(is_true);
    if has("bot_id")
        || has("bot_profile")
        || event
            .get("subtype")
            .is_some_and(|kind| kind == "bot_message")
        || event
            .get("user_profile")
            .and_then(is_a_bot)
            .unwrap_or(false)
    {
        return Ok(true);
    }
    if !has("app_id") || has("client_msg_id") {
        return Ok(false);
    }
    let people: Set<String> = me.call("_slack_api_human_users", ()).await?;
    Ok(!event
        .get("user")
        .and_then(Value::as_str)
        .is_some_and(|user| people.items.iter().any(|known| known == user)))
}

/// The reactions that give the bot work. `None` is none of them, and an empty set is each one on a message of the bot.
async fn reaction_words(me: &Live<'_>) -> Step<Value> {
    let mut value: Value = me.call("config.extra.get", ["reaction_triggers"]).await?;
    if value.is_null() {
        value = me
            .function(
                &format!("{HERE}_get_scoped_secret"),
                ["SLACK_REACTION_TRIGGERS"],
            )
            .await?;
        if !is_true(&value) {
            return Ok(Value::Null);
        }
    }
    let name = |word: &str| strip(word).trim_matches(':').to_owned();
    let names = |words: &mut dyn Iterator<Item = String>| {
        set(words.filter(|word| !word.is_empty()).collect())
    };
    if let Some(parts) = members(&value) {
        return Ok(names(&mut parts.iter().map(|part| name(&to_text(part)))));
    }
    let value = match &value {
        Value::Bool(true) => "true".to_owned(),
        value if !is_true(value) => return Ok(Value::Null),
        value => to_text(value),
    };
    let value = strip(&value);
    Ok(match value.to_lowercase().as_str() {
        "" | "false" | "0" | "no" | "off" => Value::Null,
        "true" | "1" | "yes" | "on" | "all" | "*" => set(Vec::new()),
        _ => names(
            &mut value
                .split(|letter| letter == ',' || is_space(letter))
                .map(name),
        ),
    })
}

/// The patterns for words that call the bot, as objects of Python. A person can write what only `re` knows.
async fn words_for_the_bot(me: &Live<'_>) -> Step<Value> {
    if let Some(known) = me.child("_compiled_mention_patterns").await? {
        return Ok(json!(known));
    }
    let mut value = match me.child("config.extra").await? {
        Some(extra) if extra.is_true().await? => extra.call("get", ["mention_patterns"]).await?,
        _ => Value::Null,
    };
    if value.is_null() {
        let read = format!("{HERE}_get_scoped_secret");
        let variable: Option<String> = me.function(&read, ("SLACK_MENTION_PATTERNS", "")).await?;
        let variable = variable.unwrap_or_default();
        let variable = strip(&variable);
        if !variable.is_empty() {
            value = serde_json::from_str(variable)
                .unwrap_or_else(|_| not_empty(variable.replace('\n', ",").split(',')).into());
        }
    }
    let words = match value {
        Value::String(word) => vec![Value::String(word)],
        Value::Array(words) => words,
        Value::Null => Vec::new(),
        other => {
            let kind = match other {
                Value::Object(_) => "dict",
                Value::Bool(_) => "bool",
                other if other.is_i64() => "int",
                _ => "float",
            };
            tracing::warn!("[Slack] mention_patterns must be a list or string; got {kind}");
            Vec::new()
        }
    };
    let mut patterns = Vec::new();
    for word in words
        .iter()
        .filter_map(Value::as_str)
        .filter(|word| !strip(word).is_empty())
    {
        let pattern = me
            .made_by("re:compile", (word, me.other("re:IGNORECASE")))
            .await;
        match pattern {
            Ok(pattern) => patterns.extend(pattern),
            Err(error) if is_a(me, &error, &["re:error"]).await? => {
                tracing::warn!(
                    "[Slack] Invalid mention pattern {}: {}",
                    repr(&word.into()),
                    error.text()
                );
            }
            Err(error) => return Err(error),
        }
    }
    if !patterns.is_empty() {
        tracing::info!("[Slack] Loaded {} mention pattern(s)", patterns.len());
    }
    me.set("_compiled_mention_patterns", &patterns).await?;
    Ok(json!(me.given("self._compiled_mention_patterns")))
}

/// Whether a text has a word that calls the bot.
pub(super) async fn calls_the_bot(me: &Live<'_>, text: &str) -> Step<bool> {
    if text.is_empty() {
        return Ok(false);
    }
    let patterns = me.part_of("_slack_mention_patterns", ()).await?;
    for number in 0..patterns.length().await? {
        if let Some(pattern) = patterns.item(number).await?
            && pattern.make("search", [text]).await?.is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a message begins with the name of another person.
pub(super) fn is_to_another(text: &str, own: &[String]) -> bool {
    static NAME: Pattern = Pattern::new(r"\s*<@([^>|\s]+)(?:\|[^>]*)?>", "");
    let found = NAME.fits_at(text, 0);
    found.is_some_and(|found| !own.iter().any(|own| Some(own.as_str()) == group(&found, 1)))
}

/// Whether a message has the name of the bot in one of its two forms.
pub(super) fn names_the_bot(text: &str, own: &[String]) -> bool {
    own.iter().any(|own| {
        let start = format!("<@{own}");
        text.match_indices(&start).any(|(at, _)| {
            let rest = &text[at + start.len()..];
            rest.starts_with('>') || rest.starts_with('|') && rest.contains('>')
        })
    })
}

/// Whether the bot answers in a channel without its name.
pub(super) async fn is_free(me: &Live<'_>, channel: &str) -> Step<bool> {
    let is_in = |channels: Set<String>| channels.items.iter().any(|known| known == channel);
    if is_in(me.call("_slack_require_mention_channels", ()).await?) {
        return Ok(false);
    }
    if is_in(me.call("_slack_free_response_channels", ()).await?) {
        return Ok(true);
    }
    let needs_name: bool = me.call("_slack_require_mention", ()).await?;
    Ok(!needs_name)
}

/// Where a message is.
struct Place {
    channel: String,
    /// The person wrote to the bot: in a private chat, with its name, or a command.
    is_addressed: bool,
    /// The message begins a chat of its own.
    is_new: bool,
    /// The message is an answer in a thread of a channel.
    is_in_a_thread: bool,
}

/// Whether the person waits for an answer. After a "no" the bot may stay silent, and `None` is not sure.
async fn waits_for_an_answer(
    me: &Live<'_>,
    text: &str,
    bot: Option<String>,
    place: &Place,
) -> Step<Option<bool>> {
    let own: Option<String> = me.field("_bot_user_id").await?;
    let own: Vec<_> = [bot, own]
        .into_iter()
        .flatten()
        .filter(|id| !id.is_empty())
        .collect();
    if place.is_addressed || names_the_bot(text, &own) {
        return Ok(Some(true));
    }
    if is_to_another(text, &own)
        || place.is_in_a_thread && me.call("_slack_thread_followup_silence", ()).await?
        || place.is_new && me.call("_slack_is_free_channel", [&place.channel]).await?
    {
        return Ok(Some(false));
    }
    Ok(None)
}

/// Whether the bot never writes in a channel. The name of a channel can have a thread behind a colon.
pub(super) async fn is_ignored(me: &Live<'_>, channel: &Value) -> Step<bool> {
    if !is_true(channel) {
        return Ok(false);
    }
    let channel = to_text(channel);
    let channel = channel.split(':').next().unwrap_or_default();
    let ignored: Set<String> = me.call("_slack_ignored_channels", ()).await?;
    Ok(ignored
        .items
        .iter()
        .any(|known| known == "*" || known == channel))
}

/// Whether a command in a channel gets no answer.
pub(super) async fn is_closed(me: &Live<'_>, channel: &Value) -> Step<bool> {
    if me.call("_is_ignored_channel", [channel]).await? {
        return Ok(true);
    }
    let allowed: Set<String> = me.call("_slack_allowed_channels", ()).await?;
    let channel = text(channel);
    Ok(!allowed.items.is_empty() && !channel.starts_with('D') && !allowed.items.contains(&channel))
}

/// Where a timed job goes on: in a thread, or in the channel itself.
fn place_of_jobs(settings: &Map<String, Value>) -> &'static str {
    let value = settings
        .get("cron_continuable_surface")
        .map_or_default(to_text);
    if strip(&value).to_lowercase() == "in_channel" {
        "in_channel"
    } else {
        "thread"
    }
}

async fn warn_about_jobs(me: &Live<'_>, team: &str) -> Step<()> {
    let read = async {
        let place: String = me.call("_cron_continuable_surface", ()).await?;
        let answers_in_threads: Value = me
            .call("config.extra.get", ("reply_in_thread", true))
            .await?;
        Ok(place == "in_channel" && is_true(&answers_in_threads))
    };
    if except(read.await)?.unwrap_or(false) {
        tracing::warn!(
            "[Slack] {team}: cron_continuable_surface=in_channel is set WITHOUT reply_in_thread=false. A \
             continuable in-channel cron job will deliver flat, but the bot will still reply to your continuation in \
             a thread — so it falls back to a threaded continuation (\u{2248} default behaviour), not the flat \
             channel session you asked for. Set platforms.slack.extra.reply_in_thread: false to pair them."
        );
    }
    Ok(())
}

/// Up to four questions that Slack shows to a person who opens the bot, and their title.
fn suggestions(settings: &Map<String, Value>) -> (String, Vec<Value>) {
    const MOST: usize = 4;
    const MOST_IN_A_TITLE: usize = 75;
    let nothing = Value::Null;
    let raw = settings.get("suggested_prompts").unwrap_or(&nothing);
    let word = |from: &Map<String, Value>, name: &str| strip(&text_of(from.get(name))).to_owned();
    let (title, rows) = match dict(raw) {
        Some(raw) => (word(raw, "title"), raw.get("prompts").unwrap_or(&nothing)),
        None => (String::new(), raw),
    };
    let rows = rows.as_array().into_iter().flatten().filter_map(dict);
    let prompts = rows.filter_map(|row| {
        let (title, message) = (word(row, "title"), word(row, "message"));
        let is_whole = !title.is_empty() && !message.is_empty();
        let title = first_letters(&title, MOST_IN_A_TITLE);
        is_whole.then(|| json!({"title": title, "message": message}))
    });
    (title, prompts.take(MOST).collect())
}
