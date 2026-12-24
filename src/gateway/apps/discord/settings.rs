//! What the owner of the bot chose for Discord. A variable of the profile wins over the settings file.

use serde_json::{Map, Value, json};

use super::{HERE, fields, id};
use crate::gateway::{
    commands::{
        function,
        loose::dict,
        step::{Step, each, except},
    },
    python::{parse, repr, str_of, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        values::{Set, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("plugins.platforms.discord.adapter:_env_bool", |call| {
        let (name, default): (String, bool) = (call.get("name")?, call.get("default")?);
        let read = Live::name(&call, "plugins.platforms.discord.adapter:_scoped_gate_env");
        let text = read.call::<String>("", [name]).await;
        text.map(|text| {
            if text.is_empty() {
                default
            } else {
                YES.contains(&text.to_lowercase().as_str())
            }
        })
    }),
    function!(
        "plugins.platforms.discord.adapter:_build_allowed_mentions",
        |call| {
            let extra: Option<Value> = call.get("extra")?;
            mentions(
                &Live::name(&call, "plugins.platforms.discord.adapter:discord"),
                extra.as_ref(),
            )
            .await
            .map(|mentions| json!(mentions))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_discord_ready_timeout_seconds",
        |call| {
            let read = Live::name(&call, "plugins.platforms.discord.adapter:os.getenv");
            let raw = read
                .call::<String>("", ("HERMES_GATEWAY_PLATFORM_CONNECT_TIMEOUT", ""))
                .await;
            raw.map(|raw| {
                let raw = Value::from(strip(&raw));
                let seconds = crate::gateway::python::number(&raw);
                if seconds.is_none() && is_true(&raw) {
                    tracing::warn!(
                        "Ignoring invalid HERMES_GATEWAY_PLATFORM_CONNECT_TIMEOUT={}",
                        repr(&raw)
                    );
                }
                seconds.map_or(30.0, |seconds| seconds.max(0.0))
            })
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._extra_or_env_flag",
        |call| {
            let (key, variable): (String, String) = (call.get("key")?, call.get("env_key")?);
            let (default, is_yes): (String, bool) = (call.get("env_default")?, call.get("truthy")?);
            switch(
                &Live::argument(&call, "self"),
                &key,
                &variable,
                &default,
                is_yes,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_require_mention",
        |call| {
            let me = Live::argument(&call, "self");
            switch(
                &me,
                "require_mention",
                "DISCORD_REQUIRE_MENTION",
                "true",
                false,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_free_response_auto_thread",
        |call| {
            let me = Live::argument(&call, "self");
            switch(
                &me,
                "free_response_auto_thread",
                "DISCORD_FREE_RESPONSE_AUTO_THREAD",
                "false",
                true,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_thread_require_mention",
        |call| {
            let me = Live::argument(&call, "self");
            switch(
                &me,
                "thread_require_mention",
                "DISCORD_THREAD_REQUIRE_MENTION",
                "false",
                true,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_history_backfill",
        |call| {
            let me = Live::argument(&call, "self");
            switch(
                &me,
                "history_backfill",
                "DISCORD_HISTORY_BACKFILL",
                "true",
                true,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_bots_require_inline_mention",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                const NAME: &str = "bots_require_inline_mention";
                if let Value::String(text) = me.call("config.extra.get", [NAME]).await? {
                    return Ok(YES.contains(&text.to_lowercase().as_str()));
                }
                switch(
                    &me,
                    NAME,
                    "DISCORD_BOTS_REQUIRE_INLINE_MENTION",
                    "true",
                    true,
                )
                .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_max_attachment_bytes",
        |call| { most_bytes(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_history_backfill_limit",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let own: Value = me
                    .call("config.extra.get", ["history_backfill_limit"])
                    .await?;
                if let Some(limit) = whole_number(&own) {
                    return Ok(limit);
                }
                let raw = variable(&me, "DISCORD_HISTORY_BACKFILL_LIMIT", "50").await?;
                Step::Ok(whole_number(&raw.into()).unwrap_or(50))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._snapshot_gate_env",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                // The names stay in Python, because the tests of Hermes read them there too.
                let names = me.other(&format!("{HERE}_GATE_ENV_KEYS"));
                let values = each(&me.other(&format!("{HERE}_scoped_gate_env")), &names).await?;
                let pairs = me
                    .other("builtins:zip")
                    .part_of("", (names, values))
                    .await?;
                me.set(
                    "_gate_env_snapshot",
                    me.other("builtins:dict").part_of("", [pairs]).await?,
                )
                .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._gate_env",
        |call| {
            let (name, default): (String, Value) = (call.get("name")?, call.get("default")?);
            own(&Live::argument(&call, "self"), &name, default).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._gate_raw",
        |call| {
            let (key, variable): (String, String) = (call.get("extra_key")?, call.get("env_key")?);
            gate(
                &Live::argument(&call, "self"),
                Live::optional(&call, "config").as_ref(),
                &key,
                &variable,
            )
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:DiscordAdapter._gate_csv_set",
        &[],
        |call| Some(json!(entries(&call.get("raw")?)).into()),
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._get_allowed_channels",
        |call| {
            list(
                &Live::argument(&call, "self"),
                "allowed_channels",
                "DISCORD_ALLOWED_CHANNELS",
            )
            .await
            .map(|list| json!(list))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._get_ignored_channels",
        |call| {
            list(
                &Live::argument(&call, "self"),
                "ignored_channels",
                "DISCORD_IGNORED_CHANNELS",
            )
            .await
            .map(|list| json!(list))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._get_no_thread_channels",
        |call| {
            let me = Live::argument(&call, "self");
            list(&me, "no_thread_channels", "DISCORD_NO_THREAD_CHANNELS")
                .await
                .map(|list| json!(list))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_free_response_channels",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let mut raw: Value = me
                    .call("config.extra.get", ["free_response_channels"])
                    .await?;
                if raw.is_null() {
                    raw = own(&me, "DISCORD_FREE_RESPONSE_CHANNELS", "".into()).await?;
                }
                Step::Ok(json!(entries(&raw)))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_allow_all_users",
        |call| {
            let me = Live::argument(&call, "self");
            let raw = gate(&me, None, "allow_all_users", "DISCORD_ALLOW_ALL_USERS").await;
            raw.map(|raw| is_open(&id(Some(&raw))))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._gateway_allow_all_users",
        |call| {
            let raw = own(
                &Live::argument(&call, "self"),
                "GATEWAY_ALLOW_ALL_USERS",
                "".into(),
            )
            .await;
            raw.map(|raw| is_open(&str_of(&raw)))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._get_allow_bots",
        |call| {
            let raw = gate(
                &Live::argument(&call, "self"),
                None,
                "allow_bots",
                "DISCORD_ALLOW_BOTS",
            )
            .await;
            raw.map(|raw| match strip(&id(Some(&raw)).to_lowercase()) {
                "" => "none".to_owned(),
                mode => mode.to_owned(),
            })
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_channel_keys",
        |call| {
            let parent: Option<String> = call.get("parent_channel_id")?;
            let message = Live::argument(&call, "message");
            async {
                let channel = message.child("channel").await?;
                Step::Ok(json!(keys(channel.as_ref(), parent).await?))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_channel_keys_from_channel",
        |call| {
            let parent: Option<String> = call.get("parent_channel_id")?;
            keys(Live::optional(&call, "channel").as_ref(), parent)
                .await
                .map(|keys| json!(keys))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_discord_voice_message_attachment",
        |call| { is_voice(&Live::argument(&call, "att")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.resolved_allowlist_user_ids",
        |call| {
            let me = Live::argument(&call, "self");
            me.other("builtins:set")
                .part_of("", [me.given("self._username_resolved_ids")])
                .await
                .map(|ids| json!(ids))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_config_readers:_read_dm_role_auth_guild",
        |call| {
            let read = Live::name(&call, "hermes_cli.config:read_raw_config");
            except(setting(&read, "discord", "dm_role_auth_guild").await).map(|value| {
                value
                    .ok()
                    .and_then(|value| whole_number(&value))
                    .filter(|guild| *guild > 0)
            })
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_config_readers:_read_discord_prompt_timeout",
        |call| {
            let read = Live::name(&call, "hermes_cli.config:read_raw_config");
            async {
                const FILE: &str = "plugins.platforms.discord.adapter_config_readers:";
                let value = except(setting(&read, "approvals", "discord_prompt_timeout").await)?;
                let Some(seconds) = value.ok().and_then(|value| whole_number(&value)) else {
                    return read
                        .other(&format!("{FILE}_DISCORD_PROMPT_TIMEOUT_DEFAULT"))
                        .field("")
                        .await;
                };
                let least: i64 = read
                    .other(&format!("{FILE}_DISCORD_PROMPT_TIMEOUT_MIN"))
                    .field("")
                    .await?;
                let most: i64 = read
                    .other(&format!("{FILE}_DISCORD_PROMPT_TIMEOUT_MAX"))
                    .field("")
                    .await?;
                Step::Ok(seconds.min(most).max(least))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_config_readers:_resolve_exec_approval_admin_gate",
        |call| {
            let extra: Value = call.get("config_extra")?;
            let none = json!(Set::<String> {
                items: Vec::new(),
                is_frozen: false
            });
            let set = dict(&extra).and_then(|extra| extra.get("require_admin_for_exec_approval"));
            if !set.is_some_and(|set| is_open(&str_of(set))) {
                return Some(json!({"$tuple": [false, none]}).into());
            }
            let ids = dict(&extra).and_then(|extra| extra.get("allow_admin_from"));
            let read = Live::name(&call, "gateway.slash_access:_coerce_id_list");
            let ids = async {
                read.other("builtins:set")
                    .part_of("", [read.part_of("", [ids]).await?])
                    .await
            };
            // Without a list of admins nobody may press the button.
            except(ids.await)
                .map(|ids| json!({"$tuple": [true, ids.map_or(none, |ids| json!(ids))]}))
        }
    ),
];

const YES: [&str; 4] = ["true", "1", "yes", "on"];

/// Whether a setting opens the bot for all people. `on` does not count.
fn is_open(text: &str) -> bool {
    ["true", "1", "yes"].contains(&strip(text).to_lowercase().as_str())
}

/// A variable of the profile that the bot runs for.
pub(super) async fn variable(me: &Live<'_>, name: &str, default: &str) -> Step<String> {
    me.function(&format!("{HERE}_scoped_gate_env"), (name, default))
        .await
}

/// A yes or no of the owner.
async fn switch(
    me: &Live<'_>,
    key: &str,
    variable: &str,
    default: &str,
    is_yes: bool,
) -> Step<bool> {
    let extra: Option<Value> = me.known_field("config.extra").await?;
    let own: Option<Map<String, Value>> = extra.as_ref().and_then(dict).map(|extra| {
        extra
            .get(key)
            .map(|value| (key.to_owned(), value.clone()))
            .into_iter()
            .collect()
    });
    let read = format!("{HERE}_extra_or_secret");
    let value: Value = me
        .function(&read, (own, key, variable, Value::Null))
        .await?;
    Ok(match value {
        Value::Bool(value) => value,
        value => {
            let text = if value.is_null() {
                default.to_owned()
            } else {
                str_of(&value)
            };
            let text = strip(&text).to_lowercase();
            if is_yes {
                YES.contains(&text.as_str())
            } else {
                !["false", "0", "no", "off"].contains(&text.as_str())
            }
        }
    })
}

/// The people that a message of the bot can ping. Without this, a text of the model with `@everyone` pings the server.
async fn mentions<'a>(discord: &Live<'a>, extra: Option<&Value>) -> Step<Option<Live<'a>>> {
    if !discord
        .other(&format!("{HERE}DISCORD_AVAILABLE"))
        .is_true()
        .await?
    {
        return Ok(None);
    }
    let own = extra
        .and_then(dict)
        .and_then(|extra| extra.get("allow_mentions"))
        .and_then(dict);
    let own = own.cloned().unwrap_or_default();
    let mut named = Map::new();
    for (key, default) in [
        ("everyone", false),
        ("roles", false),
        ("users", true),
        ("replied_user", true),
    ] {
        let variable = format!("DISCORD_ALLOW_MENTION_{}", key.to_uppercase());
        let read = format!("{HERE}_extra_or_secret");
        let value: Value = discord
            .function(&read, (&own, key, variable, Value::Null))
            .await?;
        let is_on = match value {
            Value::Null => default,
            Value::Bool(value) => value,
            value => YES.contains(&strip(&str_of(&value)).to_lowercase().as_str()),
        };
        named.insert(key.to_owned(), is_on.into());
    }
    discord
        .part_of_named("AllowedMentions", (), named.into())
        .await
        .map(Some)
}

/// The most bytes of one file. 0 has no limit.
async fn most_bytes(me: &Live<'_>) -> Step<i64> {
    const USUAL: i64 = 32 * 1024 * 1024;
    let mut set: Value = me
        .call("config.extra.get", ["max_attachment_bytes"])
        .await?;
    if set.is_null() {
        set = variable(me, "DISCORD_MAX_ATTACHMENT_BYTES", "")
            .await?
            .into();
    }
    if set.as_str().is_some_and(str::is_empty) {
        return Ok(USUAL);
    }
    Ok(whole_number(&set).map_or_else(
        || {
            tracing::warn!(
                "[Discord] Invalid max_attachment_bytes value {}, falling back to 32 MiB",
                repr(&set)
            );
            USUAL
        },
        |most| most.max(0),
    ))
}

/// A variable about who may write. The bot reads these when it connects, because all profiles share the variables of the
/// program.
async fn own(me: &Live<'_>, name: &str, default: Value) -> Step<Value> {
    let kept: Option<Value> = me.known_field("_gate_env_snapshot").await?;
    if let Some(value) = kept.as_ref().and_then(dict).and_then(|kept| kept.get(name)) {
        return Ok(if is_true(value) {
            value.clone()
        } else {
            default
        });
    }
    me.function(&format!("{HERE}_scoped_gate_env"), (name, default))
        .await
}

/// A setting about who may write. `config` is a newer state of the settings, without the variables that the bot keeps.
pub(super) async fn gate(
    me: &Live<'_>,
    config: Option<&Live<'_>>,
    key: &str,
    variable: &str,
) -> Step<Value> {
    let value = match config {
        Some(_) => {
            me.function(&format!("{HERE}_scoped_gate_env"), [variable])
                .await?
        }
        None => own(me, variable, "".into()).await?,
    };
    if is_true(&value) {
        return Ok(value);
    }
    let extra: Option<Value> = match config {
        Some(config) => config.known_field("extra").await?,
        None => me.known_field("config.extra").await?,
    };
    Ok(extra
        .as_ref()
        .and_then(dict)
        .and_then(|extra| extra.get(key))
        .cloned()
        .unwrap_or_default())
}

/// The entries of a setting: a list, a text with a list in it, or a text with commas.
pub(super) fn entries(raw: &Value) -> Set<String> {
    let list = match raw {
        Value::String(text) if super::super::text::strip_start(text).starts_with('[') => {
            parse(text).ok().filter(Value::is_array)
        }
        _ => None,
    };
    let parts: Vec<String> = match list.as_ref().unwrap_or(raw) {
        Value::Null => Vec::new(),
        Value::Array(parts) => parts.iter().map(str_of).collect(),
        value => str_of(value).split(',').map(str::to_owned).collect(),
    };
    let mut items: Vec<String> = Vec::new();
    for part in parts {
        let part = strip(&part);
        if !part.is_empty() && !items.iter().any(|known| known == part) {
            items.push(part.to_owned());
        }
    }
    Set {
        items,
        is_frozen: false,
    }
}

/// A list of channels for this bot.
pub(super) async fn list(me: &Live<'_>, key: &str, variable: &str) -> Step<Set<String>> {
    gate(me, None, key, variable).await.map(|raw| entries(&raw))
}

/// The names of a channel in the settings: its number, its name with and without `#`, and those of the channel that a
/// thread is in.
pub(super) async fn keys(channel: Option<&Live<'_>>, parent: Option<String>) -> Step<Set<String>> {
    let mut keys = Set {
        items: Vec::new(),
        is_frozen: false,
    };
    let Some(channel) = channel else {
        keys.items
            .extend(parent.filter(|parent| !parent.is_empty()));
        return Ok(keys);
    };
    let values = fields(channel, &["id", "name", "parent_id"]).await?;
    let above = channel
        .known_field::<Value>("parent.name")
        .await?
        .unwrap_or_default();
    let mut add = |key: String| {
        if !keys.items.contains(&key) {
            keys.items.push(key);
        }
    };
    let add_name = |name: &Value, add: &mut dyn FnMut(String)| {
        // A channel without the field has the name `""`, and one with an empty field has the name `None`.
        let name = str_of(name);
        let name = strip(&name);
        if !name.is_empty() {
            add(name.to_owned());
            add(format!("#{name}"));
        }
    };
    if !values[0].is_null() {
        add(str_of(&values[0]));
    }
    if !values[1].is_null() {
        add_name(&values[1], &mut add);
    }
    let parent = parent
        .filter(|parent| !parent.is_empty())
        .unwrap_or_else(|| id(values.get(2)));
    if !parent.is_empty() {
        add(parent);
    }
    if !above.is_null() {
        add_name(&above, &mut add);
    }
    Ok(keys)
}

/// Whether a file with sound is a voice message that a person made in the app.
async fn is_voice(file: &Live<'_>) -> Step<bool> {
    let Some(mark) = file.child("is_voice_message").await? else {
        let values = fields(file, &["duration", "waveform"]).await?;
        return Ok(values.iter().all(|value| !value.is_null()));
    };
    if !mark.function::<bool>("builtins:callable", [&mark]).await? {
        return mark.is_true().await;
    }
    match except(
        async {
            mark.function::<bool>("builtins:bool", [mark.part_of("", ()).await?])
                .await
        }
        .await,
    )? {
        Ok(is_voice) => Ok(is_voice),
        Err(error) => {
            tracing::debug!(
                "[Discord] is_voice_message() failed for attachment: {}",
                error.text()
            );
            Ok(false)
        }
    }
}

/// A value of the settings file.
async fn setting(read: &Live<'_>, part: &str, key: &str) -> Step<Value> {
    let all: Value = read.call("", ()).await?;
    let part = dict(&all)
        .and_then(|all| all.get(part))
        .filter(|part| is_true(part));
    Ok(match part {
        // `cfg.get("discord")` of another type is an error in Hermes, which counts as no setting.
        Some(part) => dict(part)
            .and_then(|part| part.get(key))
            .cloned()
            .unwrap_or_default(),
        None => Value::Null,
    })
}
