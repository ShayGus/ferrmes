//! The start of the bot for Teams: the library of Microsoft, its entry in the list of the chat apps, its fields and its
//! login.

use std::time::Duration;

use serde_json::{Map, Value, json};

use super::HERE;
use crate::{
    apps::kit::{begin, fill, settings_of},
    commands::{
        function,
        step::{Step, is_a, lock, new},
    },
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Tuple,
    },
};

/// Loads the library of Microsoft.
const IMPORT: &str = "plugins.platforms.teams.adapter:check_teams_requirements.<locals>._import";
/// Reads no file with variables.
const READ_NOTHING: &str =
    "plugins.platforms.teams.adapter:_suppress_third_party_dotenv.<locals>.<lambda>";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.teams.adapter:_probe_teams_sdk_available",
        |call| {
            has_library(&Live::name(
                &call,
                "plugins.platforms.teams.adapter:importlib.util.find_spec",
            ))
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:check_teams_requirements",
        |call| {
            let any = Live::name(&call, "pm.extras:ensure_and_bind");
            async {
                let app = any.other(&format!("{HERE}App")).child("").await?;
                let has_web = any.other(&format!("{HERE}AIOHTTP_AVAILABLE"));
                if app.is_some() && has_web.is_true().await? {
                    return Ok(json!(true));
                }
                let load = any.callback(IMPORT, json!({}), &[]).await?;
                let names = any.other(&format!("{HERE}__dict__"));
                any.call("", ("teams", load, names)).await
            }
            .await
        }
    ),
    function!(IMPORT, |call| {
        load(&Live::name(
            &call,
            "plugins.platforms.teams.adapter:importlib.import_module",
        ))
        .await
    }),
    function!(
        "plugins.platforms.teams.adapter:_suppress_third_party_dotenv",
        |call| {
            async {
                let import = Live::name(&call, "importlib:import_module");
                let reader = match import.part_of("", ["dotenv"]).await {
                    Err(error) if is_a(&import, &error, &["builtins:ImportError"]).await? => None,
                    reader => Some(reader?),
                };
                let usual = match &reader {
                    Some(reader) => reader.child("load_dotenv").await?,
                    None => None,
                };
                let (Some(reader), Some(usual)) = (reader, usual) else {
                    return call.give::<Value>(()).await.map(drop);
                };
                let nothing = import.callback(READ_NOTHING, json!({}), &["*args"]).await?;
                reader.set("load_dotenv", nothing).await?;
                let done = call.give::<Value>(()).await;
                reader.set("load_dotenv", usual).await?;
                done.map(drop)
            }
            .await
        }
    ),
    plain!(READ_NOTHING, &[], || false),
    plain!(
        "plugins.platforms.teams.adapter:_install_hint",
        &[],
        || "Teams SDK missing — run `hermes setup`, configure Teams, then restart the gateway"
    ),
    function!("plugins.platforms.teams.adapter:register", |call| {
        plug_in(&Live::argument(&call, "ctx")).await
    }),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter.__init__",
        |call| { begin_adapter(&Live::argument(&call, "self")).await }
    ),
    function!("plugins.platforms.teams.adapter:_credentials", |call| {
        login(&Live::argument(&call, "config")).await
    }),
    plain!(
        "plugins.platforms.teams.adapter:_bf_token_request",
        &[],
        |call, tenant_id: Value, client_id: Value, client_secret: Value| {
            let form = json!({
                "grant_type": "client_credentials", "client_id": client_id, "client_secret": client_secret,
                "scope": "https://api.botframework.com/.default",
            });
            let tenant = str_of(&tenant_id);
            json!({"$tuple": [
                format!("https://login.microsoftonline.com/{tenant}/oauth2/v2.0/token"),
                form,
            ]})
        }
    ),
    flow!(
        "plugins.platforms.teams.adapter:TeamsAdapter._get_botframework_token",
        |call| async {
            let me = Live::argument(call, "self");
            let lock = lock(&me, "_bf_token_lock").await?;
            lock.hold("", token(&me)).await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:_key_lookup_retry_after",
        |call| {
            let lock = Live::name(&call, "plugins.platforms.teams.adapter:_jwks_miss_lock");
            lock.hold("", wait_for_key(&lock)).await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:_check_key_lookup",
        |call| {
            let ask = Live::name(
                &call,
                "plugins.platforms.teams.adapter:_key_lookup_retry_after",
            );
            async {
                let wait: u64 = ask.call("", ()).await?;
                if wait > 0 {
                    let request = ask.other(&format!("{HERE}_webhook_admission"));
                    if let Some(request) = request.make("get", ()).await? {
                        request.set("retry_after", wait).await?;
                    }
                }
                Step::Ok(wait == 0)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            let fields = json!({
                "_platform_config": me.given("platform_config"),
                "_graph_client": me.given("graph_client"),
                "_transport": me.given("transport"),
                "_graph_client_factory": me.given("graph_client_factory"),
            });
            fill(&me, fields).await
        }
    ),
];

/// What the agent knows about this chat app.
const HINT: &str = "You are chatting via Microsoft Teams. Teams renders a subset of markdown — bold (**text**), \
     italic (*text*), and inline code (`code`) work, but complex tables or raw HTML do not. Keep responses clear and \
     professional.";

/// Whether the library of Microsoft is there. This does not load it, because it reads a file with variables then.
async fn has_library(find: &Live<'_>) -> Step<bool> {
    let look = async {
        for module in ["microsoft_teams", "microsoft_teams.apps"] {
            if find.make("", [module]).await?.is_none() {
                return Ok(false);
            }
        }
        Step::Ok(true)
    };
    match look.await {
        Err(error)
            if is_a(
                find,
                &error,
                &["builtins:ValueError", "builtins:ImportError"],
            )
            .await? =>
        {
            let loaded = find.other(&format!("{HERE}sys.modules"));
            loaded.call("__contains__", ["microsoft_teams.apps"]).await
        }
        found => found,
    }
}

/// The names of the library for the module of the adapter.
async fn load(import: &Live<'_>) -> Step<Value> {
    let mut names = Map::new();
    let web = import.part_of("", ["aiohttp.web"]).await?;
    names.insert("web".to_owned(), json!(web));
    names.insert("AIOHTTP_AVAILABLE".to_owned(), true.into());
    let wanted = import.other(&format!("{HERE}_SDK_IMPORTS"));
    let wanted: Map<String, Value> = wanted.field("").await?;
    let find = async {
        for (module, parts) in wanted {
            let library = import.part_of("", [&module]).await?;
            for part in parts["$tuple"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                let found = match library.part(part).await {
                    Err(error) if is_a(import, &error, &["builtins:AttributeError"]).await? => {
                        let text = format!("cannot import name '{part}' from '{module}'");
                        return Err(HermesError::new("builtins:ImportError", text).because(&error));
                    }
                    found => found?,
                };
                names.insert(part.to_owned(), json!(found));
            }
        }
        names.insert("TEAMS_SDK_AVAILABLE".to_owned(), true.into());
        Step::Ok(names.into())
    };
    let quiet = import.other(&format!("{HERE}_suppress_third_party_dotenv"));
    quiet.within("", (), find).await
}

async fn plug_in(context: &Live<'_>) -> Step<()> {
    let own = |name: &str| context.other(&format!("{HERE}{name}"));
    let hint: Value = own("_install_hint").call("", ()).await?;
    let about = json!({
        "name": "teams",
        "label": "Microsoft Teams",
        "adapter_factory": own("TeamsAdapter"),
        "dashboard_description": "Connect Hermes to Microsoft Teams chats via the Bot Framework.",
        "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/teams",
        "check_fn": own("check_requirements"),
        "ensure_deps_fn": own("check_teams_requirements"),
        "validate_config": own("validate_config"),
        "is_connected": own("is_connected"),
        "required_env": ["TEAMS_CLIENT_ID", "TEAMS_CLIENT_SECRET", "TEAMS_TENANT_ID"],
        "install_hint": hint,
        "setup_fn": own("interactive_setup"),
        "env_enablement_fn": own("_env_enablement"),
        "cron_deliver_env_var": "TEAMS_HOME_CHANNEL",
        "standalone_sender_fn": own("_standalone_send"),
        "allowed_users_env": "TEAMS_ALLOWED_USERS",
        "allow_all_env": "TEAMS_ALLOW_ALL_USERS",
        "max_message_length": 28000,
        "emoji": "💼",
        "allow_update_command": true,
        "platform_hint": HINT,
    });
    context.call_named("register_platform", (), about).await
}

/// The number, the secret and the tenant of the bot: from its settings, or else from the variables of its profile.
async fn login(config: &Live<'_>) -> Step<Value> {
    let extra: Option<Value> = config.known_field("extra").await?;
    let extra = extra.unwrap_or_default();
    let mut parts = Vec::new();
    for (key, name) in [
        ("client_id", "TEAMS_CLIENT_ID"),
        ("client_secret", "TEAMS_CLIENT_SECRET"),
        ("tenant_id", "TEAMS_TENANT_ID"),
    ] {
        parts.push(chosen(config, &extra[key], name, "").await?);
    }
    Ok(json!({"$tuple": parts}))
}

/// `value or _get_scoped_secret(name, usual)`.
async fn chosen(any: &Live<'_>, value: &Value, name: &str, usual: &str) -> Step<Value> {
    if is_true(value) {
        return Ok(value.clone());
    }
    any.function(&format!("{HERE}_get_scoped_secret"), (name, usual))
        .await
}

async fn begin_adapter(bot: &Live<'_>) -> Step<()> {
    const PORT: u16 = 3978;
    let own = |name: &str| bot.other(&format!("{HERE}{name}"));
    let app = new("gateway.config:Platform", ["teams"], json!({}));
    begin(bot, app).await?;
    let (settings, extra) = settings_of(bot).await?;
    let extra = Value::Object(extra);
    let config = bot.given("config");
    let login: Tuple<(Value, Value, Value)> = own("_credentials").call("", [&config]).await?;
    let (id, secret, tenant) = login.items;
    let port = chosen(bot, &extra["port"], "TEAMS_PORT", &PORT.to_string()).await?;
    let port: Value = own("coerce_port").call("", (port, PORT)).await?;
    // Without a host the bot listens on all addresses, of both kinds.
    let host = chosen(bot, &extra["host"], "TEAMS_HOST", "").await?;
    let seen = own("MessageDeduplicator").part_of_named("", (), json!({"max_size": 1000}));
    let sent = own("deque").part_of_named("", (), json!({"maxlen": 500}));
    let fields = json!({
        "_extra": settings,
        "_client_id": id,
        "_client_secret": secret,
        "_tenant_id": tenant,
        // The key for files, and the time of its end.
        "_bf_token_cache": null,
        "_bf_token_lock": null,
        "_port": port,
        "_host": is_true(&host).then(|| str_of(&host)),
        "_app": null,
        "_runner": null,
        "_dedup": seen.await?,
        // How to write to each chat.
        "_conv_refs": {},
        "_require_mention": bot.call::<Value>("_parse_require_mention", [&config]).await?,
        // The own messages. An answer to one of them counts as a call of the bot.
        "_sent_ids": sent.await?,
        // The command and the reason of each question. A button has only the number, because a message has a limit.
        "_approval_previews": {},
    });
    fill(bot, fields).await
}

/// The key for the files of a chat. The bot keeps it until 5 minutes before its end.
async fn token(me: &Live<'_>) -> Step<Value> {
    let now = async || me.function::<f64>("hermes_time:deadline_clock", ()).await;
    let known: Option<Tuple<(Value, f64)>> = me.field("_bf_token_cache").await?;
    if let Some(Tuple {
        items: (token, end),
    }) = known
        && end > now().await? + 300.0
    {
        return Ok(token);
    }
    let mut login = Vec::new();
    for part in ["_tenant_id", "_client_id", "_client_secret"] {
        let part: Value = me.field(part).await?;
        if !is_true(&part) {
            let text = "Missing TEAMS_CLIENT_ID/SECRET/TENANT_ID for attachment auth";
            return Err(HermesError::new("builtins:ValueError", text));
        }
        login.push(part);
    }
    let request = format!("{HERE}_bf_token_request");
    let Tuple {
        items: (address, form),
    }: Tuple<(Value, Value)> = me.function(&request, login).await?;
    // The time counts from the request, also when the computer sleeps before the answer.
    let start = now().await?;
    let web = me.other("httpx:AsyncClient");
    let web = web.open("", (), json!({"timeout": 15.0})).await?;
    let ask = async {
        let client = web.object()?;
        let reply = client
            .part_of_named("post", [address], json!({"data": form}))
            .await?;
        reply.run("raise_for_status", ()).await?;
        reply.call::<Map<String, Value>>("json", ()).await
    };
    let answer = ask.await;
    let answer = web.leave(answer).await?;
    let time = answer
        .get("expires_in")
        .filter(|time| is_true(time))
        .cloned();
    let time: f64 = me
        .function("builtins:float", [time.unwrap_or_else(|| 3600.into())])
        .await?;
    let end = start + time;
    if now().await? >= end {
        let text = "Bot Framework token expired while it was being requested";
        return Err(HermesError::new("builtins:ValueError", text));
    }
    let token = answer.get("access_token");
    let token = token.ok_or_else(|| HermesError::new("builtins:KeyError", "access_token"))?;
    me.set("_bf_token_cache", json!({"$tuple": [token, end]}))
        .await?;
    Ok(token.clone())
}

/// How many seconds the next question about a public key has to wait. All bots of this program share the limit.
async fn wait_for_key(any: &Live<'_>) -> Step<u64> {
    const MOST: usize = 3;
    const WINDOW: f64 = 10.0;
    let asked = any.other(&format!("{HERE}_jwks_misses"));
    let now: f64 = any.function(&format!("{HERE}monotonic"), ()).await?;
    let mut count = asked.length().await?;
    while count > 0 {
        let rest = WINDOW - (now - asked.value::<f64>(0).await?);
        if rest > 0.0 {
            if count < MOST {
                break;
            }
            let rest = Duration::try_from_secs_f64(rest).unwrap_or_default();
            return Ok(rest.as_secs() + u64::from(rest.subsec_nanos() > 0));
        }
        asked.run("popleft", ()).await?;
        count -= 1;
    }
    asked.run("append", [now]).await?;
    Ok(0)
}
