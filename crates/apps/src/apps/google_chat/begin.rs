//! The start of the bot in Google Chat: its fields, its entry in the list of the chat apps, the libraries of Google and
//! the key of the account.

use serde_json::{Map, Value, json};

use super::HERE;
use crate::{
    apps::{
        kit::{begin, fill, settings_of},
        text::text_of,
    },
    commands::step::{Step, except, is_a, new},
    python::{is_space, is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.google_chat.adapter:_load_google_modules",
        |call| async {
            let any = Live::name(call, "plugins.platforms.google_chat.adapter:__dict__");
            load_libraries(&any).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:check_google_chat_requirements",
        |call| async {
            let load = Live::name(
                call,
                "plugins.platforms.google_chat.adapter:_load_google_modules",
            );
            load.call::<bool>("", ()).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:ensure_google_chat_deps",
        |call| async {
            let any = Live::name(call, "plugins.platforms.google_chat.adapter:__dict__");
            install_libraries(&any).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_SACredentialError.__init__",
        |call| async {
            let me = Live::argument(call, "self");
            me.function::<()>("builtins:Exception.__init__", (&me, me.given("kind")))
                .await?;
            me.set("kind", me.given("kind")).await?;
            me.set("detail", me.given("detail")).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_load_sa_credentials_from",
        |call, sa_value: Value| async {
            let any = Live::name(call, "plugins.platforms.google_chat.adapter:__dict__");
            key(&any, &sa_value).await.map(|key| json!(key))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._load_sa_credentials",
        |call| async {
            own_key(&Live::argument(call, "self"))
                .await
                .map(|key| json!(key))
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:_ThreadCountStore.__init__",
        |call| async {
            let me = Live::argument(call, "self");
            fill(&me, json!({"_path": me.given("path"), "_counts": {}})).await
        }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.__init__",
        |call| async { begin_adapter(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.google_chat.adapter:register",
        |call| async {
            let context = Live::argument(call, "ctx");
            let own = |name: &str| context.other(&format!("{HERE}{name}"));
            let about = json!({
                "name": "google_chat",
                "dashboard_description": "Connect Hermes to Google Chat via Cloud Pub/Sub.",
                "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/google_chat",
                "label": "Google Chat",
                "adapter_factory": own("GoogleChatAdapter"),
                "check_fn": own("_check_for_registry"),
                "ensure_deps_fn": own("ensure_google_chat_deps"),
                "validate_config": own("_validate_config"),
                "is_connected": own("_is_connected"),
                "required_env": ["GOOGLE_CHAT_SERVICE_ACCOUNT_JSON"],
                "install_hint": "Run `hermes setup` to install Google Chat support.",
                "setup_fn": own("interactive_setup"),
                "env_enablement_fn": own("_env_enablement"),
                "cron_deliver_env_var": "GOOGLE_CHAT_HOME_CHANNEL",
                "standalone_sender_fn": own("_standalone_send"),
                "allowed_users_env": "GOOGLE_CHAT_ALLOWED_USERS",
                "allow_all_env": "GOOGLE_CHAT_ALLOW_ALL_USERS",
                "max_message_length": 4000,
                "emoji": "💬",
                "allow_update_command": true,
                "platform_hint": HINT,
            });
            context
                .call_named::<()>("register_platform", (), about)
                .await
        }
    ),
];

/// What the agent knows about this chat app.
const HINT: &str = "You are on Google Chat. Limited markdown subset is rendered: *bold*, _italic_, ~strike~, `code`. \
     No headings or lists. Message size limit: 4000 characters; longer responses are split across multiple messages. \
     You are in a space (DM or group). Images render inline; audio, video, and document attachments render as download \
     cards (no native voice/video UI). To send files, include MEDIA:/absolute/path/to/file in your response. Native file \
     attachments require the user to run /setup-files once in their own DM — until they do, file requests fall back to a \
     text notice with the host path. Do NOT generate interactive Card v2 buttons — Google Chat interactivity is not yet \
     supported by this gateway; ask for typed confirmations instead. While you are generating a response, a 'Hermes is \
     thinking…' marker message appears in the space and is deleted once your response is ready. You do NOT have access \
     to Google Chat-specific APIs — you cannot search space history, list space members, or manage spaces. Do not \
     promise to perform these actions; explain that you can only read messages sent directly to you and respond in the \
     same space/thread.";

/// The names in the module of the adapter that the libraries of Google give.
const LIBRARIES: [(&str, &str, Option<&str>); 8] = [
    ("httplib2", "httplib2", None),
    ("pubsub_v1", "google.cloud.pubsub_v1", None),
    ("gax_exceptions", "google.api_core.exceptions", None),
    ("service_account", "google.oauth2.service_account", None),
    (
        "AuthorizedHttp",
        "google_auth_httplib2",
        Some("AuthorizedHttp"),
    ),
    ("build_service", "googleapiclient.discovery", Some("build")),
    ("HttpError", "googleapiclient.errors", Some("HttpError")),
    (
        "MediaFileUpload",
        "googleapiclient.http",
        Some("MediaFileUpload"),
    ),
];

/// Loads the libraries of Google one time. `module` has the names of the module of the adapter.
async fn load_libraries(module: &Live<'_>) -> Step<bool> {
    let own = |name: &str| module.other(&format!("{HERE}{name}"));
    if own("_google_modules_loaded").field("").await? {
        return own("GOOGLE_CHAT_AVAILABLE").field("").await;
    }
    module.put("", "_google_modules_loaded", true).await?;
    let mut loaded = Map::new();
    for (name, library, part) in LIBRARIES {
        let found = async {
            let import = format!("{HERE}importlib.import_module");
            let library = module.other(&import).part_of("", [library]).await?;
            match part {
                Some(part) => library.part(part).await,
                None => Ok(library),
            }
        };
        match found.await {
            Ok(found) => {
                loaded.insert(name.to_owned(), json!(found));
            }
            Err(error) if is_a(module, &error, &["builtins:ImportError"]).await? => {
                module.put("", "GOOGLE_CHAT_AVAILABLE", false).await?;
                return Ok(false);
            }
            Err(error) => return Err(error),
        }
    }
    loaded.insert("GOOGLE_CHAT_AVAILABLE".to_owned(), true.into());
    module.call::<()>("update", [loaded]).await?;
    Ok(true)
}

/// Installs the libraries of Google. Both parts get their order before an error goes on, because an installation says
/// with an error that Hermes must start again.
async fn install_libraries(module: &Live<'_>) -> Step<bool> {
    let is_there = module.other(&format!("{HERE}GOOGLE_CHAT_AVAILABLE"));
    if is_there.field("").await? {
        return Ok(true);
    }
    let mut first = None;
    for extra in ["google", "google-chat"] {
        match module.function::<Value>("pm:ensure_import", [extra]).await {
            Err(error) if is_a(module, &error, &["pm:InstallError"]).await? => {
                first.get_or_insert(error);
            }
            done => {
                done?;
            }
        }
    }
    if let Some(error) = first {
        return Err(error);
    }
    module.put("", "_google_modules_loaded", false).await?;
    module
        .function(&format!("{HERE}_load_google_modules"), ())
        .await
}

/// Why there is no key of the account. `kind` is the name of the reason, and `why` is the error behind it.
async fn no_key(any: &Live<'_>, kind: &str, why: Option<&HermesError>) -> Step<HermesError> {
    let class = format!("{HERE}_SACredentialError");
    let error = any.other(&class).part_of("", (kind, why)).await?;
    let error = HermesError::made(&class, &error);
    Ok(match why {
        Some(why) => error.because(why),
        None => error,
    })
}

/// The key of the account: from the text of the setting, from the file at this place, or from the machine.
async fn key<'a>(any: &Live<'a>, setting: &Value) -> Step<Live<'a>> {
    let scopes = any.other(&format!("{HERE}_CHAT_SCOPES"));
    if is_true(setting) {
        let text = str_of(setting);
        let is_text = text.trim_start_matches(is_space).starts_with('{');
        let named = json!({"encoding": "utf-8-sig"});
        let known = if is_text {
            any.other("json:loads").part_of("", [&text]).await
        } else if !any.function::<bool>("os.path:exists", [&text]).await? {
            return Err(no_key(any, "not_found", None).await?);
        } else {
            let open = any.other("builtins:open");
            let file = open.open("", (&text, "r"), named).await?;
            let known = async {
                let load = any.other("json:load");
                load.part_of("", [file.object()?]).await
            };
            let known = known.await;
            file.leave(known).await
        };
        let known = match known {
            Err(error) if is_a(any, &error, &["json:JSONDecodeError"]).await? => {
                let kind = if is_text {
                    "inline_invalid"
                } else {
                    "file_invalid"
                };
                return Err(no_key(any, kind, Some(&error)).await?);
            }
            known => known?,
        };
        return any
            .other(&format!(
                "{HERE}service_account.Credentials.from_service_account_info"
            ))
            .part_of_named("", [known], json!({"scopes": scopes}))
            .await;
    }
    let is_foreign = format!("{HERE}_adc_would_borrow_foreign_credentials");
    if any.function(&is_foreign, ()).await? {
        return Err(no_key(any, "adc_foreign", None).await?);
    }
    let import = any.other("importlib:import_module");
    let library = match import.part_of("", ["google.auth"]).await {
        Err(error) if is_a(any, &error, &["builtins:ImportError"]).await? => {
            return Err(no_key(any, "adc_no_auth", None).await?);
        }
        library => library?,
    };
    let found = async {
        let found = library
            .part_of_named("default", (), json!({"scopes": scopes}))
            .await?;
        found.part_of("__getitem__", [0]).await
    };
    match except(found.await)? {
        Ok(key) => Ok(key),
        Err(error) => Err(no_key(any, "adc_failed", Some(&error)).await?),
    }
}

/// The key that this bot uses. An error has the words for the log.
async fn own_key<'a>(me: &Live<'a>) -> Step<Live<'a>> {
    let mut place: Value = me
        .call("config.extra.get", ["service_account_json"])
        .await?;
    if !is_true(&place) {
        let name = "GOOGLE_APPLICATION_CREDENTIALS";
        place = me
            .function(&format!("{HERE}_get_scoped_secret"), [name])
            .await?;
    }
    let load = me.other(&format!("{HERE}_load_sa_credentials_from"));
    let class = format!("{HERE}_SACredentialError");
    let key = match load.part_of("", [&place]).await {
        Err(error) if is_a(me, &error, &[&class]).await? => {
            let kind = str_of(error.field("kind"));
            let (text, why) = words(me, "_SA_ERROR_MESSAGES", &error, None).await?;
            let class = if kind == "not_found" {
                "builtins:FileNotFoundError"
            } else {
                "builtins:ValueError"
            };
            let shown = HermesError::new(class, text);
            return Err(match why {
                Some(why) if kind != "not_found" => shown.because(&why),
                _ => shown,
            });
        }
        key => key?,
    };
    if !is_true(&place) {
        tracing::info!("[GoogleChat] No SA JSON configured; using Application Default Credentials");
    }
    Ok(key)
}

/// The text for an error of [`no_key`] from a table of the module, and the error behind it.
pub(super) async fn words(
    any: &Live<'_>,
    table: &str,
    error: &HermesError,
    place: Option<&Value>,
) -> Step<(String, Option<HermesError>)> {
    let table = any.other(&format!("{HERE}{table}"));
    let text = table.part_of("__getitem__", [error.field("kind")]).await?;
    let why = error.field("detail").clone();
    let mut named = json!({"exc": why});
    if let Some(place) = place {
        named["path"] = place.clone();
    }
    let text = text.call_named("format", (), named).await?;
    Ok((text, serde_json::from_value(why).ok()))
}

async fn begin_adapter(bot: &Live<'_>) -> Step<()> {
    let own = |name: &str| bot.other(&format!("{HERE}{name}"));
    let app = new("gateway.config:Platform", ["google_chat"], json!({}));
    begin(bot, app).await?;
    // Some functions run before the bot connects, and they need the classes of Google.
    own("_load_google_modules").call::<Value>("", ()).await?;
    let mut fields = Map::new();
    for name in [
        "_subscriber",
        "_chat_api",
        "_credentials",
        "_streaming_pull_future",
        "_project_id",
        "_subscription_path",
        // The number of the bot, such as `users/123`.
        "_bot_user_id",
        "_supervisor_task",
        "_loop",
        // The profile of the bot. The new messages come in threads that do not know it.
        "_scope_ctx",
        // The login that all people of an old setup share.
        "_user_chat_api",
        "_user_credentials",
    ] {
        fields.insert(name.to_owned(), Value::Null);
    }
    for name in [
        "_user_creds_by_email",
        "_user_chat_api_by_email",
        "_last_sender_by_chat",
        "_typing_messages",
        "_clarify_state",
        "_rate_limit_hits",
        // A private chat gets a new thread for each message, but the person sees one talk.
        "_last_inbound_thread",
        "_typing_card_inflight",
        "_orphan_typing_messages",
    ] {
        fields.insert(name.to_owned(), json!({}));
    }
    let home = bot
        .other("hermes_constants:get_hermes_home")
        .part_of("", ())
        .await?;
    let counts = home
        .part_of("__truediv__", ["google_chat_thread_counts.json"])
        .await?;
    let counts = own("_ThreadCountStore").part_of("", [counts]).await?;
    fields.extend([
        (
            "_dedup".to_owned(),
            json!(own("MessageDeduplicator").part_of("", ()).await?),
        ),
        ("_shutting_down".to_owned(), false.into()),
        ("_thread_count_store".to_owned(), json!(counts)),
    ]);
    fill(bot, fields.into()).await?;

    // The threads of the new messages do not know the settings of the profile, so the bot reads them now.
    let (settings, extra) = settings_of(bot).await?;
    let secret = own("_get_scoped_secret");
    let number = async |key: &str, name: &str, usual: i64| -> Step<Value> {
        bot.call("_int_setting", (&settings, key, name, usual))
            .await
    };
    let text = async |key: &str, name: &str, usual: Option<&str>| -> Step<String> {
        let args = json!([settings, key, name]);
        let named = usual.map_or_else(|| json!({}), |usual| json!({"fallback": usual}));
        bot.call_named("_str_setting", args, named).await
    };
    let mut rooms = extra.get("bootstrap_spaces").cloned().unwrap_or_default();
    if !is_true(&rooms) {
        rooms = secret
            .call("", ("GOOGLE_CHAT_BOOTSTRAP_SPACES", ""))
            .await?;
    }
    let is_raw = match extra.get("debug_raw") {
        Some(is_raw) if is_true(is_raw) => true,
        _ => is_true(&secret.call("", ["GOOGLE_CHAT_DEBUG_RAW"]).await?),
    };
    let address = text("http_events_url", "GOOGLE_CHAT_HTTP_EVENTS_URL", None).await?;
    let more = json!({
        "_max_messages": number("max_messages", "GOOGLE_CHAT_MAX_MESSAGES", 1).await?,
        "_max_bytes": number("max_bytes", "GOOGLE_CHAT_MAX_BYTES", 16 * 1024 * 1024).await?,
        "_bootstrap_spaces": strip(&text_of(Some(&rooms))),
        "_debug_raw": is_raw,
        "_http_events_audience":
            text("http_events_audience", "GOOGLE_CHAT_HTTP_EVENTS_AUDIENCE", Some(&address)).await?,
        "_http_events_service_account_email": text(
            "http_events_service_account_email", "GOOGLE_CHAT_HTTP_EVENTS_SERVICE_ACCOUNT_EMAIL", None,
        ).await?.to_lowercase(),
        "_http_events_url": address,
    });
    fill(bot, more).await
}
