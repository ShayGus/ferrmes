//! What a person writes to give a command, and the names of the places where a message can go.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, cards::say, settings::is_closed};
use crate::{
    apps::text::text_of,
    commands::{
        function,
        loose::{Float, dict},
        step::{Step, except, read},
    },
    pattern::{Pattern, group},
    python::{is_space, is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter_slash_payload:slash_command_text",
        |call| {
            let command: Value = call.get("command")?;
            command_text(&Live::argument(&call, "command"), dict(&command)?).await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter_slash_payload:slash_thread_id",
        &[],
        |call| {
            let command: Value = call.get("command")?;
            Some(thread(dict(&command)?).into())
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:_rewrite_known_bang_command",
        |call| {
            let text: String = call.get("text")?;
            with_slash(&Live::argument(&call, "text"), &text).await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.send_targets:_parse_send_target",
        &[],
        |call| {
            Some(
                target(&call.get::<String>("ref")?)
                    .map_or(Value::Null, |target| json!({"$tuple": target}))
                    .into(),
            )
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._slash_channel_gated",
        |call| { is_closed(&Live::argument(&call, "self"), &call.get("channel_id")?).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_hermes_command",
        |call| {
            let whole: Value = call.get("command")?;
            let me = Live::argument(&call, "self");
            let command = dict(&whole)?;
            async {
                // Slack waits three seconds for this. A closed channel gets no word, because no answer follows.
                let channel = command
                    .get("channel_id")
                    .cloned()
                    .unwrap_or_else(|| "".into());
                let mut named = json!({});
                if !is_true(&me.call("_slash_channel_gated", [channel]).await?) {
                    let name = text_of(command.get("command"));
                    let shown = json!({"command": name.trim_start_matches('/')});
                    let text = say(&me, "platform.slack.slash.running", shown).await?;
                    named = json!({"response_type": "ephemeral", "text": text});
                }
                me.given("ack")
                    .call_named::<IgnoredAny>("", (), named)
                    .await?;
                me.call::<IgnoredAny>("_handle_slash_command", [me.given("command")])
                    .await
                    .map(|_| ())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_slash_command",
        |call| {
            let whole: Value = call.get("command")?;
            run(&Live::argument(&call, "self"), dict(&whole)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.reply_is_private",
        |call| {
            let event = Live::argument(&call, "event");
            let name = "plugins.platforms.slack.adapter_slash_reply:reply_is_private";
            event.function::<bool>(name, [&event]).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_slash_reply:_raw_owner",
        |call| {
            let raw = Live::argument(&call, "raw");
            owner_in(Some(&raw)).await.map(|owner| json!(owner))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_slash_reply:_owner_of",
        |call| {
            owner_of(&Live::argument(&call, "event"), "raw_message")
                .await
                .map(|owner| json!(owner))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_slash_reply:reply_is_private",
        |call| {
            let event = Live::argument(&call, "event");
            async {
                // The gateway makes some events again from the disk. Then the owner is in the other field.
                let is_owned = has_owner(&event, "raw_message").await?
                    || has_owner(&event, "_admission_raw").await?;
                Step::Ok(
                    is_owned
                        && !text_of(Some(&event.field("source.chat_id").await?)).starts_with('D'),
                )
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_slash_reply:attach_reply_owner",
        |call| {
            let command = Live::argument(&call, "command");
            let team: Value = call.get("team_id")?;
            async {
            let Float(now) = command.function(&format!("{REPLY}time.monotonic"), ()).await?;
            let address: Value = command.call("__getitem__", ["response_url"]).await?;
            let owner = json!({
                "response_url": address, "user_id": command.given("user_id"),
                "channel_id": command.given("channel_id"), "team_id": text_of(Some(&team)), "posts": 0,
                "ts": now, "dm_attempted": false,
            });
            command.put("", OWNER, owner).await
        }
        .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter_slash_reply:claim_pending_turn",
        |call| {
            let event = Live::optional(&call, "event");
            async {
                if let Some(event) = &event
                    && !is_true(&event.field("message_id").await?)
                    && !is_there(event).await?
                {
                    // Without this, the answer would go to the owner of the turn before.
                    event.set("raw_message", json!({OWNER: null})).await?;
                }
                Step::Ok(json!(event))
            }
            .await
        }
    ),
];

const REPLY: &str = "plugins.platforms.slack.adapter_slash_reply:";
/// The field of a command that says who alone may see the answers.
const OWNER: &str = "_hermes_reply_owner";

/// Whether an event has the message of Slack that it comes from.
async fn is_there(event: &Live<'_>) -> Step<bool> {
    match event.child("raw_message").await? {
        Some(raw) => raw.is_true().await,
        None => Ok(false),
    }
}

/// The owner in the raw command of Slack. It is the same object each time, because it counts the answers.
pub(super) async fn owner_in<'a>(raw: Option<&Live<'a>>) -> Step<Option<Live<'a>>> {
    match raw {
        Some(raw) if raw.is_one_of(&["builtins:dict"]).await? => raw.make("get", [OWNER]).await,
        _ => Ok(None),
    }
}

pub(super) async fn owner_of<'a>(event: &Live<'a>, field: &str) -> Step<Option<Live<'a>>> {
    owner_in(event.child(field).await?.as_ref()).await
}

async fn has_owner(event: &Live<'_>, field: &str) -> Step<bool> {
    match owner_of(event, field).await? {
        Some(owner) => owner.is_true().await,
        None => Ok(false),
    }
}

/// The place of a command in the line of its chat.
struct Slot<'a> {
    lane: Value,
    ahead: Option<Live<'a>>,
    own: Option<Live<'a>>,
}

/// Runs a command that a person gave with `/`.
async fn run(me: &Live<'_>, command: &Map<String, Value>) -> Step<()> {
    let of = |name: &str| command.get(name).cloned().unwrap_or_else(|| "".into());
    let (user, channel, team) = (of("user_id"), of("channel_id"), of("team_id"));
    if is_true(&team) && is_true(&channel) {
        me.call::<IgnoredAny>("_remember_channel_team", (&channel, &team))
            .await?;
    }
    let text = command_text(me, command).await?;
    let thread = thread(command);
    let place = str_of(&channel);
    if is_true(&me.call("_slash_channel_gated", [&channel]).await?) {
        tracing::debug!("[Slack] Ignoring slash command in ignored/non-allowed channel: {place}");
        return Ok(());
    }
    let is_private = place.starts_with('D');
    if is_private && me.call("_slack_disable_dms", ()).await? {
        tracing::info!(
            "[Slack] Ignoring slash command from DM because Slack DMs are disabled: channel={place} user={}",
            str_of(&user)
        );
        return Ok(());
    }
    // In a private chat, a person whom the gateway refuses still gets an answer from the gateway.
    let is_ready: Value = me
        .function(&format!("{HERE}authorization_ready"), [me])
        .await?;
    let is_refused = is_true(&is_ready) && {
        let args = (&user, &channel, is_private);
        is_true(
            &me.call_named(
                "_early_reject_unauthorized",
                args,
                json!({"thread_id": thread}),
            )
            .await?,
        )
    };
    if is_refused && !is_private {
        return Ok(());
    }
    let named = json!({
        "chat_id": channel, "chat_type": if is_private { "dm" } else { "group" }, "user_id": user,
        "thread_id": thread, "scope_id": Some(&team).filter(|team| is_true(team)),
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let is_command = text.starts_with('/');
    let kind = if is_command { "COMMAND" } else { "TEXT" };
    let prompt: Value = me
        .call("_channel_prompt_with_identity", (&channel, &team))
        .await?;
    let skills = (me.given("self.config.extra"), &channel, Value::Null);
    let skills: Value = me
        .function("gateway.platforms.base:resolve_channel_skills", skills)
        .await?;
    let named = json!({
        "text": text, "message_type": Object::name(&format!("gateway.platforms.event:MessageType.{kind}")),
        "source": source, "raw_message": me.given("command"), "channel_prompt": prompt, "auto_skill": skills,
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    if is_true(&of("response_url")) && is_true(&user) && is_true(&channel) && is_command {
        let args = (me.given("command"), &user, &channel, &team);
        me.function::<()>(&format!("{HERE}attach_reply_owner"), args)
            .await?;
    }
    let waits = !is_refused && !is_for_the_running_turn(&event).await?;
    in_line(me, &event, &source, [&channel, &user, &team], waits).await
}

/// Gives a command to the gateway. The next one waits for that. A command that stops the work does not wait.
async fn in_line(
    me: &Live<'_>,
    event: &Live<'_>,
    source: &Live<'_>,
    [channel, user, team]: [&Value; 3],
    waits: bool,
) -> Step<()> {
    let mut slot = Slot {
        lane: Value::Null,
        ahead: None,
        own: None,
    };
    if waits {
        slot.lane = me.call("_event_session_key", [event]).await?;
        let line = me
            .part("_slash_lanes")
            .await?
            .part_of("reserve", [&slot.lane])
            .await?;
        (slot.ahead, slot.own) = (line.item(0).await?, line.item(1).await?);
    }
    let give = async {
        if !slot.lane.is_null() {
            let named = json!({"team_id": team});
            let name: Value = me
                .call_named("_resolve_channel_name", [channel], named)
                .await?;
            source.set("chat_name", name).await?;
            let named = json!({"chat_id": channel, "team_id": team});
            let name: Value = me.call_named("_resolve_user_name", [user], named).await?;
            source.set("user_name", name).await?;
            if let Some(ahead) = &slot.ahead {
                me.other("asyncio:wait").make("", [[ahead]]).await?;
            }
        }
        me.call::<IgnoredAny>("handle_message", [event])
            .await
            .map(|_| ())
    };
    let done = give.await;
    let line = (&slot.lane, &slot.ahead, &slot.own);
    me.call::<()>("_slash_lanes.release", line).await?;
    done
}

/// Whether a command is for work that runs now: it stops it, or it answers it.
async fn is_for_the_running_turn(event: &Live<'_>) -> Step<bool> {
    let name: Option<String> = event.call("get_command", ()).await?;
    let find = event.other("hermes_cli.commands:resolve_command");
    let Some(command) = find.make("", [name.unwrap_or_default()]).await? else {
        return Ok(false);
    };
    let Tuple {
        items: (policy, name),
    } = read::<Tuple<(Value, String)>>(&command, &["busy_policy", "name"]).await?;
    Ok(
        policy == "interrupt_then_dispatch"
            || ["approve", "deny", "pause"].contains(&name.as_str()),
    )
}

/// The text of a command that Slack sends. `/hermes model` is an older form of `/model`, and `/hermes` with another
/// text is a question.
pub(super) async fn command_text(any: &Live<'_>, command: &Map<String, Value>) -> Step<String> {
    let name = text_of(command.get("command"));
    let name = strip(name.trim_start_matches('/'));
    let text = text_of(command.get("text"));
    if !["", "hermes"].contains(&name) {
        return Ok(if text.is_empty() {
            format!("/{name}")
        } else {
            format!("/{name} {text}")
        });
    }
    let text = strip(&text);
    let commands = "hermes_cli.commands_platforms:slack_subcommand_map";
    let commands: Map<String, Value> = any.function(commands, ()).await?;
    let first = text.split(is_space).next().unwrap_or_default();
    let command = match first {
        "compact" => Some("/compress"),
        first => commands.get(first).and_then(Value::as_str),
    };
    Ok(match command {
        Some(command) => {
            let rest = strip(&text[first.len()..]);
            strip(&format!("{command} {rest}")).to_owned()
        }
        None if text.is_empty() => "/help".to_owned(),
        None => text.to_owned(),
    })
}

/// The thread of a command. Its place in the message differs with the place where the person wrote the command.
pub(super) fn thread(command: &Map<String, Value>) -> Option<String> {
    let inner = ["message", "container"]
        .iter()
        .filter_map(|name| dict(command.get(*name)?));
    let places: Vec<_> = std::iter::once(command).chain(inner).collect();
    let of = |name| places.iter().filter_map(move |place| place.get(name));
    let thread = of("thread_ts")
        .chain(of("message_ts"))
        .find(|time| is_true(time));
    thread.map(|time| text_of(Some(time)))
}

/// Slack does not let a person use `/` in a thread, so `!model` is the same as `/model`.
pub(super) async fn with_slash(any: &Live<'_>, text: &str) -> Step<String> {
    let Some(command) = text.strip_prefix('!') else {
        return Ok(text.to_owned());
    };
    let name = command
        .trim_start_matches(is_space)
        .split(is_space)
        .next()
        .unwrap_or_default();
    let name = name.split('@').next().unwrap_or_default().to_lowercase();
    if name.is_empty() || name.contains('/') {
        return Ok(text.to_owned());
    }
    let is_known = any
        .function("hermes_cli.commands:is_command_on_input", [name])
        .await;
    let is_known = except(is_known)?.is_ok_and(|is_known: Value| is_true(&is_known));
    Ok(if is_known {
        format!("/{command}")
    } else {
        text.to_owned()
    })
}

/// The chat and the thread of a place that a person or the agent names.
fn target(name: &str) -> Option<[Option<String>; 2]> {
    static IN_A_THREAD: Pattern = Pattern::new(r"^\s*([CGD][A-Z0-9]{8,}):([^\s:]+)\s*$", "");
    static CHAT: Pattern = Pattern::new(r"^\s*([CGD][A-Z0-9]{8,})\s*$", "");
    static USER: Pattern = Pattern::new(r"^\s*(U[A-Z0-9]{8,})\s*$", "");
    static MENTION: Pattern = Pattern::new(r"^\s*<@(U[A-Z0-9]{8,})(?:\|[^>]+)?>\s*$", "");
    static NAME: Pattern = Pattern::new(r"^\s*@([A-Za-z0-9._-]{1,80})\s*$", "");
    let forms = [
        (&IN_A_THREAD, ""),
        (&CHAT, ""),
        (&USER, "user:"),
        (&MENTION, "user:"),
        (&NAME, "user_name:"),
    ];
    forms.into_iter().find_map(|(form, kind)| {
        let found = form.fits(name)?;
        let chat = format!("{kind}{}", group(&found, 1).unwrap_or_default());
        Some([Some(chat), group(&found, 2).map(str::to_owned)])
    })
}
