//! Who may write to the bot in Discord, and which messages it answers.

use serde_json::{Value, json};

use super::{
    HERE, field_of_each, fields, id, is_a_discord, is_equal, settings::keys, settings::variable,
};
use crate::gateway::{
    commands::{
        function,
        loose::Float,
        step::{Step, except, is_a, read},
    },
    python::{repr, str_of, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        values::{Set, Tuple, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter_authorization:is_automated_message",
        |call| { is_program(&Live::argument(&call, "message")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_authorization:DiscordAuthorizationMixin._role_grants",
        |call| {
            let (me, person): (_, Value) = (Live::argument(&call, "self"), call.get("user_id")?);
            let is_private: bool = call.get("is_dm")?;
            let author = Live::optional(&call, "author");
            has_a_role(
                &me,
                &person,
                author.as_ref(),
                Live::optional(&call, "guild").as_ref(),
                is_private,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._guild_member_has_role",
        |call| {
            let (person, roles): (Value, Value) =
                (call.get("user_id")?, call.get("allowed_roles")?);
            is_member(&Live::argument(&call, "guild"), &person, &roles).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_channel_ids_allowed",
        |call| {
            let ids: Set<String> = call.get("channel_ids")?;
            is_open_channel(&Live::argument(&call, "self"), &ids).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_pairing_approved_user",
        |call| {
            let person: Value = call.get("user_id")?;
            is_paired(&Live::argument(&call, "self"), &id(Some(&person))).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_allowed_user",
        |call| {
            let (person, is_private): (Value, bool) = (call.get("user_id")?, call.get("is_dm")?);
            let channels: Option<Set<String>> = call.get("channel_ids")?;
            may_write(
                &Live::argument(&call, "self"),
                &person,
                is_private,
                channels.as_ref(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._warn_if_fail_closed_default",
        |call| { warn_once(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_slash_auth:DiscordSlashAuthMixin._evaluate_slash_authorization",
        |call| {
            let refusal = refusal_of_a_command(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "interaction"),
            )
            .await;
            refusal.map(|refusal| json!({"$tuple": [refusal.is_none(), refusal]}))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_slash_auth:DiscordSlashAuthMixin._slash_role_grant",
        |call| {
            let (me, press) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "interaction"),
            );
            async {
                let verdict = me
                    .part_of("_evaluate_slash_authorization", [&press])
                    .await?;
                if !verdict.value::<bool>(0).await? {
                    return Ok(false);
                }
                let person = press.part("user").await?;
                let named = json!({"guild": press.child("guild").await?});
                me.call_named(
                    "_role_grants",
                    (str_of(&person.field("id").await?), &person),
                    named,
                )
                .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._check_slash_authorization",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let verdict = me
                    .part_of("_evaluate_slash_authorization", [me.given("interaction")])
                    .await?;
                if verdict.value::<bool>(0).await? {
                    return Ok(true);
                }
                let reason: Option<Value> = verdict.value(1).await?;
                let reason = reason
                    .filter(is_true)
                    .unwrap_or_else(|| "unauthorized".into());
                let args = (me.given("interaction"), me.given("command_text"));
                me.call_named("_reject_slash", args, json!({"reason": reason}))
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._reject_slash",
        |call| {
            let (text, reason): (String, String) = (call.get("command_text")?, call.get("reason")?);
            refuse(&Live::argument(&call, "self"), &text, &reason)
                .await
                .map(|()| false)
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_component_auth:component_chat_context",
        |call| {
            place(
                &Live::argument(&call, "interaction"),
                &Live::argument(&call, "thread_cls"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._component_live_auth",
        |call| {
            let press = Live::argument(&call, "interaction");
            async {
                let person: Value = press.known_field("user.id").await?.unwrap_or_default();
                let find =
                    "plugins.platforms.discord.adapter_component_auth:component_chat_context";
                let thread = press.other(&format!("{HERE}discord.Thread"));
                let Tuple {
                    items: (kind, chat, thread),
                } = press
                    .function::<Tuple<(Value, Value, Value)>>(find, (&press, thread))
                    .await?;
                let named = json!({"thread_id": thread});
                press
                    .given("self")
                    .call_named::<Option<bool>>(
                        "_is_sender_authorized",
                        (id(Some(&person)), kind, chat),
                        named,
                    )
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_component_auth:_component_check_auth",
        |call| {
            let people: Option<Set<Value>> = call.get("allowed_user_ids")?;
            let roles: Option<Set<Value>> = call.get("allowed_role_ids")?;
            let press = Live::argument(&call, "interaction");
            may_press(&press, people, roles).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_component_auth:opener_refusal",
        |call| {
            refusal_of_a_press(
                &Live::argument(&call, "view"),
                &Live::argument(&call, "interaction"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._raw_mentioned_user_ids",
        |call| {
            let content = Live::argument(&call, "message")
                .known_field::<Value>("content")
                .await;
            content.map(|content| {
                json!(Set {
                    items: mentioned(&id(content.as_ref())),
                    is_frozen: false
                })
            })
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._self_is_explicitly_mentioned",
        |call| {
            is_meant(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._self_is_raw_mentioned",
        |call| {
            is_named(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._bot_tag_debounce_key",
        |call| { writer_in_a_channel(&Live::argument(&call, "message")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._bot_tag_window_seconds",
        |call| { window(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_bot_tag_debounce",
        |call| {
            let (me, message) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "message"),
            );
            async {
                let pause: f64 = me.field("_text_batch_delay_seconds").await?;
                if pause <= 0.0 || !is_program(&message).await? || !is_meant(&me, &message).await? {
                    return Ok(());
                }
                let Float(now) = me.function(&format!("{HERE}time.monotonic"), ()).await?;
                let key = writer_in_a_channel(&message).await?;
                me.put("_bot_tag_debounce_until", key, now + window(&me).await?)
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_bot_tag_debounce_continuation",
        |call| {
            goes_on(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._in_bot_thread",
        |call| {
            let (me, message) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "message"),
            );
            async {
                let channel = message.part("channel").await?;
                if !is_a_discord(&channel, "Thread").await? {
                    return Ok(false);
                }
                let thread = str_of(&channel.field("id").await?);
                Step::Ok(
                    me.call::<bool>("_threads.__contains__", [thread]).await?
                        && !me
                            .call::<bool>("_discord_thread_require_mention", ())
                            .await?,
                )
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_message_admission",
        |call| {
            let is_first: bool = call.get("claim")?;
            let verdict = verdict(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
                is_first,
            )
            .await;
            verdict.map(|(is_in, has_role)| json!({"$tuple": [is_in, has_role]}))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._dispatch_discord_message",
        |call| {
            let (me, message) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "message"),
            );
            async {
                if !me.call::<bool>("_ready_event.is_set", ()).await? {
                    let wait = me.part("_ready_event").await?.later("wait", ()).await?;
                    let done = me
                        .other("asyncio:wait_for")
                        .call_named::<Value>("", [wait], json!({"timeout": 30.0}))
                        .await;
                    if let Err(error) = done
                        && !is_a(&me, &error, &["builtins:TimeoutError"]).await?
                    {
                        return Err(error);
                    }
                }
                let named = json!({"claim": true});
                let Tuple {
                    items: (is_in, has_role),
                } = me
                    .call_named::<Tuple<(bool, bool)>>(
                        "_discord_message_admission",
                        [&message],
                        named,
                    )
                    .await?;
                if !is_in {
                    return Ok(false);
                }
                me.call::<()>("_record_bot_tag_debounce", [&message])
                    .await?;
                Step::Ok(
                    me.call_named::<bool>(
                        "_handle_message",
                        [&message],
                        json!({"role_authorized": has_role}),
                    )
                    .await?,
                )
            }
            .await
        }
    ),
];

/// Whether a program wrote the message: a bot, or a webhook. Discord does not always say `bot` for a webhook.
pub(super) async fn is_program(message: &Live<'_>) -> Step<bool> {
    let is_bot: Option<Value> = message.known_field("author.bot").await?;
    if is_bot.as_ref().is_some_and(is_true) {
        return Ok(true);
    }
    let hook: Option<Value> = message.known_field("webhook_id").await?;
    Ok(hook.is_some_and(|hook| hook.is_number() || hook.is_boolean()))
}

/// Whether a role of this person may write to the bot. A role counts only in its own server. For a private chat the
/// owner can choose one server.
async fn has_a_role(
    me: &Live<'_>,
    person: &Value,
    author: Option<&Live<'_>>,
    server: Option<&Live<'_>>,
    is_private: bool,
) -> Step<bool> {
    let allowed: Option<Value> = me.known_field("_allowed_role_ids").await?;
    let Some(roles) = allowed.filter(is_true) else {
        return Ok(false);
    };
    let has = async |server: &Live<'_>| {
        me.call::<bool>(
            "_guild_member_has_role",
            (server, person, me.given("self._allowed_role_ids")),
        )
        .await
    };
    let Some(server) = server.filter(|_| !is_private) else {
        let read = "plugins.platforms.discord.adapter_authorization:_read_dm_role_auth_guild";
        let number: Option<i64> = me.function(read, ()).await?;
        let (Some(number), Some(client)) = (number, me.child("_client").await?) else {
            return Ok(false);
        };
        return match client.make("get_guild", [number]).await? {
            Some(server) => has(&server).await,
            None => Ok(false),
        };
    };
    if let Some(author) = author
        && let Some(own) = author.child("roles").await?
        && own.is_true().await?
    {
        let is_here = match author.child("guild").await? {
            Some(home) => home.field::<Value>("id").await? == server.field::<Value>("id").await?,
            None => true,
        };
        if is_here && has_one(&own, &roles).await? {
            return Ok(true);
        }
    }
    has(server).await
}

/// Whether one of these roles is in the list.
async fn has_one(own: &Live<'_>, allowed: &Value) -> Step<bool> {
    let allowed = members(allowed).map(Vec::as_slice).unwrap_or_default();
    Ok(field_of_each(own, "id")
        .await?
        .iter()
        .any(|role| allowed.contains(role)))
}

async fn is_member(server: &Live<'_>, person: &Value, allowed: &Value) -> Step<bool> {
    let Some(number) = whole_number(person) else {
        return Ok(false);
    };
    let Some(member) = server.make("get_member", [number]).await? else {
        return Ok(false);
    };
    match member.child("roles").await? {
        Some(own) if own.is_true().await? => has_one(&own, allowed).await,
        _ => Ok(false),
    }
}

/// Whether the owner opened one of these channels for all people in it.
async fn is_open_channel(me: &Live<'_>, ids: &Set<String>) -> Step<bool> {
    if ids.items.is_empty() {
        return Ok(false);
    }
    let allowed: Set<String> = me.call("_get_allowed_channels", ()).await?;
    Ok(allowed
        .items
        .iter()
        .any(|channel| channel == "*" || ids.items.contains(channel)))
}

/// Whether the owner let this person in with a code.
async fn is_paired(me: &Live<'_>, person: &str) -> Step<bool> {
    let person = strip(person);
    if person.is_empty() {
        return Ok(false);
    }
    let ask = async {
        let store = me
            .other("gateway.pairing:PairingStore")
            .part_of("", ())
            .await?;
        store
            .call::<Value>("is_approved", ("discord", person))
            .await
    };
    Ok(except(ask.await)?.is_ok_and(|answer| is_true(&answer)))
}

async fn may_write(
    me: &Live<'_>,
    person: &Value,
    is_private: bool,
    channels: Option<&Set<String>>,
) -> Step<bool> {
    me.call::<()>("_refresh_live_gates", ()).await?;
    let read = async |name: &str| {
        let list: Option<Value> = me.known_field(name).await?;
        Step::Ok(list.as_ref().and_then(members).cloned().unwrap_or_default())
    };
    let (people, roles) = (
        read("_allowed_user_ids").await?,
        read("_allowed_role_ids").await?,
    );
    if me.call("_is_pairing_approved_user", [person]).await? {
        return Ok(true);
    }
    if people.is_empty() && roles.is_empty() {
        if me.call("_discord_allow_all_users", ()).await?
            || me.call("_gateway_allow_all_users", ()).await?
        {
            return Ok(true);
        }
        // An open channel lets people in only there. A private chat and a call have no channel here.
        return match channels.filter(|_| !is_private) {
            Some(ids) => me.call("_discord_channel_ids_allowed", [ids]).await,
            None => Ok(false),
        };
    }
    if people.iter().any(|known| known == "*" || known == person) {
        return Ok(true);
    }
    let named = json!({"guild": me.given("guild"), "is_dm": is_private});
    me.call_named("_role_grants", (person, me.given("author")), named)
        .await
}

/// Says one time in the log that nobody may write, because the owner chose nobody.
async fn warn_once(me: &Live<'_>) -> Step<()> {
    let names = [
        "_warned_fail_closed_default",
        "_allowed_user_ids",
        "_allowed_role_ids",
    ];
    if fields(me, &names).await?.iter().any(is_true) {
        return Ok(());
    }
    let channels: Set<String> = me.call("_get_allowed_channels", ()).await?;
    if !channels.items.is_empty()
        || me.call("_discord_allow_all_users", ()).await?
        || me.call("_gateway_allow_all_users", ()).await?
    {
        return Ok(());
    }
    me.set("_warned_fail_closed_default", true).await?;
    let name: String = me.field("name").await?;
    tracing::warn!(
        "[{name}] Discord messages are being denied because no allowlist is configured. Set DISCORD_ALLOWED_USERS, \
         DISCORD_ALLOWED_ROLES, or DISCORD_ALLOWED_CHANNELS, or set DISCORD_ALLOW_ALL_USERS=true for open access."
    );
    Ok(())
}

/// Why a person may not give this command. The same rules as for a message.
async fn refusal_of_a_command(me: &Live<'_>, press: &Live<'_>) -> Step<Option<&'static str>> {
    me.call::<()>("_refresh_live_gates", ()).await?;
    let channel = press.child("channel").await?;
    let is_private = match &channel {
        Some(channel) => is_a_discord(channel, "DMChannel").await?,
        None => false,
    };
    let mut names = Set {
        items: Vec::new(),
        is_frozen: false,
    };
    if !is_private {
        let mut number: Value = press.known_field("channel_id").await?.unwrap_or_default();
        if !is_true(&number)
            && let Some(channel) = &channel
        {
            number = channel.known_field("id").await?.unwrap_or_default();
        }
        let above: Option<String> = match &channel {
            Some(channel) if is_a_discord(channel, "Thread").await? => {
                me.call("_get_parent_channel_id", [channel]).await?
            }
            _ => None,
        };
        names = keys(channel.as_ref(), above).await?;
        let allowed: Set<String> = me.call("_get_allowed_channels", ()).await?;
        let is_in = |list: &Set<String>| list.items.iter().any(|known| names.items.contains(known));
        let is_all = |list: &Set<String>| list.items.iter().any(|known| known == "*");
        if !allowed.items.is_empty() && !is_all(&allowed) {
            if number.is_null() {
                return Ok(Some(
                    "channel id missing with DISCORD_ALLOWED_CHANNELS configured",
                ));
            }
            if !is_in(&allowed) {
                return Ok(Some("channel not in DISCORD_ALLOWED_CHANNELS"));
            }
        }
        let ignored: Set<String> = me.call("_get_ignored_channels", ()).await?;
        if !number.is_null() && (is_all(&ignored) || is_in(&ignored)) {
            return Ok(Some("channel in DISCORD_IGNORED_CHANNELS"));
        }
    }
    let person: Option<Value> = press.known_field("user.id").await?;
    let Some(person) = person.filter(|person| !person.is_null()) else {
        let lists = fields(me, &["_allowed_user_ids", "_allowed_role_ids"]).await?;
        let has_a_list = lists.iter().any(is_true);
        return Ok(Some(if has_a_list {
            "missing interaction.user with allowlist configured"
        } else {
            "missing interaction.user"
        }));
    };
    let named = json!({
        "author": press.part("user").await?, "guild": press.child("guild").await?, "is_dm": is_private,
        "channel_ids": Some(names).filter(|_| !is_private),
    });
    let is_in: bool = me
        .call_named("_is_allowed_user", [str_of(&person)], named)
        .await?;
    Ok((!is_in).then_some("user not in DISCORD_ALLOWED_USERS / DISCORD_ALLOWED_ROLES"))
}

/// Tells a person that the command is refused, and tells the owner of the bot in another chat app.
async fn refuse(me: &Live<'_>, text: &str, reason: &str) -> Step<()> {
    let press = me.given("interaction");
    let (mut person, mut name) = (Value::from("?"), Value::from("?"));
    if let Some(user) = press.child("user").await? {
        person = user
            .known_field("id")
            .await?
            .map_or(person, |id: Value| str_of(&id).into());
        name = user.known_field("name").await?.unwrap_or(name);
    }
    let mut chat: Value = press.known_field("channel_id").await?.unwrap_or_default();
    if !is_true(&chat) {
        chat = press.known_field("channel.id").await?.unwrap_or_default();
    }
    let server: Value = press.known_field("guild_id").await?.unwrap_or_default();
    tracing::warn!(
        "[Discord] Unauthorized slash attempt: id={} channel={} guild={} cmd={} reason={}",
        str_of(&person),
        str_of(&chat),
        str_of(&server),
        repr(&text.split(' ').next().unwrap_or_default().into()),
        repr(&reason.into())
    );
    let answer = async {
        let notice: String = me.function(&format!("{HERE}_unauthorized"), ()).await?;
        press
            .call_named::<serde::de::IgnoredAny>(
                "response.send_message",
                [notice],
                json!({"ephemeral": true}),
            )
            .await
    };
    if let Err(error) = except(answer.await)? {
        tracing::debug!(
            "[Discord] Could not send unauthorized ephemeral: {}",
            error.text()
        );
    }
    let tell = async {
        let work = me
            .later(
                "_notify_unauthorized_slash",
                (name, person, chat, server, text, reason),
            )
            .await?;
        me.other(&format!("{HERE}asyncio.create_task"))
            .make("", [work])
            .await
    };
    if let Err(error) = except(tell.await.map(|_| ()))? {
        tracing::debug!(
            "[Discord] Could not schedule admin notify task: {}",
            error.text()
        );
    }
    Ok(())
}

/// The kind of a chat with a button in it, its number, and the number of its thread.
async fn place(press: &Live<'_>, thread: &Live<'_>) -> Step<Value> {
    let chat: Option<Value> = press.known_field("channel_id").await?;
    let chat = chat
        .filter(|chat| !chat.is_null())
        .map(|chat| str_of(&chat));
    if press.child("guild").await?.is_none() {
        return Ok(json!({"$tuple": ["dm", chat, null]}));
    }
    let channel: Value = press
        .child("channel")
        .await?
        .map_or(Value::Null, |channel| json!(channel));
    Ok(
        if press
            .function("builtins:isinstance", (channel, thread))
            .await?
        {
            json!({"$tuple": ["thread", chat, chat]})
        } else {
            json!({"$tuple": ["group", chat, null]})
        },
    )
}

/// Whether a person may press a button of the bot.
async fn may_press(
    press: &Live<'_>,
    people: Option<Set<Value>>,
    roles: Option<Set<Value>>,
) -> Step<bool> {
    const FILE: &str = "plugins.platforms.discord.adapter_component_auth:";
    let person: Option<Value> = press.known_field("user.id").await?;
    let Some(person) = person.filter(|person| !person.is_null()) else {
        return Ok(false);
    };
    let read = async |name: &str| {
        press
            .function::<String>(&format!("{FILE}_scoped_gate_env"), [name])
            .await
    };
    let is_open = |text: &str| ["true", "1", "yes"].contains(&strip(text).to_lowercase().as_str());
    if is_open(&read("DISCORD_ALLOW_ALL_USERS").await?)
        || is_open(&read("GATEWAY_ALLOW_ALL_USERS").await?)
    {
        return Ok(true);
    }
    let person = str_of(&person);
    let known = read("GATEWAY_ALLOWED_USERS").await?;
    let mut known: Vec<&str> = known.split(',').collect();
    let own: Vec<String> = people
        .map(|people| people.items)
        .unwrap_or_default()
        .iter()
        .map(str_of)
        .collect();
    known.extend(own.iter().map(String::as_str));
    let is_known = known
        .into_iter()
        .map(strip)
        .any(|entry| entry == "*" || !person.is_empty() && entry == person);
    if is_known {
        // The list is from the start of the connection, so the gateway says if the person may still write.
        let verdict: Option<bool> = match press.given_or_none("live_auth") {
            Some(ask) => ask.call("", [press]).await?,
            None => None,
        };
        if verdict != Some(false) {
            return Ok(true);
        }
    }
    let roles = roles.map(|roles| roles.items).unwrap_or_default();
    if !roles.is_empty() {
        let Some(own) = press.child("user.roles").await? else {
            return Ok(false);
        };
        match field_of_each(&own, "id").await {
            Ok(own) if own.iter().any(|role| roles.contains(role)) => return Ok(true),
            Ok(_) => {}
            Err(error) if is_a(press, &error, &["builtins:TypeError"]).await? => {
                return Ok(false);
            }
            Err(error) => return Err(error),
        }
    }
    is_paired(press, &person).await
}

/// The refusal for a person who presses a button of a card that another person opened.
async fn refusal_of_a_press(view: &Live<'_>, press: &Live<'_>) -> Step<Option<Value>> {
    const FILE: &str = "gateway.approval_actor:";
    let person: Value = press
        .known_field("user.id")
        .await?
        .unwrap_or_else(|| "".into());
    let extra: Value = view
        .known_field("answer_extra")
        .await?
        .filter(is_true)
        .unwrap_or_else(|| json!({}));
    let mut chosen = None;
    for name in ["on_model_selected", "on_choice_selected"] {
        if chosen.is_none()
            && let Some(work) = view.child(name).await?
            && work.is_true().await?
        {
            chosen = Some(work);
        }
    }
    let named = json!({"extra": extra});
    let owner: Value = if let Some(work) = chosen {
        view.other(&format!("{FILE}picker_refusal"))
            .call_named("", (work, person), named)
            .await?
    } else if view
        .known_field::<Value>("is_update_prompt")
        .await?
        .as_ref()
        .is_some_and(is_true)
    {
        view.other(&format!("{FILE}update_prompt_refusal"))
            .call_named("", [person], named)
            .await?
    } else {
        return Ok(None);
    };
    if !is_true(&owner) {
        return Ok(None);
    }
    view.function(&format!("{FILE}refusal_text"), [owner])
        .await
        .map(Some)
}

/// The numbers of the people in `<@1>` and `<@!1>`. Discord does not always give a list of them.
fn mentioned(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for part in text.split("<@").skip(1) {
        let part = part.strip_prefix('!').unwrap_or(part);
        if let Some((id, _)) = part.split_once('>')
            && !id.is_empty()
            && id.chars().all(char::is_numeric)
            && !found.iter().any(|known| known == id)
        {
            found.push(id.to_owned());
        }
    }
    found
}

/// The number of the bot. It is `None` before the bot has its name.
pub(super) async fn own_number(me: &Live<'_>) -> Step<Option<String>> {
    let number: Option<Value> = me.known_field("_client.user.id").await?;
    Ok(number.map(|number| str_of(&number)))
}

/// Whether a message has the sign `<@bot>` in it. An answer to the bot has none.
async fn is_named(me: &Live<'_>, message: &Live<'_>) -> Step<bool> {
    let Some(own) = own_number(me).await? else {
        return Ok(false);
    };
    let ids: Set<String> = me.call("_raw_mentioned_user_ids", [message]).await?;
    Ok(ids.items.contains(&own))
}

/// Whether a message is for the bot.
async fn is_meant(me: &Live<'_>, message: &Live<'_>) -> Step<bool> {
    let Some(user) = me.child("_client.user").await? else {
        return Ok(false);
    };
    if let Some(people) = message.child("mentions").await?
        && me.function("operator:contains", (people, user)).await?
    {
        return Ok(true);
    }
    is_named(me, message).await
}

/// The key for the parts of a long message of another bot.
async fn writer_in_a_channel(message: &Live<'_>) -> Step<String> {
    let read = async |path: &str| {
        Step::Ok(
            message
                .known_field::<Value>(path)
                .await?
                .map_or_default(|id| str_of(&id)),
        )
    };
    Ok(format!(
        "{}:{}",
        read("channel.id").await?,
        read("author.id").await?
    ))
}

async fn window(me: &Live<'_>) -> Step<f64> {
    let Tuple {
        items: (pause, longer),
    } = read::<Tuple<(f64, f64)>>(
        me,
        &[
            "_text_batch_delay_seconds",
            "_text_batch_split_delay_seconds",
        ],
    )
    .await?;
    Ok(pause.max(longer))
}

/// Whether a message is the next part of one that another bot sent to this bot. Each part keeps the way open for the
/// next one, because Discord sends about one part in a second.
async fn goes_on(me: &Live<'_>, message: &Live<'_>) -> Step<bool> {
    let pause: f64 = me.field("_text_batch_delay_seconds").await?;
    if pause <= 0.0 || !is_program(message).await? {
        return Ok(false);
    }
    let key = writer_in_a_channel(message).await?;
    let Float(now) = me.function(&format!("{HERE}time.monotonic"), ()).await?;
    let Float(end) = me.call("_bot_tag_debounce_until.get", (&key, 0.0)).await?;
    if end <= now {
        me.call::<Value>("_bot_tag_debounce_until.pop", (&key, Value::Null))
            .await?;
        return Ok(false);
    }
    me.put("_bot_tag_debounce_until", key, now + window(me).await?)
        .await?;
    Ok(true)
}

/// Whether the bot takes a message, and whether a role of the person let it in.
async fn verdict(me: &Live<'_>, message: &Live<'_>, is_first: bool) -> Step<(bool, bool)> {
    const NO: (bool, bool) = (false, false);
    let number: Value = message
        .known_field("id")
        .await?
        .unwrap_or_else(|| "".into());
    let number = str_of(&number);
    let find = if is_first {
        "_dedup.is_duplicate"
    } else {
        "_dedup.contains"
    };
    if is_true(&me.call(find, [&number]).await?) {
        return Ok(NO);
    }
    let author = message.part("author").await?;
    if is_equal(&author, me.given("self._client.user")).await? {
        return Ok(NO);
    }
    if !is_usual(message).await? {
        return Ok(NO);
    }
    me.call::<()>("_refresh_live_gates", ()).await?;
    let mut has_role = false;
    if is_program(message).await? {
        let mode: String = me.call("_get_allow_bots", ()).await?;
        let goes_on: bool = me
            .call("_is_bot_tag_debounce_continuation", [message])
            .await?;
        if mode == "none"
            || mode == "mentions"
                && !goes_on
                && !me.call("_self_is_explicitly_mentioned", [message]).await?
            || !goes_on
                && me.call("_discord_bots_require_inline_mention", ()).await?
                && !me.call("_self_is_raw_mentioned", [message]).await?
        {
            return Ok(NO);
        }
    } else {
        let server = message.child("guild").await?;
        let channel = message.part("channel").await?;
        let is_private = server.is_none() || is_a_discord(&channel, "DMChannel").await?;
        let mut channels = None;
        if !is_private {
            let mut items = vec![str_of(&channel.field("id").await?)];
            let above: Option<String> = me.call("_get_parent_channel_id", [&channel]).await?;
            items.extend(above.filter(|above| !above.is_empty() && *above != items[0]));
            channels = Some(Set {
                items,
                is_frozen: false,
            });
        }
        let person = str_of(&author.field("id").await?);
        let named = json!({"guild": server, "is_dm": is_private, "channel_ids": channels});
        if !me
            .call_named::<bool>("_is_allowed_user", (&person, &author), named)
            .await?
        {
            me.call::<()>("_warn_if_fail_closed_default", ()).await?;
            return Ok(NO);
        }
        let named = json!({"guild": server, "is_dm": is_private});
        has_role = me
            .call_named("_role_grants", (&person, &author), named)
            .await?;
    }
    Ok(if is_for_others(me, message, &number).await? {
        NO
    } else {
        (true, has_role)
    })
}

/// Whether it is a message of a person or an answer, and not a notice of Discord.
pub(super) async fn is_usual(message: &Live<'_>) -> Step<bool> {
    let kinds = ["default", "reply"]
        .map(|kind| message.other(&format!("{HERE}discord.MessageType.{kind}")));
    message
        .function("operator:contains", (kinds, message.part("type").await?))
        .await
}

/// Whether a message names other people and not the bot.
async fn is_for_others(me: &Live<'_>, message: &Live<'_>, number: &str) -> Step<bool> {
    let is_meant: bool = me.call("_self_is_explicitly_mentioned", [message]).await?;
    let channel = message.part("channel").await?;
    if is_meant || is_a_discord(&channel, "DMChannel").await? {
        return Ok(false);
    }
    let people = message.part("mentions").await?;
    let count = if people.is_true().await? {
        people.length().await?
    } else {
        0
    };
    if count == 0 {
        return Ok(false);
    }
    for index in 0..count {
        if let Some(person) = people.item(index).await?
            && person.part("bot").await?.is_true().await?
            && !is_equal(&person, me.given("self._client.user")).await?
        {
            return Ok(true);
        }
    }
    let ignores = variable(me, "DISCORD_IGNORE_NO_MENTION", "true")
        .await?
        .to_lowercase();
    if !["true", "1", "yes"].contains(&ignores.as_str())
        || me.call("_in_bot_thread", [message]).await?
    {
        return Ok(false);
    }
    let above: Option<Value> = channel.known_field("parent_id").await?;
    let above = above.filter(is_true).map(|above| str_of(&above));
    let free: Set<String> = me.call("_discord_free_response_channels", ()).await?;
    let names: Set<String> = me.call("_discord_channel_keys", (message, above)).await?;
    if free
        .items
        .iter()
        .any(|known| known == "*" || names.items.contains(known))
    {
        return Ok(false);
    }
    let name: String = me.field("name").await?;
    tracing::debug!(
        "[{name}] admission: dropping message {number} — mentions others, not self, not a bot thread, channel not \
         free-response"
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::mentioned;

    #[test]
    fn only_whole_mentions_count() {
        assert_eq!(mentioned("hi <@12> and <@!34>, <@12>"), ["12", "34"]);
        assert!(mentioned("<@&12> <@a> <@12").is_empty());
    }
}
