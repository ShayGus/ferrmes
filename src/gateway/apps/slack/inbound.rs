//! A message from Slack on its way to the agent: whether it counts, who wrote it, and what the agent gets.

use serde_json::{Map, Value, json};

use super::{
    HERE, blocks, broken, event,
    settings::{is_to_another, names_the_bot},
    state::event_key,
    threads::bot_in,
    values,
};
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        loose::{dict, to_text},
        step::Step,
    },
    python::{is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_slack_message",
        |call| {
            let event: Value = call.get("event")?;
            guarded(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_slack_message_impl",
        |call| { message(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._prefilter_inbound",
        |call| {
            let (event, body): (Value, Value) = (call.get("event")?, call.get("payload")?);
            admitted(&Live::argument(&call, "self"), event, &body).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._normalize_changed_message",
        |call| {
            let event: Value = call.get("event")?;
            changed(&Live::argument(&call, "self"), dict(&event)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._drop_bot_sender",
        |call| {
            let event: Value = call.get("event")?;
            is_a_bot_to_ignore(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._peer_bot_drop",
        |call| {
            let (user, bot): (Value, Value) = (call.get("user_id")?, call.get("bot_uid")?);
            let (team, has_name): (Value, bool) = (call.get("team_id")?, call.get("is_mentioned")?);
            let me = Live::argument(&call, "self");
            is_another_agent(&me, &user, &bot, &call.get("channel_id")?, &team, has_name).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._runner_auth_fn",
        |call| {
            judge(&Live::argument(&call, "self"))
                .await
                .map(|judge| json!(judge))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._early_reject_unauthorized",
        |call| {
            let (user, channel): (Value, Value) = (call.get("user_id")?, call.get("channel_id")?);
            is_refused(
                &Live::argument(&call, "self"),
                &user,
                &channel,
                call.get("is_dm")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._channel_gate_allows",
        |call| {
            let gate = Gate {
                channel: call.get("channel_id")?,
                text: call.get("routing_text")?,
                bot: call.get("bot_uid")?,
                has_name: call.get("is_mentioned")?,
                is_answer: call.get("is_thread_reply")?,
                is_forced: call.get("force_process")?,
                is_private: call.get("is_dm")?,
            };
            gate.opens(&Live::argument(&call, "self")).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._session_thread_ts",
        |call| {
            let (event, known): (Value, Value) = (call.get("event")?, call.get("assistant_meta")?);
            let time: Value = call.get("ts")?;
            thread(
                &Live::argument(&call, "self"),
                dict(&event)?,
                time,
                call.get("is_dm")?,
                dict(&known)?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._apply_bot_mention",
        |call| {
            let words = Words {
                text: call.get("text")?,
                original: call.get("original_text")?,
                probe: call.get("command_probe_text")?,
                is_command: call.get("is_command_text")?,
            };
            let (thread, team): (Value, Value) = (call.get("thread_ts")?, call.get("team_id")?);
            let bot: String = call.get("bot_uid")?;
            words
                .without_name(&Live::argument(&call, "self"), &bot, &thread, &team)
                .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._hydrate_thread_context",
        |call| {
            let (is_answer, has_name): (bool, bool) =
                (call.get("is_thread_reply")?, call.get("is_mentioned")?);
            history(
                &Live::argument(&call, "self"),
                is_answer,
                has_name,
                call.get("is_dm")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._build_message_event",
        |call| {
            let event: Value = call.get("event")?;
            for_the_agent(&Live::argument(&call, "self"), dict(&event)?).await
        }
    ),
];

/// `event.get(name, "")` for a log line.
fn shown(event: &Map<String, Value>, name: &str) -> String {
    event.get(name).map_or_default(str_of)
}

fn has(event: &Map<String, Value>, name: &str) -> bool {
    event.get(name).is_some_and(is_true)
}

/// Whether Slack may send this message again as a new one.
async fn is_kept(me: &Live<'_>, time: &str) -> Step<bool> {
    match me.child("_processed_message_ts").await? {
        Some(known) if !time.is_empty() => known.call("__contains__", [time]).await,
        _ => Ok(false),
    }
}

/// Takes a message. After an error Slack may send it again, or the person may change it, so the bot forgets it.
async fn guarded(me: &Live<'_>, event: &Value) -> Step<()> {
    let time = text_of(event.get("ts"));
    let was_kept = is_kept(me, &time).await?;
    let done: Step<Value> = me
        .call(
            "_handle_slack_message_impl",
            (me.given("event"), me.given("payload")),
        )
        .await;
    if done.is_err() && !was_kept && is_kept(me, &time).await? {
        me.call::<Value>("_processed_message_ts.pop", (&time, Value::Null))
            .await?;
        let name: String = me.field("name").await?;
        tracing::warn!(
            "[{name}] handler failed after claiming ts={time}; claim released so a retry or edit can re-drive the \
             turn"
        );
    }
    done.map(|_| ())
}

/// The workspaces where the bot has a login.
pub(super) async fn installed(me: &Live<'_>) -> Step<Vec<String>> {
    match me.child("_team_clients").await? {
        Some(clients) => me.function("builtins:list", [clients]).await,
        None => Ok(Vec::new()),
    }
}

/// The first of these fields that has the name of a workspace.
pub(super) fn workspace_in<'a>(values: impl IntoIterator<Item = Option<&'a Value>>) -> &'a str {
    let names = values.into_iter().flatten().filter_map(Value::as_str);
    names
        .into_iter()
        .find(|name| name.starts_with('T'))
        .unwrap_or_default()
}

/// The event, its workspace and its channel. `None` is an event that gets no answer: a second copy, one from a closed
/// channel, from a stranger or from a bot, and news such as "Ann joined".
async fn admitted(me: &Live<'_>, event: Value, body: &Value) -> Step<Value> {
    let first = dict(&event).ok_or_else(broken)?;
    let bot = first
        .get("bot_profile")
        .and_then(dict)
        .and_then(|bot| bot.get("name"));
    tracing::debug!(
        "[Slack] event received type={} subtype={} user={} bot_id={} bot_name={} channel={} ts={} thread_ts={}",
        first.get("type").map_or("None".to_owned(), str_of),
        first.get("subtype").map_or("None".to_owned(), str_of),
        text_of(first.get("user")),
        text_of(first.get("bot_id")),
        text_of(bot),
        shown(first, "channel"),
        shown(first, "ts"),
        shown(first, "thread_ts"),
    );
    let is_changed = first
        .get("subtype")
        .is_some_and(|kind| kind == "message_changed");
    let (event, whole) = if is_changed {
        let event: Value = me
            .call("_normalize_changed_message", [me.given("event")])
            .await?;
        if event.is_null() {
            return Ok(Value::Null);
        }
        (event.clone(), event)
    } else {
        (event, json!(me.given("event")))
    };
    let event = dict(&event).ok_or_else(broken)?;
    let nothing = Value::from("");
    let channel = event.get("channel").unwrap_or(&nothing);
    let time = event
        .get("_slack_changed_event_ts")
        .filter(|time| is_true(time));
    let time = time.or(event.get("ts")).unwrap_or(&nothing);
    let installed = installed(me).await?;
    let team = event::workspace(&Value::Object(event.clone()), body, &installed);
    if !installed.is_empty() && team.is_empty() {
        let kind = event.get("type").map_or("None".to_owned(), str_of);
        tracing::info!(
            "[Slack] Ignoring event with no authenticated workspace: type={kind} channel={}",
            shown(event, "channel")
        );
        return Ok(Value::Null);
    }
    let key = event_key(&team.as_str().into(), time);
    if is_true(time) && is_true(&me.call::<Value>("_dedup.is_duplicate", [key]).await?) {
        return Ok(Value::Null);
    }
    if me.call("_is_ignored_channel", [channel]).await? {
        tracing::info!(
            "[Slack] Ignoring message in configured ignored channel {}",
            str_of(channel)
        );
        return Ok(Value::Null);
    }
    let author = workspace_in([event.get("user_team"), event.get("team")]);
    let is_private = event.get("channel_type").is_some_and(|kind| kind == "im")
        || str_of(channel).starts_with('D')
        || shown(event, "_hermes_reaction_source_channel").starts_with('D');
    if is_private && me.call("_is_foreign_author", (author, &team)).await? {
        let user = event.get("user").map_or("None".to_owned(), str_of);
        tracing::info!(
            "[Slack] Ignoring DM from external-org user {user} (team {author}) in {}",
            str_of(channel)
        );
        return Ok(Value::Null);
    }
    if me.call("_drop_bot_sender", [&whole]).await? {
        return Ok(Value::Null);
    }
    let kind = event.get("subtype").filter(|kind| !kind.is_null());
    if kind.is_some_and(|kind| !WORDS.iter().any(|known| kind == known)) {
        tracing::debug!(
            "[Slack] Dropping non-conversational message subtype={} in channel {}",
            shown(event, "subtype"),
            str_of(channel)
        );
        return Ok(Value::Null);
    }
    Ok(json!({"$tuple": [whole, team, channel]}))
}

/// Slack has news of many kinds, and only these are words of a person.
const WORDS: [&str; 6] = [
    "",
    "file_share",
    "thread_broadcast",
    "me_message",
    "bot_message",
    "document_mention",
];

/// The message that a person changed, as a new message. `None` is one that the agent already has.
async fn changed(me: &Live<'_>, event: &Map<String, Value>) -> Step<Value> {
    let Some(message) = event.get("message").and_then(dict) else {
        return Ok(Value::Null);
    };
    let time = text_of(message.get("ts"));
    if !time.is_empty()
        && me
            .call("_processed_message_ts.__contains__", [&time])
            .await?
    {
        return Ok(Value::Null);
    }
    let edited = message
        .get("edited")
        .and_then(dict)
        .map_or_default(|edited| text_of(edited.get("ts")));
    let outer = text_of(event.get("ts"));
    let own = text_of(event.get("event_ts"));
    let new = [
        own,
        edited,
        if outer == time { String::new() } else { outer },
    ];
    let new = new.into_iter().find(|new| !new.is_empty());
    let new = new.or_else(|| (!time.is_empty()).then(|| format!("{time}:changed")));
    let mut message = message.clone();
    for name in ["channel", "channel_type", "team", "team_id"] {
        if !has(&message, name) && has(event, name) {
            message.insert(name.to_owned(), event[name].clone());
        }
    }
    if let Some(new) = new {
        message.insert("_slack_changed_event_ts".to_owned(), new.into());
    }
    Ok(message.into())
}

/// Whether a bot wrote the message and the owner does not want that. The bot never answers itself.
async fn is_a_bot_to_ignore(me: &Live<'_>, whole: &Value) -> Step<bool> {
    let event = dict(whole).ok_or_else(broken)?;
    let nothing = Value::from("");
    let user = event.get("user").unwrap_or(&nothing);
    let mut is_bot: Value = me
        .call("_event_declares_bot_sender", [me.given("event")])
        .await?;
    if !is_true(&is_bot) && is_true(user) && !has(event, "client_msg_id") {
        let team = text_of(values::first(event, &["team", "team_id"]));
        let named = json!({"chat_id": event.get("channel").unwrap_or(&nothing), "team_id": team});
        is_bot = me.call_named("_resolve_user_is_bot", [user], named).await?;
    }
    if !is_true(&is_bot) {
        return Ok(false);
    }
    let allowed: String = me.call("_slack_allow_bots", ()).await?;
    if allowed == "none" {
        return Ok(true);
    }
    let own: Value = me.field("_bot_user_id").await?;
    if !is_true(&own) {
        return Ok(false);
    }
    let own_text = str_of(&own);
    let text = if allowed == "mentions" {
        blocks::text_for_mentions(whole).ok_or_else(broken)?
    } else {
        String::new()
    };
    if allowed == "mentions" && !text.contains(&format!("<@{own_text}>")) {
        tracing::debug!(
            "[Slack] Dropping bot message under allow_bots=mentions: no <@{own_text}> mention in flat text or blocks"
        );
        return Ok(true);
    }
    Ok(is_true(user) && *user == own)
}

/// Whether another agent wrote the message as a person of Slack. Two agents could answer each other for ever.
async fn is_another_agent(
    me: &Live<'_>,
    user: &Value,
    bot: &Value,
    channel: &Value,
    team: &Value,
    has_name: bool,
) -> Step<bool> {
    if !is_true(user) || user == bot {
        return Ok(false);
    }
    let mut is_bot: Value = me
        .call("_event_declares_bot_sender", [me.given("event")])
        .await?;
    if !is_true(&is_bot) {
        let named = json!({"chat_id": channel, "team_id": team});
        is_bot = me.call_named("_resolve_user_is_bot", [user], named).await?;
    }
    if !is_true(&is_bot) {
        return Ok(false);
    }
    let allowed: String = me.call("_slack_allow_bots", ()).await?;
    Ok(allowed == "none" || allowed == "mentions" && !has_name)
}

/// The function of the gateway that knows who may write. A second profile and a test do not have it here.
async fn judge<'a>(me: &Live<'a>) -> Step<Option<Live<'a>>> {
    let Some(handler) = me.child("_message_handler").await? else {
        return Ok(None);
    };
    let Some(gateway) = handler.child("__self__").await? else {
        return Ok(None);
    };
    gateway.child("_is_user_authorized").await
}

/// Whether a person surely may not write. "Not known" is no refusal: the gateway asks again later.
async fn is_refused(me: &Live<'_>, user: &Value, channel: &Value, is_private: bool) -> Step<bool> {
    let kind = if is_private { "dm" } else { "group" };
    let (is_bot, thread) = (me.given("is_bot"), me.given("thread_id"));
    let mut may_write = Value::Null;
    if is_true(user) && me.child("_authorization_check").await?.is_some() {
        let named = json!({"is_bot": is_bot, "thread_id": thread});
        may_write = me
            .call_named("_is_sender_authorized", (user, kind, channel), named)
            .await?;
    }
    let judge = me.make("_runner_auth_fn", ()).await?;
    if may_write.is_null()
        && is_true(user)
        && let Some(judge) = judge
        && me.function("builtins:callable", [&judge]).await?
    {
        let named = json!({
            "chat_id": channel, "chat_name": "", "chat_type": kind, "user_id": user, "user_name": "",
            "thread_id": thread, "is_bot": is_bot,
        });
        let source = me.make_named("build_source", (), named).await?;
        may_write = is_true(&judge.call::<Value>("", [source]).await?).into();
    }
    if may_write != false {
        return Ok(false);
    }
    tracing::warn!(
        "[Slack] Early reject of unauthorized user {} in channel {}",
        str_of(user),
        str_of(channel)
    );
    Ok(true)
}

/// A message in a channel, where the bot answers only when somebody calls it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is another fact about the message"
)]
struct Gate {
    channel: String,
    text: String,
    bot: String,
    has_name: bool,
    is_answer: bool,
    /// An order from inside, such as a reaction. It needs no name of the bot.
    is_forced: bool,
    is_private: bool,
}

impl Gate {
    async fn opens(&self, me: &Live<'_>) -> Step<bool> {
        let channel = &self.channel;
        let allowed: Set<String> = me.call("_slack_allowed_channels", ()).await?;
        if !allowed.items.is_empty() && !allowed.items.contains(channel) {
            tracing::debug!("[Slack] Ignoring message in non-allowed channel: {channel}");
            return Ok(false);
        }
        let own: Option<String> = me.field("_bot_user_id").await?;
        let own: Vec<_> = [Some(self.bot.clone()), own]
            .into_iter()
            .flatten()
            .filter(|id| !id.is_empty())
            .collect();
        if me.call("_slack_ignore_other_user_mentions", ()).await?
            && !self.has_name
            && !names_the_bot(&self.text, &own)
            && is_to_another(&self.text, &own)
        {
            tracing::debug!(
                "[Slack] Ignoring message addressed to another user in channel {channel}"
            );
            return Ok(false);
        }
        if self.is_forced {
            return Ok(true);
        }
        let is_free: bool = me.call("_slack_is_free_channel", [channel]).await?;
        if !is_free && !self.has_name && me.call("_slack_strict_mention", ()).await? {
            return Ok(false);
        }
        if self.is_answer && !self.has_name && me.call("_slack_thread_require_mention", ()).await? {
            let thread: Value = me.given("event_thread_ts").field("").await?;
            tracing::debug!(
                "[Slack] Ignoring thread reply without mention (thread_require_mention=true): channel={channel} \
                 thread_ts={}",
                str_of(&thread)
            );
            return Ok(false);
        }
        if is_free || self.has_name {
            return Ok(true);
        }
        let named = json!({
            "event_thread_ts": me.given("event_thread_ts"), "channel_id": channel, "user_id": me.given("user_id"),
            "team_id": me.given("team_id"), "is_thread_reply": self.is_answer,
            "chat_type": if self.is_private { "dm" } else { "group" },
        });
        Ok(is_true(
            &me.call_named::<Value>("_should_wake_on_unmentioned_message", (), named)
                .await?,
        ))
    }
}

/// The thread of the chat with the agent. A message at the top of a channel begins a thread of its own, unless the
/// owner wants the answers in the channel.
async fn thread(
    me: &Live<'_>,
    event: &Map<String, Value>,
    time: Value,
    is_private: bool,
    known: &Map<String, Value>,
) -> Step<Value> {
    let given = event.get("thread_ts").filter(|thread| is_true(thread));
    if is_private {
        let thread = given.or_else(|| known.get("thread_ts"));
        if thread.is_some_and(is_true) {
            return Ok(thread.cloned().unwrap_or_default());
        }
        if me.call("_dm_top_level_threads_as_sessions", ()).await? {
            return Ok(time);
        }
        return Ok(thread.cloned().unwrap_or_default());
    }
    if has(event, "_hermes_no_thread_response") {
        return Ok(given.cloned().unwrap_or_default());
    }
    if let Some(given) = given.filter(|given| **given != time) {
        return Ok(given.clone());
    }
    let answers_in_threads: Value = me
        .call("config.extra.get", ("reply_in_thread", true))
        .await?;
    Ok(if is_true(&answers_in_threads) {
        time
    } else {
        Value::Null
    })
}

/// The text of a message in its forms.
struct Words {
    /// With the text of the blocks and of the previews.
    text: String,
    original: String,
    /// What the gateway reads as a command.
    probe: String,
    is_command: bool,
}

impl Words {
    /// Takes the name of the bot away. A command can stand behind the name.
    async fn without_name(
        self,
        me: &Live<'_>,
        bot: &str,
        thread: &Value,
        team: &Value,
    ) -> Step<Value> {
        let name = format!("<@{bot}>");
        let original = self.original.replace(&name, "");
        let command: String = match strip(&original) {
            command if command.starts_with('/') => command.to_owned(),
            text => {
                me.function(&format!("{HERE}_rewrite_known_bang_command"), [text])
                    .await?
            }
        };
        let words = if command.starts_with('/') {
            json!([command, command, command, true])
        } else {
            json!([
                strip(&self.text.replace(&name, "")),
                self.original,
                self.probe,
                self.is_command
            ])
        };
        if is_true(thread)
            && !me.call::<bool>("_slack_strict_mention", ()).await?
            && !me.call::<bool>("_slack_thread_require_mention", ()).await?
        {
            me.call_named::<()>(
                "_register_mentioned_thread",
                [thread],
                json!({"team_id": team}),
            )
            .await?;
        }
        Ok(json!({"$tuple": words}))
    }
}

/// What the agent must know of a thread before this message, and the pictures of its first message. The text goes only
/// into the new message, never into the older ones.
async fn history(me: &Live<'_>, is_answer: bool, has_name: bool, is_private: bool) -> Step<Value> {
    if !is_answer {
        return Ok(json!({"$tuple": [null, [], []]}));
    }
    let kind = if is_private { "dm" } else { "group" };
    let (channel, thread) = (me.given("channel_id"), me.given("event_thread_ts"));
    let (user, team, time) = (me.given("user_id"), me.given("team_id"), me.given("ts"));
    let place =
        json!({"channel_id": channel, "thread_ts": thread, "user_id": user, "team_id": team});
    let with = |more: Value| {
        let mut named = place.clone();
        for (name, value) in dict(&more).into_iter().flatten() {
            named[name] = value.clone();
        }
        named
    };
    let load = async |after: Option<Value>| -> Step<Value> {
        let mut named = json!({
            "channel_id": channel, "thread_ts": thread, "current_ts": time, "team_id": team, "chat_type": kind,
        });
        if let Some(after) = after {
            named["after_ts"] = after;
            named["force_refresh"] = true.into();
        }
        let text: Value = me.call_named("_fetch_thread_context", (), named).await?;
        Ok(if is_true(&text) { text } else { Value::Null })
    };
    let mut result = (Value::Null, json!([]), json!([]));
    if !is_true(
        &me.call_named(
            "_has_active_session_for_thread",
            (),
            with(json!({"chat_type": kind})),
        )
        .await?,
    ) {
        result.0 = load(None).await?;
        let named = json!({"channel_id": channel, "thread_ts": thread, "team_id": team});
        let pictures: Tuple<(Value, Value)> = me
            .call_named("_collect_thread_root_images", (), named)
            .await?;
        (result.1, result.2) = pictures.items;
    } else if has_name {
        let after = me
            .call_named("_get_thread_watermark", (), place.clone())
            .await?;
        result.0 = load(Some(after)).await?;
    } else {
        // The bot can have missed messages while it did not run. So it looks one time for each thread.
        let key: Value = me
            .call("_thread_rehydration_key", (&channel, &thread, &user, &team))
            .await?;
        if me
            .call("_thread_rehydration_checked.__contains__", [key])
            .await?
        {
            me.call_named::<Value>(
                "_set_thread_watermark",
                (),
                with(json!({"watermark_ts": time})),
            )
            .await?;
            return Ok(json!({"$tuple": result}));
        }
        let after: Value = me
            .call_named("_get_thread_watermark", (), place.clone())
            .await?;
        if is_true(&after) {
            result.0 = load(Some(after)).await?;
        }
    }
    me.call_named::<Value>(
        "_set_thread_watermark",
        (),
        with(json!({"watermark_ts": time})),
    )
    .await?;
    me.call::<Value>(
        "_mark_thread_rehydration_checked",
        (&channel, &thread, &user, &team),
    )
    .await?;
    Ok(json!({"$tuple": result}))
}

/// A message that can go to the agent.
struct Arrived<'a> {
    /// The event of Slack, as Python has it.
    whole: Live<'a>,
    event: Map<String, Value>,
    /// The words that name the bot can stand in the blocks only.
    routing: String,
    words: Words,
    /// What the bot knows of a thread that a person opened with it.
    known: Value,
    channel: Value,
    team: Value,
    user: Value,
    time: Value,
    /// The thread of the event. The first message of a thread has none.
    outer: Value,
    /// The channel that the person looks at.
    seen: String,
    is_private: bool,
    is_for_one: bool,
}

impl<'a> Arrived<'a> {
    async fn of(me: &Live<'a>) -> Step<Option<Self>> {
        let args = (me.given("event"), me.given("payload"));
        let Some(accepted) = me.make("_prefilter_inbound", args).await? else {
            return Ok(None);
        };
        let whole = accepted.item(0).await?.ok_or_else(broken)?;
        let (own_team, mut channel): (Value, Value) =
            (accepted.value(1).await?, accepted.value(2).await?);
        let value: Value = whole.field("").await?;
        let event = dict(&value).ok_or_else(broken)?.clone();
        let words = words_of(me, &value, &own_team).await?;
        let of = |name: &str| event.get(name).cloned();
        let nothing = || Value::from("");
        let time = of("ts").unwrap_or_else(nothing);
        let named = json!({
            "channel_id": channel, "thread_ts": of("thread_ts").unwrap_or_else(nothing), "team_id": own_team,
            "body": me.given("payload"),
        });
        let known: Value = me
            .call_named("_lookup_assistant_thread_metadata", [&whole], named)
            .await?;
        // Another person can have opened the thread, so its owner is not the writer.
        let user = of("user").filter(is_true).unwrap_or_else(nothing);
        if !is_true(&channel) {
            channel = known.get("channel_id").cloned().unwrap_or_else(nothing);
        }
        let team = team_for(me, own_team, dict(&known).ok_or_else(broken)?, &channel).await?;
        let view = (&whole, text_of(Some(&team)), text_of(Some(&user)));
        let view: Value = me.call("_agent_view_context_for_event", view).await?;
        if is_true(&team) && is_true(&channel) {
            me.call::<Value>("_remember_channel_team", (&channel, &team))
                .await?;
        }
        let kind = match event
            .get("channel_type")
            .filter(|kind| is_true(kind))
            .and_then(Value::as_str)
        {
            Some(kind) => kind,
            None if str_of(&channel).starts_with('D') => "im",
            None => "",
        };
        let (is_for_one, is_private) = (kind == "im", ["im", "mpim"].contains(&kind));
        if is_private && me.call("_slack_disable_dms", ()).await? {
            tracing::info!(
                "[Slack] Ignoring DM because Slack DMs are disabled: channel={} user={}",
                str_of(&channel),
                str_of(&user)
            );
            return Ok(None);
        }
        let routing = blocks::text_for_mentions(&value).ok_or_else(broken)?;
        let routing = if routing.is_empty() {
            words.original.clone()
        } else {
            routing
        };
        let outer = of("thread_ts").unwrap_or_default();
        let seen = text_of(view.get("context_channel_id"));
        Ok(Some(Self {
            whole,
            event,
            routing,
            words,
            known,
            channel,
            team,
            user,
            time,
            outer,
            seen,
            is_private,
            is_for_one,
        }))
    }

    /// Whether the gateway surely refuses the writer. Then the bot asks Slack nothing more about the message.
    async fn is_refused(&self, me: &Live<'_>, thread: &Value) -> Step<bool> {
        let user = &self.user;
        let mut is_bot = is_true(&me.call("_event_declares_bot_sender", [&self.whole]).await?);
        if !is_bot && is_true(user) && !has(&self.event, "client_msg_id") {
            let place = json!({"chat_id": self.channel, "team_id": self.team});
            is_bot = is_true(&me.call_named("_resolve_user_is_bot", [user], place).await?);
        }
        let is_ready: Value = me
            .function(&format!("{HERE}authorization_ready"), [me])
            .await?;
        if !is_true(&is_ready) {
            return Ok(false);
        }
        let args = (user, &self.channel, self.is_private);
        let named = json!({"thread_id": thread, "is_bot": is_bot});
        me.call_named("_early_reject_unauthorized", args, named)
            .await
            .map(|refused| is_true(&refused))
    }

    fn is_answer(&self) -> bool {
        is_true(&self.outer) && self.outer != self.time
    }

    fn is_forced(&self) -> bool {
        has(&self.event, "_hermes_force_process")
    }

    /// Whether the bot answers a message at this place.
    async fn is_for_the_bot(&self, me: &Live<'_>, bot: &Value, has_name: bool) -> Step<bool> {
        let args = (
            &self.whole,
            &self.user,
            bot,
            &self.channel,
            &self.team,
            has_name,
        );
        if is_true(&me.call("_peer_bot_drop", args).await?) {
            return Ok(false);
        }
        if self.is_for_one || !is_true(bot) {
            return Ok(true);
        }
        let named = json!({
            "channel_id": self.channel, "routing_text": self.routing, "bot_uid": bot, "is_mentioned": has_name,
            "is_thread_reply": self.is_answer(), "event_thread_ts": self.outer, "user_id": self.user,
            "team_id": self.team, "is_dm": self.is_private, "force_process": self.is_forced(),
        });
        me.call_named("_channel_gate_allows", (), named)
            .await
            .map(|opens| is_true(&opens))
    }

    /// The message for the gateway, with the files and with what was said in the thread before.
    async fn for_the_agent(
        &self,
        me: &Live<'a>,
        bot: &Value,
        thread: &Value,
        has_name: bool,
    ) -> Step<Live<'a>> {
        let (words, is_answer) = (&self.words, self.is_answer());
        let named = json!({
            "channel_id": self.channel, "event_thread_ts": self.outer, "ts": self.time, "user_id": self.user,
            "team_id": self.team, "is_thread_reply": is_answer, "is_mentioned": has_name, "is_dm": self.is_private,
        });
        let before: Tuple<(Value, Value, Value)> =
            me.call_named("_hydrate_thread_context", (), named).await?;
        let (before, pictures, kinds) = before.items;
        let args = (
            &self.whole,
            &self.channel,
            &self.team,
            &words.text,
            pictures,
            kinds,
        );
        let files: Tuple<(Value, Value, Value, Value)> =
            me.call("_collect_inbound_media", args).await?;
        let (files, kinds, inlined, text) = files.items;
        let named = json!({
            "channel_id": self.channel, "opens_own_session": *thread == self.time,
            "channel_thread_followup": is_answer && !self.is_private,
            "addressed": self.is_for_one || has_name || words.is_command || self.is_forced(),
        });
        let waits: Value = me
            .call_named("_slack_reply_expected", (&self.routing, bot), named)
            .await?;
        let named = json!({
            "text": text, "original_text": words.original, "command_probe_text": words.probe,
            "is_command_text": words.is_command, "channel_id": self.channel, "team_id": self.team,
            "ts": self.time, "user_id": self.user, "thread_ts": thread, "is_dm": self.is_private,
            "media_urls": files, "media_types": kinds, "media_text_inlined": inlined, "channel_context": before,
            "reply_expected": waits,
        });
        me.part_of_named("_build_message_event", [&self.whole], named)
            .await
    }
}

/// Gives a message to the agent, when it counts.
async fn message(me: &Live<'_>) -> Step<()> {
    let Some(mut arrived) = Arrived::of(me).await? else {
        return Ok(());
    };
    let args = (
        &arrived.whole,
        &arrived.time,
        arrived.is_private,
        &arrived.known,
    );
    let thread: Value = me.call("_session_thread_ts", args).await?;
    if arrived.is_refused(me, &thread).await? {
        return Ok(());
    }
    let bot = bot_in(me, &arrived.team).await?;
    let routing = &arrived.routing;
    let has_name = is_true(&bot) && routing.contains(&format!("<@{}>", str_of(&bot)))
        || is_true(
            &me.call("_slack_message_matches_mention_patterns", [routing])
                .await?,
        );
    if !arrived.is_for_the_bot(me, &bot, has_name).await? {
        return Ok(());
    }
    // From here a changed preview of this message is no new message. Earlier would be wrong: a person can add the name
    // of the bot to a message that did not count.
    let time = text_of(Some(&arrived.time));
    if !time.is_empty() {
        me.call::<Value>("_remember_processed_message_ts", [&time])
            .await?;
    }
    if has_name {
        let Words {
            text,
            original,
            probe,
            is_command,
        } = &arrived.words;
        let args = (
            text,
            original,
            probe,
            is_command,
            &bot,
            &thread,
            &arrived.team,
        );
        let new: Tuple<(String, String, String, bool)> =
            me.call("_apply_bot_mention", args).await?;
        let (text, original, probe, is_command) = new.items;
        arrived.words = Words {
            text,
            original,
            probe,
            is_command,
        };
    }
    let new = arrived.for_the_agent(me, &bot, &thread, has_name).await?;
    if (arrived.is_for_one || has_name) && is_true(&me.call("_reactions_enabled", ()).await?) {
        me.call::<Value>("_track_reacting_message", (&arrived.team, &arrived.time))
            .await?;
    }
    let seen = &arrived.seen;
    if !seen.is_empty() && arrived.channel != *seen && !arrived.words.is_command {
        let text: String = new.field("text").await?;
        let text = format!("[Slack app context: user is viewing channel {seen}]\n\n{text}");
        new.set("text", text).await?;
    }
    if is_true(&arrived.time) {
        me.call::<Value>("_remember_processed_message_ts", [&arrived.time])
            .await?;
    }
    me.call::<Value>("handle_message", [new]).await.map(|_| ())
}

/// The workspace of a message. Slack can leave it out when a person sends a file.
async fn team_for(
    me: &Live<'_>,
    team: Value,
    known: &Map<String, Value>,
    channel: &Value,
) -> Step<Value> {
    if is_true(&team) {
        return Ok(team);
    }
    let nothing = Value::from("");
    let from_thread = known.get("team_id").unwrap_or(&nothing);
    let team: Value = me.call("_team_in_install_set", [from_thread]).await?;
    if is_true(&team) {
        return Ok(team);
    }
    let of_channel: Value = me.call("_channel_team.get", (channel, "")).await?;
    me.call("_team_in_install_set", [of_channel]).await
}

/// The text of a message, with what its blocks, forwarded messages and previews say.
async fn words_of(me: &Live<'_>, value: &Value, team: &Value) -> Step<Words> {
    let event = dict(value).ok_or_else(broken)?;
    let original = match event.get("text") {
        Some(text) => text.as_str().ok_or_else(broken)?,
        None => "",
    };
    let start = original.trim_start_matches(crate::gateway::python::is_space);
    let probe: String = me
        .function(&format!("{HERE}_rewrite_known_bang_command"), [start])
        .await?;
    let original = if probe == start {
        original.to_owned()
    } else {
        probe.clone()
    };
    let is_command = probe.starts_with('/');
    let mut text = original.clone();
    let parts = event.get("blocks").filter(|parts| is_true(parts));
    if let Some(parts) = parts.filter(|_| !is_command) {
        let bot = text_of(Some(&bot_in(me, team).await?));
        text = me.call("_append_block_text", (&text, parts, bot)).await?;
    }
    let attachments = event.get("attachments").filter(|parts| is_true(parts));
    if let Some(attachments) = attachments {
        let show = me.other(&format!("{HERE}_extract_text_from_slack_blocks"));
        let own = super::threads::own_numbers(me).await?;
        text = me
            .function(
                &format!("{HERE}append_forwards"),
                (&text, attachments, show, own),
            )
            .await?;
        text = me
            .call("_append_link_unfurls", (&text, attachments))
            .await?;
    }
    Ok(Words {
        text,
        original,
        probe,
        is_command,
    })
}

/// The message as the gateway takes it.
async fn for_the_agent(me: &Live<'_>, event: &Map<String, Value>) -> Step<Value> {
    let given = async |name: &str| me.given(name).field::<Value>("").await;
    let is_command = is_true(&given("is_command_text").await?);
    let probe = given("command_probe_text").await?;
    let text = if is_command {
        probe.clone()
    } else {
        given("text").await?
    };
    let kind = if is_command {
        json!(Object::name("gateway.platforms.event:MessageType.COMMAND"))
    } else {
        kind_of(me, event).await?
    };
    let (user, channel, team) = (
        given("user_id").await?,
        given("channel_id").await?,
        given("team_id").await?,
    );
    let (thread, time) = (given("thread_ts").await?, given("ts").await?);
    let is_private = is_true(&given("is_dm").await?);
    let place = json!({"chat_id": channel, "team_id": team});
    let name: Value = me
        .call_named("_resolve_user_name", [&user], place.clone())
        .await?;
    let named = json!({"team_id": team});
    let channel_name: Value = me
        .call_named("_resolve_channel_name", [&channel], named.clone())
        .await?;
    if is_private && is_true(&thread) && !is_command {
        let title = given("original_text").await?;
        let title = if is_true(&title) { &title } else { &text };
        me.call_named::<Value>(
            "_set_assistant_thread_title",
            (&channel, &thread, title),
            named,
        )
        .await?;
    }
    let is_bot = is_true(
        &me.call("_event_declares_bot_sender", [me.given("event")])
            .await?,
    ) || is_true(
        &me.call_named("_resolve_user_is_bot", [&user], place.clone())
            .await?,
    );
    let source = json!({
        "chat_id": channel, "chat_name": channel_name, "chat_type": if is_private { "dm" } else { "group" },
        "user_id": user, "user_name": name, "thread_id": thread,
        "scope_id": is_true(&team).then(|| to_text(&team)), "message_id": time, "is_bot": is_bot,
    });
    let source = me.part_of_named("build_source", (), source).await?;
    let is_a_group = event.get("channel_type").is_some_and(|kind| kind == "mpim");
    source.set("shared_session", is_a_group).await?;
    let with_names: Value = me
        .call_named("_humanize_user_mentions", [&text], place)
        .await?;
    let text: Value = if is_command {
        me.function(&format!("{HERE}inert_special_labels"), [&probe])
            .await?
    } else {
        with_names
    };
    let prompt: Value = me
        .call("_channel_prompt_with_identity", (&channel, &team))
        .await?;
    let skills = "gateway.platforms.base:resolve_channel_skills";
    let args = (me.given("self.config.extra"), &channel, Value::Null);
    let skills: Value = me.function(skills, args).await?;
    let new = json!({
        "text": text, "message_type": kind, "source": source, "raw_message": me.given("event"), "message_id": time,
        "media_urls": me.given("media_urls"), "media_types": me.given("media_types"),
        "media_text_inlined": me.given("media_text_inlined"),
        "reply_to_message_id": if thread == time { &Value::Null } else { &thread },
        "channel_prompt": prompt, "channel_context": me.given("channel_context"),
        "reply_expected": me.given("reply_expected"), "reply_to_text": null, "auto_skill": skills,
    });
    let new = me
        .other(&format!("{HERE}MessageEvent"))
        .make_named("", (), new)
        .await?;
    Ok(json!(new))
}

/// The class of the message from its files. A sound that a person recorded is speech.
async fn kind_of(me: &Live<'_>, event: &Map<String, Value>) -> Step<Value> {
    let files = event
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(dict);
    let voices = files
        .map(|file| event::is_voice(file).ok_or_else(broken))
        .collect::<Step<Vec<_>>>()?;
    let named = json!({"voice_clip": voices.contains(&true)});
    let kind = me
        .make_named("_media_message_type", [me.given("media_types")], named)
        .await?;
    Ok(json!(kind))
}
