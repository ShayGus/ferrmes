//! Keeps the list of commands at Discord the same as the list of the bot. Discord allows few changes in a minute, so the
//! bot changes only what differs, and it remembers what it did.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{HERE, fields, id, settings::variable};
use crate::gateway::{
    commands::{
        function,
        loose::{Items, dict},
        step::{Step, except, is_a, new},
    },
    python::{equal, is_true, json_dumps_compact, number, repr, sorted, str_of, whole_number},
    rules::{HermesError, Rule, live::Live, values::HermesPath},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter_command_sync:app_command_scopes",
        |call| {
            let any = Live::name(&call, "plugins.platforms.discord.adapter_command_sync:Any");
            let about = Live::optional(&call, "app_info");
            async {
                let Some(about) = about else {
                    return Ok(Value::Null);
                };
                let about = fields(
                    &about,
                    &["guild_integration_config", "user_integration_config"],
                )
                .await?;
                let [server, person] =
                    [0, 1].map(|index| about.get(index).is_some_and(|value| !value.is_null()));
                if !server && !person {
                    return Ok(Value::Null);
                }
                let kinds = any.other("discord.app_commands:AppInstallationType");
                let kinds = kinds
                    .part_of_named("", (), json!({"guild": server, "user": person}))
                    .await?;
                let places = any.other("discord.app_commands:AppCommandContext");
                let named = json!({"guild": true, "dm_channel": true, "private_channel": person});
                Step::Ok(json!({"$tuple": [kinds, places.part_of_named("", (), named).await?]}))
            }
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter_command_sync:DiscordCommandSyncMixin._canonicalize_app_command_payload",
        &[],
        |call| command(&call.get("payload")?).map(Into::into),
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter_command_sync:DiscordCommandSyncMixin._normalize_permissions",
        &[],
        |call| Some(permissions(&call.get("value")?).into()),
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter_command_sync:DiscordCommandSyncMixin._canonicalize_app_command_option",
        &[],
        |call| option(&call.get("payload")?).map(Into::into),
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter_command_sync:DiscordCommandSyncMixin._without_unmanaged_install_fields",
        &[],
        |call| {
            let now: Map<String, Value> = call.get("current")?;
            Some(Value::from(without_foreign(now, &call.get("desired")?)).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter_command_sync:DiscordCommandSyncMixin._patchable_app_command_payload",
        &[],
        |call| Some(changeable(&command(&call.get("payload")?)?).into()),
    ),
    function!(
        "plugins.platforms.discord.adapter_command_sync:DiscordCommandSyncMixin._safe_sync_slash_commands",
        |call| { change_what_differs(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._command_sync_state_path",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let home: HermesPath = me.function("hermes_constants:get_hermes_home", ()).await?;
                let path = home
                    .path
                    .join("gateway")
                    .join("discord_command_sync_state.json");
                Step::Ok(new("pathlib:Path", [path], json!({})))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._read_command_sync_state",
        |call| { known(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._write_command_sync_state",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let path = me.part_of("_command_sync_state_path", ()).await?;
                let named = json!({"indent": null, "separators": {"$tuple": [",", ":"]}});
                let write = me.other(&format!("{HERE}atomic_json_write"));
                write
                    .call_named::<()>("", (path, me.given("state")), named)
                    .await
            }
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.discord.adapter:DiscordAdapter._command_sync_state_key",
        &[],
        |call| Some(key_of(&call.get("app_id")?).into()),
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._desired_command_sync_fingerprint",
        |call| { fingerprint(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._command_sync_skip_reason",
        |call| {
            let (app, now): (Value, String) = (call.get("app_id")?, call.get("fingerprint")?);
            why_not(&Live::argument(&call, "self"), &app, &now).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._update_command_sync_entry",
        |call| {
            let (app, now): (Value, String) = (call.get("app_id")?, call.get("fingerprint")?);
            let (keeps, without): (bool, Items<String>) =
                (call.get("keep_existing")?, call.get("drop")?);
            let me = Live::argument(&call, "self");
            async {
                let time = clock(&me).await?;
                let more: Map<String, Value> = match Live::optional(&call, "fields") {
                    Some(more) => more.call("", [time]).await?,
                    None => Map::new(),
                };
                remember(
                    &me,
                    &app,
                    &now,
                    keeps.then(|| without.into_vec()),
                    (time, more),
                )
                .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_command_sync_attempt",
        |call| {
            let (app, now): (Value, String) = (call.get("app_id")?, call.get("fingerprint")?);
            let me = Live::argument(&call, "self");
            let without = ["last_success_at", "summary"].map(str::to_owned).to_vec();
            async {
                remember(
                    &me,
                    &app,
                    &now,
                    Some(without),
                    (clock(&me).await?, Map::new()),
                )
                .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_command_sync_rate_limit",
        |call| {
            let (app, now): (Value, String) = (call.get("app_id")?, call.get("fingerprint")?);
            let wait = number(&call.get("retry_after")?)?.max(1.0);
            let me = Live::argument(&call, "self");
            async {
                let time = clock(&me).await?;
                let mut more = Map::new();
                more.insert("retry_after_until".to_owned(), (time + wait).into());
                more.insert("retry_after".to_owned(), wait.into());
                remember(&me, &app, &now, Some(Vec::new()), (time, more)).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_command_sync_success",
        |call| {
            let (app, now): (Value, String) = (call.get("app_id")?, call.get("fingerprint")?);
            let summary: Value = call.get("summary")?;
            let me = Live::argument(&call, "self");
            async {
                let time = clock(&me).await?;
                let mut more = Map::new();
                more.insert("last_success_at".to_owned(), time.into());
                more.insert("summary".to_owned(), summary);
                remember(&me, &app, &now, None, (time, more)).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._extract_discord_retry_after",
        |call| { wait_of(&Live::argument(&call, "exc")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_discord_rate_limit",
        |call| { is_too_often(&Live::argument(&call, "exc")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_discord_unknown_interaction",
        |call| { is_expired(&Live::argument(&call, "exc")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._command_sync_mutation_interval_seconds",
        |call| {
            let name =
                "plugins.platforms.discord.adapter:_DISCORD_COMMAND_SYNC_MUTATION_INTERVAL_SECONDS";
            Live::name(&call, name).field::<Value>("").await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._sleep_between_command_sync_mutations",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let pause: f64 = me
                    .call("_command_sync_mutation_interval_seconds", ())
                    .await?;
                if pause > 0.0 {
                    me.function::<()>(&format!("{HERE}asyncio.sleep"), [pause])
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._get_discord_command_sync_policy",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let choice = variable(&me, "DISCORD_COMMAND_SYNC_POLICY", "safe")
                    .await?
                    .to_lowercase();
                if ["safe", "bulk", "off"].contains(&choice.as_str()) {
                    return Ok(choice);
                }
                if !choice.is_empty() {
                    let name: String = me.field("name").await?;
                    tracing::warn!(
                        "[{name}] Invalid DISCORD_COMMAND_SYNC_POLICY={}; falling back to 'safe'",
                        repr(&choice.into())
                    );
                }
                Step::Ok("safe".to_owned())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._run_post_connect_initialization",
        |call| { after_the_start(&Live::argument(&call, "self")).await }
    ),
];

/// The value of a field, and `default` for one that says nothing.
fn or(thing: &Map<String, Value>, name: &str, default: impl Into<Value>) -> Value {
    thing
        .get(name)
        .filter(|value| is_true(value))
        .cloned()
        .unwrap_or_else(|| default.into())
}

fn whole(value: &Value) -> Option<i64> {
    whole_number(value)
}

/// The numbers of a list in order. `None` for an empty list.
fn numbers(list: Option<&Value>) -> Option<Value> {
    match list.filter(|list| is_true(list)) {
        Some(list) => {
            let mut numbers: Vec<i64> =
                list.as_array()?.iter().map(whole).collect::<Option<_>>()?;
            numbers.sort_unstable();
            Some(json!(numbers))
        }
        None => Some(Value::Null),
    }
}

/// Discord gives the permissions as a text, and `discord.py` as a number.
fn permissions(value: &Value) -> Value {
    if value.is_null() {
        Value::Null
    } else {
        str_of(value).into()
    }
}

fn dicts(thing: &Map<String, Value>, name: &str) -> Option<Vec<Map<String, Value>>> {
    let list = or(thing, name, json!([]));
    Some(list.as_array()?.iter().filter_map(dict).cloned().collect())
}

/// The part of a command that the bot manages.
fn command(raw: &Map<String, Value>) -> Option<Map<String, Value>> {
    let options: Vec<_> = dicts(raw, "options")?
        .iter()
        .map(option)
        .collect::<Option<_>>()?;
    let is = |name: &str, default: bool| raw.get(name).map_or(default, is_true);
    let command = json!({
        "type": whole(&or(raw, "type", 1))?,
        "name": str_of(&or(raw, "name", "")),
        "description": str_of(&or(raw, "description", "")),
        "default_member_permissions": permissions(raw.get("default_member_permissions").unwrap_or(&Value::Null)),
        "dm_permission": is("dm_permission", true),
        "nsfw": is("nsfw", false),
        "contexts": numbers(raw.get("contexts"))?,
        "integration_types": numbers(raw.get("integration_types"))?,
        "options": options,
    });
    dict(&command).cloned()
}

fn option(raw: &Map<String, Value>) -> Option<Map<String, Value>> {
    let options: Vec<_> = dicts(raw, "options")?
        .iter()
        .map(option)
        .collect::<Option<_>>()?;
    let choices = dicts(raw, "choices")?;
    let choices = choices.iter().map(
        |choice| json!({"name": str_of(&or(choice, "name", "")), "value": choice.get("value")}),
    );
    let is = |name: &str| raw.get(name).is_some_and(is_true);
    let option = json!({
        "type": whole(&or(raw, "type", 0))?,
        "name": str_of(&or(raw, "name", "")),
        "description": str_of(&or(raw, "description", "")),
        "required": is("required"),
        "autocomplete": is("autocomplete"),
        "choices": choices.collect::<Vec<_>>(),
        "channel_types": or(raw, "channel_types", json!([])),
        "min_value": raw.get("min_value"),
        "max_value": raw.get("max_value"),
        "min_length": raw.get("min_length"),
        "max_length": raw.get("max_length"),
        "options": options,
    });
    dict(&option).cloned()
}

/// Discord adds these two fields itself. The bot compares them only when it sets them.
fn without_foreign(mut now: Map<String, Value>, wanted: &Map<String, Value>) -> Map<String, Value> {
    for name in ["contexts", "integration_types"] {
        if wanted.get(name).is_none_or(Value::is_null) {
            now.insert(name.to_owned(), Value::Null);
        }
    }
    now
}

/// The fields that Discord can change in a command that it has.
fn changeable(command: &Map<String, Value>) -> Value {
    json!({"name": command["name"], "description": command["description"], "options": command["options"]})
}

/// The number of the bot as an app.
async fn app_of(client: &Live<'_>) -> Step<Value> {
    let own: Option<Value> = client.known_field("application_id").await?;
    match own.filter(is_true) {
        Some(own) => Ok(own),
        None => Ok(client.known_field("user.id").await?.unwrap_or_default()),
    }
}

/// The kind and the name of a command. No two commands have the same.
fn key(command: &Value) -> Step<(i64, String)> {
    let command = dict(command)
        .ok_or_else(|| HermesError::new("builtins:AttributeError", "a command is no dict"))?;
    let kind = whole(&or(command, "type", 1));
    let kind = kind.ok_or_else(|| {
        HermesError::new("builtins:ValueError", "the type of a command is no number")
    })?;
    Ok((kind, str_of(&or(command, "name", "")).to_lowercase()))
}

/// The commands of the bot, as `discord.py` sends them.
async fn wanted(tree: &Live<'_>) -> Step<Vec<Value>> {
    let commands = tree.part_of("get_commands", ()).await?;
    let mut all = Vec::new();
    for index in 0..commands.length().await? {
        if let Some(command) = commands.item(index).await? {
            all.push(command.call("to_dict", [tree]).await?);
        }
    }
    Ok(all)
}

/// A list of commands with their keys. A second command with the same key takes the place of the first.
fn with_keys(commands: Vec<Value>) -> Step<Vec<((i64, String), Value)>> {
    let mut all: Vec<((i64, String), Value)> = Vec::new();
    for command in commands {
        let key = key(&command)?;
        match all.iter_mut().find(|(known, _)| *known == key) {
            Some((_, known)) => *known = command,
            None => all.push((key, command)),
        }
    }
    Ok(all)
}

async fn change_what_differs(me: &Live<'_>) -> Step<Value> {
    let mut count = json!({"total": 0, "unchanged": 0, "updated": 0, "recreated": 0, "created": 0, "deleted": 0});
    let client = match me.child("_client").await? {
        Some(client) if client.is_true().await? => client,
        _ => return Ok(count),
    };
    let app = app_of(&client).await?;
    if !is_true(&app) {
        let text = "Discord application ID is unavailable for slash command sync";
        return Err(HermesError::new("builtins:RuntimeError", text));
    }
    let wanted = wanted(&client.part("tree").await?).await?;
    let total = wanted.len();
    let wanted = with_keys(wanted)?;
    let http = client.part("http").await?;
    let mut known = with_keys(http.call("get_global_commands", [&app]).await?)?;
    let mut is_first = true;
    let mut change = async |method: &str, args: Vec<&Value>| {
        if !is_first {
            me.call::<IgnoredAny>("_sleep_between_command_sync_mutations", ())
                .await?;
        }
        http.call::<IgnoredAny>(method, args).await?;
        is_first = false;
        Step::Ok(())
    };
    let mut add = |what: &str| count[what] = (count[what].as_u64().unwrap_or_default() + 1).into();
    // Discord refuses all commands when there are more than 100. So the old ones go first.
    let (old, rest): (Vec<_>, Vec<_>) = known
        .drain(..)
        .partition(|(key, _)| !wanted.iter().any(|(own, _)| own == key));
    known = rest;
    for (_, command) in &old {
        change("delete_global_command", vec![&app, &command["id"]]).await?;
        add("deleted");
    }
    for (key, wanted) in &wanted {
        let Some((_, now)) = known.iter().find(|(own, _)| own == key) else {
            change("upsert_global_command", vec![&app, wanted]).await?;
            add("created");
            continue;
        };
        let plain = async |command: &Value| {
            me.call::<Map<String, Value>>("_canonicalize_app_command_payload", [command])
                .await
        };
        let target = plain(wanted).await?;
        let state = without_foreign(plain(now).await?, &target);
        let target_value = Value::from(target.clone());
        if equal(&state.clone().into(), &target_value) {
            add("unchanged");
            continue;
        }
        let mut changed = state;
        changed.extend(
            me.call::<Map<String, Value>>("_patchable_app_command_payload", [wanted])
                .await?,
        );
        // A change carries only some of the fields. For another field the bot sends the whole command. Discord then
        // replaces the old one, so the command is never missing.
        if equal(&changed.into(), &target_value) {
            change("edit_global_command", vec![&app, &now["id"], wanted]).await?;
            add("updated");
        } else {
            change("upsert_global_command", vec![&app, wanted]).await?;
            add("recreated");
        }
    }
    count["total"] = total.into();
    Ok(count)
}

async fn clock(me: &Live<'_>) -> Step<f64> {
    me.function(&format!("{HERE}time.time"), ()).await
}

/// What the bot wrote about its last changes. A file that it cannot read counts as empty.
async fn known(me: &Live<'_>) -> Step<Map<String, Value>> {
    let read = async {
        let path = me.part_of("_command_sync_state_path", ()).await?;
        if !path.call::<bool>("exists", ()).await? {
            return Ok(Value::Null);
        }
        let text: String = path
            .call_named("read_text", (), json!({"encoding": "utf-8-sig"}))
            .await?;
        let problem = |_| HermesError::new("builtins:ValueError", "the file has no JSON");
        Step::Ok(crate::gateway::python::parse(&text).map_err(problem)?)
    };
    Ok(except(read.await)?
        .ok()
        .and_then(|state| dict(&state).cloned())
        .unwrap_or_default())
}

fn key_of(app: &Value) -> String {
    if is_true(app) {
        str_of(app)
    } else {
        "unknown".to_owned()
    }
}

/// A short text that changes when a command or the language changes.
async fn fingerprint(me: &Live<'_>) -> Step<String> {
    let mut commands: Vec<Map<String, Value>> = Vec::new();
    if let Some(client) = me.child("_client").await?
        && client.is_true().await?
        && let Some(tree) = client.child("tree").await?
    {
        for command in wanted(&tree).await? {
            commands.push(
                me.call("_canonicalize_app_command_payload", [command])
                    .await?,
            );
        }
    }
    let place = |command: &Map<String, Value>| {
        (
            command
                .get("type")
                .map_or(1, |kind| kind.as_i64().unwrap_or(1)),
            id(command.get("name")),
        )
    };
    commands.sort_by_key(place);
    let language: Value = me.function(&format!("{HERE}get_language"), ()).await?;
    let text = json_dumps_compact(&sorted(json!({"language": language, "commands": commands})))
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    Ok(base16ct::lower::encode_string(&Sha256::digest(text)))
}

/// Why the bot does not compare the commands now. `None` means that it does.
async fn why_not(me: &Live<'_>, app: &Value, fingerprint: &str) -> Step<Option<String>> {
    let state: Value = me.call("_read_command_sync_state", ()).await?;
    let entry = dict(&state)
        .and_then(|state| state.get(&key_of(app)))
        .and_then(dict);
    let Some(entry) = entry else { return Ok(None) };
    let now = clock(me).await?;
    let time = |name: &str| {
        let value = or(entry, name, 0);
        let problem =
            || HermesError::new("builtins:ValueError", "could not convert string to float");
        number(&value).ok_or_else(problem)
    };
    let until = time("retry_after_until")?;
    if until > now {
        let rest = (until - now).trunc().max(1.0);
        return Ok(Some(format!(
            "Discord asked us to wait before syncing slash commands; retry in {rest:.0}s"
        )));
    }
    let (done, tried) = (time("last_success_at")?, time("last_attempt_at")?);
    let is_same = entry
        .get("fingerprint")
        .is_some_and(|known| known == fingerprint);
    Ok((is_same && done != 0.0 && done >= tried)
        .then(|| "same slash-command fingerprint already synced".to_owned()))
}

/// Writes what the bot did. `keeps` has the fields of the old entry that go away. `None` starts a new entry.
async fn remember(
    me: &Live<'_>,
    app: &Value,
    fingerprint: &str,
    keeps: Option<Vec<String>>,
    (now, more): (f64, Map<String, Value>),
) -> Step<()> {
    let mut state: Map<String, Value> = me.call("_read_command_sync_state", ()).await?;
    let key = key_of(app);
    let mut entry = Map::new();
    if let Some(without) = keeps {
        entry = state.get(&key).and_then(dict).cloned().unwrap_or_default();
        for name in without {
            entry.shift_remove(&name);
        }
    }
    entry.insert("fingerprint".to_owned(), fingerprint.into());
    entry.insert("last_attempt_at".to_owned(), now.into());
    entry.extend(more);
    state.insert(key, entry.into());
    me.call("_write_command_sync_state", [state]).await
}

/// The seconds that Discord asks the bot to wait.
async fn wait_of(error: &Live<'_>) -> Step<Option<f64>> {
    let read = error.other(&format!("{HERE}parse_retry_after_seconds"));
    let seconds = async |from: &Live<'_>| read.call::<Option<f64>>("", [from]).await;
    let at_least_one = |seconds: Option<f64>| seconds.map(|seconds| seconds.max(1.0));
    if let Some(own) = error.child("retry_after").await? {
        return Ok(at_least_one(seconds(&own).await?));
    }
    let Some(headers) = error.child("response.headers").await? else {
        return Ok(None);
    };
    if !headers.is_true().await? {
        return Ok(None);
    }
    if let Some(found) = seconds(&headers).await? {
        return Ok(at_least_one(Some(found)));
    }
    let own = async {
        let value: Value = headers.call("get", ["X-RateLimit-Reset-After"]).await?;
        read.call::<Option<f64>>("", [value]).await
    };
    Ok(at_least_one(except(own.await)?.ok().flatten()))
}

/// Whether Discord refused a change because the bot sent too many.
async fn is_too_often(error: &Live<'_>) -> Step<bool> {
    let discord = error.other(&format!("{HERE}discord"));
    if error
        .other(&format!("{HERE}DISCORD_AVAILABLE"))
        .is_true()
        .await?
    {
        for name in ["RateLimited", "HTTPException"] {
            // In a test `discord` can be a stand-in that has no classes.
            let Some(class) = discord.child(name).await? else {
                continue;
            };
            if class.is_one_of(&["builtins:type"]).await?
                && error
                    .function::<bool>("builtins:isinstance", (error, &class))
                    .await?
                && (name == "RateLimited" || status(error).await? == Some(429))
            {
                return Ok(true);
            }
        }
    }
    let class: String = error.field("__class__.__name__").await?;
    let class = class.to_lowercase();
    if (class.contains("ratelimit") || class.contains("rate_limit"))
        && error.known_field::<Value>("retry_after").await?.is_some()
    {
        return Ok(true);
    }
    Ok(status_of_the_answer(error)
        .await?
        .is_some_and(|status| equal(&status, &429.into())))
}

async fn status(error: &Live<'_>) -> Step<Option<i64>> {
    let status: Option<Value> = error.known_field("status").await?;
    Ok(status.as_ref().and_then(Value::as_i64))
}

async fn status_of_the_answer(error: &Live<'_>) -> Step<Option<Value>> {
    let own: Option<Value> = error.known_field("response.status").await?;
    match own.filter(is_true) {
        Some(own) => Ok(Some(own)),
        None => error.known_field("response.status_code").await,
    }
}

/// Whether a command waited too long for its first answer. Discord then takes no answer any more.
async fn is_expired(error: &Live<'_>) -> Step<bool> {
    let mut code: Option<Value> = error.known_field("code").await?;
    if code.is_none() {
        let data: Option<Value> = error.known_field("data").await?;
        code = data
            .as_ref()
            .and_then(dict)
            .and_then(|data| data.get("code"))
            .cloned();
    }
    if code.and_then(|code| whole_number(&code)) == Some(10062) {
        return Ok(true);
    }
    let mut status: Option<Value> = error.known_field("status").await?;
    if status.is_none() {
        status = status_of_the_answer(error).await?;
    }
    if status.and_then(|status| whole_number(&status)) != Some(404) {
        return Ok(false);
    }
    let text: String = error.function("builtins:str", [error]).await?;
    Ok(text.to_lowercase().contains("unknown interaction"))
}

/// The work that can wait until the bot is online.
async fn after_the_start(me: &Live<'_>) -> Step<()> {
    let client = match me.child("_client").await? {
        Some(client) if client.is_true().await? => client,
        _ => return Ok(()),
    };
    let name: String = me.field("name").await?;
    let Err(error) = except(compare(me, &client, &name).await)? else {
        return Ok(());
    };
    if is_a(me, &error, &["builtins:TimeoutError"]).await? {
        tracing::warn!(
            "[{name}] Slash command sync timed out — Discord rate-limit bucket \
             may be saturated; will retry on next reconnect"
        );
    } else {
        tracing::warn!("[{name}] Slash command sync failed: {}", error.text());
    }
    Ok(())
}

/// `asyncio.wait_for(client.method(), timeout)`.
async fn at_most<'a>(thing: &Live<'a>, method: &str, seconds: u32) -> Step<Option<Live<'a>>> {
    let work = thing.later(method, ()).await?;
    thing
        .other("asyncio:wait_for")
        .make_named("", [work], json!({"timeout": seconds}))
        .await
}

async fn compare(me: &Live<'_>, client: &Live<'_>, name: &str) -> Step<()> {
    let policy: String = me.call("_get_discord_command_sync_policy", ()).await?;
    if policy == "off" {
        tracing::info!("[{name}] Skipping Discord slash command sync (policy=off)");
        return Ok(());
    }
    let about = except(at_most(client, "application_info", 15).await)?.unwrap_or_else(|_| {
        tracing::warn!("[{name}] Could not refresh Discord application info");
        None
    });
    // The bot can have a new connection by now. That one does the work itself.
    let is_same = match me.child("_client").await? {
        Some(now) => now.same(client).await?,
        None => false,
    };
    if !is_same {
        return Ok(());
    }
    if let Some(about) = about
        && about.is_true().await?
    {
        me.set("_app_info", about).await?;
    }
    let about = match me.child("_app_info").await? {
        Some(about) if about.is_true().await? => Some(about),
        _ => client.child("application").await?,
    };
    if let Some(scopes) = me
        .other(&format!("{HERE}app_command_scopes"))
        .make("", [about])
        .await?
    {
        let tree = client.part("tree").await?;
        tree.set("allowed_installs", scopes.item(0).await?).await?;
        tree.set("allowed_contexts", scopes.item(1).await?).await?;
    }
    if policy == "bulk" {
        let all = at_most(&client.part("tree").await?, "sync", 30).await?;
        let count = match all {
            Some(all) => all.length().await?,
            None => 0,
        };
        tracing::info!("[{name}] Synced {count} slash command(s) via bulk tree sync");
        return Ok(());
    }
    let app = app_of(client).await?;
    let fingerprint: String = me.call("_desired_command_sync_fingerprint", ()).await?;
    if let Some(reason) = me
        .call::<Option<String>>("_command_sync_skip_reason", (&app, &fingerprint))
        .await?
    {
        tracing::info!("[{name}] Skipping Discord slash command sync: {reason}");
        return Ok(());
    }
    me.call::<()>("_record_command_sync_attempt", (&app, &fingerprint))
        .await?;
    let done = {
        let limit = Limit::set(client).await?;
        // The list has few changes in a minute, and `discord.py` could wait for a very long time.
        let done = at_most(me, "_safe_sync_slash_commands", 600).await;
        limit.put_back().await?;
        done
    };
    let summary = match except(done)? {
        Ok(summary) => summary,
        Err(error) if me.call("_is_discord_rate_limit", [&error]).await? => {
            let wait: Option<f64> = me.call("_extract_discord_retry_after", [&error]).await?;
            let wait = wait.unwrap_or(LONGEST_WAIT);
            me.call::<()>(
                "_record_command_sync_rate_limit",
                (&app, &fingerprint, wait),
            )
            .await?;
            tracing::warn!(
                "[{name}] Discord rate-limited slash command sync; retrying after {wait:.0}s"
            );
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    me.call::<()>(
        "_record_command_sync_success",
        (&app, &fingerprint, &summary),
    )
    .await?;
    let summary: Value = match summary {
        Some(summary) => summary.field("").await?,
        None => Value::Null,
    };
    tracing::info!(
        "[{name}] Safely reconciled {} slash command(s): unchanged={} updated={} recreated={} created={} deleted={}",
        summary["total"],
        summary["unchanged"],
        summary["updated"],
        summary["recreated"],
        summary["created"],
        summary["deleted"]
    );
    Ok(())
}

/// The longest time in seconds that `discord.py` waits by itself while the bot changes its commands.
const LONGEST_WAIT: f64 = 30.0;

/// The time that `discord.py` waits when Discord refuses a change.
struct Limit<'a> {
    http: Option<Live<'a>>,
    before: Value,
}

impl<'a> Limit<'a> {
    async fn set(client: &Live<'a>) -> Step<Self> {
        const NAME: &str = "max_ratelimit_timeout";
        let http = client.child("http").await?;
        let Some(http) = http else {
            return Ok(Self {
                http: None,
                before: Value::Null,
            });
        };
        if !http
            .function::<bool>("builtins:hasattr", (&http, NAME))
            .await?
        {
            return Ok(Self {
                http: None,
                before: Value::Null,
            });
        }
        let before = http.field(NAME).await?;
        http.set(NAME, LONGEST_WAIT).await?;
        Ok(Self {
            http: Some(http),
            before,
        })
    }

    async fn put_back(self) -> Step<()> {
        match self.http {
            Some(http) => http.set("max_ratelimit_timeout", self.before).await,
            None => Ok(()),
        }
    }
}
