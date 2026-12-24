//! The start of the bot in Matrix: its fields, its entry in the list of the chat apps, the libraries that it needs, and
//! the key to get back its encrypted rooms.

use serde_json::{Map, Value, json};

use super::{
    HERE,
    settings::{entries, is_on, variable},
};
use crate::{
    apps::kit::{begin, fill, settings_of},
    commands::{
        function,
        step::{Step, except, is_a, named},
    },
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live},
};

/// Loads the names of the library.
const IMPORT: &str = "plugins.platforms.matrix.adapter:ensure_matrix_deps.<locals>._import";
/// The place of the file for a new key.
const PLACE: &str = "MATRIX_RECOVERY_KEY_OUTPUT_FILE";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.__init__",
        |call| { begin_adapter(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.message_len_fn",
        |call| {
            let me = Live::argument(&call, "self");
            Step::Ok(json!(me.other(&format!("{HERE}_utf8_len"))))
        }
    ),
    function!("plugins.platforms.matrix.adapter:register", |call| {
        plug_in(&Live::argument(&call, "ctx")).await
    }),
    function!("plugins.platforms.matrix.adapter:_is_connected", |call| {
        has_login(&Live::argument(&call, "config")).await
    }),
    function!(
        "plugins.platforms.matrix.adapter:_check_e2ee_deps",
        |call| {
            let import = Live::name(&call, "builtins:__import__");
            async {
                let look = async {
                    for (module, name) in [
                        ("mautrix.crypto", Some("OlmMachine")),
                        ("mautrix.crypto.store.asyncpg", Some("PgCryptoStore")),
                        ("asyncpg", None),
                        ("aiosqlite", None),
                    ] {
                        let args = (module, Value::Null, Value::Null, name.as_slice());
                        let module = import.part_of("", args).await?;
                        if let Some(name) = name {
                            module.part(name).await?;
                        }
                    }
                    Step::Ok(())
                };
                match look.await {
                    Err(error) if is_missing(&import, &error).await? => Ok(false),
                    found => found.map(|()| true),
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:check_matrix_requirements",
        |call| {
            is_ready(&Live::name(
                &call,
                "plugins.platforms.matrix.adapter:_get_scoped_secret",
            ))
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:ensure_matrix_deps",
        |call| {
            let missing = Live::name(&call, "pm.extras:missing");
            async {
                // A half installation has the library, but not all that it needs.
                let is_whole = !missing.part_of("", ["matrix"]).await?.is_true().await?;
                if is_whole {
                    return Ok(true);
                }
                let load = missing.callback(IMPORT, json!({}), &[]).await?;
                let names = missing.other(&format!("{HERE}__dict__"));
                let install = missing.other("pm.extras:ensure_and_bind");
                if install.says("", ("matrix", load, names)).await? {
                    return Ok(true);
                }
                tracing::warn!(
                    "Matrix: required packages not installed or need a restart. Run `hermes pm install`, then \
                     restart Hermes."
                );
                Step::Ok(false)
            }
            .await
        }
    ),
    function!(IMPORT, |call| {
        let import = Live::name(&call, "importlib:import_module");
        async {
            let types = import.part_of("", ["mautrix.types"]).await?;
            let mut names = Map::new();
            for name in [
                "ContentURI",
                "EventID",
                "EventType",
                "PresenceState",
                "RoomCreatePreset",
                "RoomID",
                "TrustState",
                "UserID",
            ] {
                names.insert(name.to_owned(), json!(types.part(name).await?));
            }
            Step::Ok(names)
        }
        .await
    }),
    function!(
        "plugins.platforms.matrix.adapter:_scoped_recovery_key",
        |call| {
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:_get_scoped_secret");
            word(&any, "MATRIX_RECOVERY_KEY").await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_recovery_key_output_path",
        |call| {
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:_get_scoped_secret");
            async {
                let place = word(&any, PLACE).await?;
                if place.is_empty() {
                    return Ok(None);
                }
                let place = any
                    .other(&format!("{HERE}Path"))
                    .part_of("", [place])
                    .await?;
                Step::Ok(
                    place
                        .make("expanduser", ())
                        .await?
                        .map(|place| json!(place)),
                )
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_write_matrix_recovery_key_output_file",
        |call| {
            let key = Live::argument(&call, "recovery_key");
            async {
                let place = key.other(&format!("{HERE}_recovery_key_output_path"));
                let Some(place) = place.make("", ()).await? else {
                    return Ok(Value::Null);
                };
                make_folder_of(&place).await?;
                write_key(&place, &key).await?;
                Step::Ok(json!(place))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_get_matrix_recovery_key_output_target",
        |call| {
            let place = Live::name(
                &call,
                "plugins.platforms.matrix.adapter:_recovery_key_output_path",
            );
            async {
                let no = |why: &str| Ok(json!({"$tuple": [null, why]}));
                let Some(place) = place.make("", ()).await? else {
                    return no("not_configured");
                };
                if place.says("exists", ()).await? {
                    return no("exists");
                }
                if let Err(error) = except(make_folder_of(&place).await)? {
                    return no(&format!("unusable: {}", error.text()));
                }
                Step::Ok(json!({"$tuple": [place, ""]}))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_handle_generated_matrix_recovery_key",
        |call| {
            let user: Value = call.get("mxid")?;
            keep_key(&Live::argument(&call, "recovery_key"), &str_of(&user)).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:_create_matrix_session",
        |call| {
            let proxy: Option<String> = call.get("proxy_url")?;
            let any = Live::name(&call, "plugins.platforms.matrix.adapter:gateway_trust_env");
            session(&any, proxy.filter(|proxy| !proxy.is_empty())).await
        }
    ),
    function!(
        "plugins.platforms.matrix.session_proxy:_socks_connector_missing",
        |call| {
            let import = Live::name(&call, "importlib:import_module");
            async {
                match import.part_of("", ["aiohttp_socks"]).await {
                    Err(error) if is_a(&import, &error, &["builtins:ImportError"]).await? => {
                        Ok(true)
                    }
                    found => found.map(|_| false),
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter_catch_up:MatrixCatchUp.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            let none = me.other("plugins.platforms.matrix.adapter_catch_up:_NO_GRACE_SKIPS");
            async {
                let fields = json!({
                    "window": me.given("window"),
                    "_exempt": me.other("builtins:set").part_of("", ()).await?,
                    "_skips": none,
                    "_backlog_open": false,
                    "active": false,
                });
                fill(&me, fields).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:ParkedVoices.__init__",
        |call| {
            // The voice messages of each person in each room: those that wait for the name of the bot, those that the
            // bot looks at now, and the number of the last one that it took.
            let me = Live::argument(&call, "self");
            fill(
                &me,
                json!({"_parked": {}, "_inflight": {}, "_floor": {}, "_next_seq": 0}),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.voice_mention:VoiceGate.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                me.set("seq", me.given("seq")).await?;
                let done = me.other("asyncio:Event").part_of("", ()).await?;
                me.set("done", done).await
            }
            .await
        }
    ),
];

/// Whether an error says that a library or a part of it is not there.
pub(super) async fn is_missing(any: &Live<'_>, error: &HermesError) -> Step<bool> {
    is_a(
        any,
        error,
        &["builtins:ImportError", "builtins:AttributeError"],
    )
    .await
}

/// `_get_scoped_secret(name, "").strip()`.
async fn word(any: &Live<'_>, name: &str) -> Step<String> {
    let text = str_of(&variable(any, name, "").await?);
    Ok(strip(&text).to_owned())
}

/// Makes the folder for a file. A profile that is gone does not come back by this.
async fn make_folder_of(place: &Live<'_>) -> Step<()> {
    let folder = place.part("parent").await?;
    let is_of_profile = place.other(&format!("{HERE}named_profile_home"));
    if is_of_profile.make("", [&folder]).await?.is_some() {
        let make = place.other(&format!("{HERE}mkdir_under_hermes_home"));
        return make.run("", [folder]).await;
    }
    let named = json!({"parents": true, "exist_ok": true});
    folder.run_named("mkdir", (), named).await
}

/// Writes a new key to a file that only its owner can read. A file that is there already stays.
async fn write_key(place: &Live<'_>, key: &Live<'_>) -> Step<()> {
    let system = |name: &str| place.other(&format!("os:{name}"));
    let mut flags = 0;
    for flag in ["O_WRONLY", "O_CREAT", "O_EXCL"] {
        flags |= system(flag).field::<i64>("").await?;
    }
    let number: i64 = system("open").call("", (place, flags, 0o600)).await?;
    let write = async {
        let open = system("fdopen");
        let file = open
            .open("", (number, "w"), json!({"encoding": "utf-8"}))
            .await?;
        let work = async {
            let out = file.object()?;
            out.run("write", [key]).await?;
            out.run("write", ["\n"]).await
        };
        let done = work.await;
        file.leave(done).await
    };
    let done = write.await;
    if done.is_err() {
        // It is closed already when the error came from the file.
        if let Err(error) = system("close").run("", [number]).await
            && !is_a(place, &error, &["builtins:OSError"]).await?
        {
            return Err(error);
        }
    }
    done
}

/// Keeps a new key for the owner of the bot. The log never has the key.
async fn keep_key(key: &Live<'_>, user: &str) -> Step<()> {
    let write = key.other(&format!("{HERE}_write_matrix_recovery_key_output_file"));
    match except(write.make("", [key]).await)? {
        Ok(Some(place)) => {
            let place: Value = place.function("builtins:str", [&place]).await?;
            tracing::warn!(
                "Matrix: bootstrapped cross-signing for {user}. A new recovery key was written to {} with mode 0600. \
                 Move it to your secret store and set MATRIX_RECOVERY_KEY for future restarts.",
                str_of(&place)
            );
        }
        Ok(None) => tracing::warn!(
            "Matrix: bootstrapped cross-signing for {user}. A new recovery key was generated but will not be logged. \
             Set MATRIX_RECOVERY_KEY_OUTPUT_FILE to write it once with mode 0600, or configure MATRIX_RECOVERY_KEY \
             from your Matrix client before future restarts."
        ),
        Err(error) if is_a(key, &error, &["builtins:FileExistsError"]).await? => tracing::warn!(
            "Matrix: bootstrapped cross-signing for {user}. Recovery key output file already exists; refusing to \
             overwrite. Store the generated key securely and set MATRIX_RECOVERY_KEY for future restarts."
        ),
        Err(error) => tracing::warn!(
            "Matrix: bootstrapped cross-signing for {user}, but failed to write MATRIX_RECOVERY_KEY_OUTPUT_FILE: {}. \
             Store the generated key securely and set MATRIX_RECOVERY_KEY for future restarts.",
            error.text()
        ),
    }
    Ok(())
}

/// The web session of the bot. A proxy counts for all of its requests.
async fn session(any: &Live<'_>, proxy: Option<String>) -> Step<Value> {
    let session = any.other("aiohttp:ClientSession");
    let named = match &proxy {
        Some(proxy) if proxy.split("://").next().is_some_and(is_socks) => {
            let import = any.other("importlib:import_module");
            match import.part_of("", ["aiohttp_socks"]).await {
                Err(error) if is_a(any, &error, &["builtins:ImportError"]).await? => {
                    let shown: Value = any
                        .function(&format!("{HERE}safe_proxy_url_for_log"), [proxy])
                        .await?;
                    tracing::warn!(
                        "aiohttp_socks not installed — SOCKS proxy {} ignored. Run: pip install aiohttp-socks",
                        str_of(&shown)
                    );
                    json!({"trust_env": any.call::<Value>("", ()).await?})
                }
                library => {
                    let connector = library?.part("ProxyConnector").await?;
                    let named = json!({"rdns": true});
                    let connector = connector.part_of_named("from_url", [proxy], named).await?;
                    json!({"connector": connector})
                }
            }
        }
        Some(proxy) => json!({"proxy": proxy}),
        None => json!({"trust_env": any.call::<Value>("", ()).await?}),
    };
    session
        .part_of_named("", (), named)
        .await
        .map(|session| json!(session))
}

fn is_socks(kind: &str) -> bool {
    kind.to_lowercase().starts_with("socks")
}

/// Whether the owner gave a login and the libraries are there, for the setup.
async fn is_ready(any: &Live<'_>) -> Step<bool> {
    let own = |name: &str| any.other(&format!("{HERE}{name}"));
    let token = word(any, "MATRIX_ACCESS_TOKEN").await?;
    let password = word(any, "MATRIX_PASSWORD").await?;
    let server = word(any, "MATRIX_HOMESERVER").await?;
    if token.is_empty() && password.is_empty() {
        tracing::debug!("Matrix: neither MATRIX_ACCESS_TOKEN nor MATRIX_PASSWORD set");
        return Ok(false);
    }
    if server.is_empty() {
        tracing::warn!("Matrix: MATRIX_HOMESERVER not set");
        return Ok(false);
    }
    if !own("ensure_matrix_deps").says("", ()).await? {
        return Ok(false);
    }
    let mode: String = own("_resolve_e2ee_mode").call("", ()).await?;
    let hint = async || own("_E2EE_INSTALL_HINT").field::<String>("").await;
    if mode == "required" && !own("_check_e2ee_deps").says("", ()).await? {
        tracing::error!(
            "Matrix: E2EE is required but dependencies are missing. {}. Without this, encrypted rooms will not work. \
             Set MATRIX_E2EE_MODE=off to disable E2EE.",
            hint().await?
        );
        return Ok(false);
    }
    if mode == "optional" && !own("_check_e2ee_deps").says("", ()).await? {
        tracing::warn!(
            "Matrix: E2EE optional but dependencies are missing. {}",
            hint().await?
        );
    }
    Ok(true)
}

/// Whether the owner gave a server and a login.
async fn has_login(config: &Live<'_>) -> Step<bool> {
    let read = config.other("hermes_cli.gateway:get_env_value");
    let extra: Option<Value> = config.known_field("extra").await?;
    let extra = extra.unwrap_or_default();
    let mut server = extra["homeserver"].clone();
    if !is_true(&server) {
        server = read.call("", ["MATRIX_HOMESERVER"]).await?;
    }
    let mut login: Value = config.known_field("token").await?.unwrap_or_default();
    for name in ["MATRIX_ACCESS_TOKEN", "MATRIX_PASSWORD"] {
        if !is_true(&login) {
            login = read.call("", [name]).await?;
        }
    }
    let has = |value: &Value| is_true(value) && !strip(&str_of(value)).is_empty();
    Ok(has(&server) && has(&login))
}

async fn plug_in(context: &Live<'_>) -> Step<()> {
    const FOLDER: &str = "plugins.platforms.matrix";
    let own = |name: &str| context.other(&format!("{HERE}{name}"));
    let mut about =
        named(&context.other(&format!("{FOLDER}.send_targets:SEND_ENTRY_KWARGS"))).await?;
    let card = named(&context.other(&format!("{FOLDER}.dashboard_card:DASHBOARD_CARD"))).await?;
    let more = json!({
        "name": "matrix",
        "label": "Matrix",
        "adapter_factory": own("MatrixAdapter"),
        "check_fn": own("matrix_deps_present"),
        "ensure_deps_fn": own("ensure_matrix_deps"),
        "is_connected": own("_is_connected"),
        "required_env": ["MATRIX_HOMESERVER", "MATRIX_ACCESS_TOKEN"],
        "install_hint": "hermes pm install --extra matrix",
        "extra_names_fn": own("_extra_names"),
        "setup_fn": own("interactive_setup"),
        "apply_yaml_config_fn": own("_apply_yaml_config"),
        "cron_deliver_env_var": "MATRIX_HOME_ROOM",
        "allow_update_command": true,
        "display_tier": "medium",
        "standalone_sender_fn": own("_standalone_send"),
        "max_message_length": own("DEFAULT_MAX_MESSAGE_LENGTH").field::<Value>("").await?,
        "emoji": "🔐",
        "platform_hint": context.other(&format!("{FOLDER}.adapter_hint:PLATFORM_HINT")),
    });
    if let Some(about) = about.as_object_mut() {
        for part in [card, more] {
            about.extend(part.as_object().cloned().unwrap_or_default());
        }
    }
    crate::apps::kit::plug_in(context, FOLDER, about).await
}

/// The start of an adapter: where its settings are.
struct Start<'a, 'b> {
    bot: &'a Live<'b>,
    config: Live<'b>,
    settings: Live<'b>,
}

async fn begin_adapter(bot: &Live<'_>) -> Step<()> {
    let start = Start {
        bot,
        config: bot.given("config"),
        settings: bot.given("config.extra"),
    };
    begin(bot, start.own("Platform.MATRIX")).await?;
    let (_, extra) = settings_of(bot).await?;
    start.account(&Value::Object(extra)).await?;
    bot.run("_reset_clock_skew_detector", ()).await?;
    start.rooms().await?;
    start.choices().await?;
    start.limits().await?;
    start.ignored().await
}

impl<'b> Start<'_, 'b> {
    fn own(&self, name: &str) -> Live<'b> {
        self.bot.other(&format!("{HERE}{name}"))
    }

    async fn number(&self, name: &str, usual: Value, kind: &str) -> Step<Value> {
        let kind = self.bot.other(&format!("builtins:{kind}"));
        self.own("_env_number").call("", (name, usual, kind)).await
    }

    async fn set(&self) -> Step<Live<'b>> {
        self.bot.other("builtins:set").part_of("", ()).await
    }

    async fn list(&self, key: &str, name: &str) -> Step<Live<'b>> {
        let args = (&self.config, key, name);
        self.own("_extra_csv_set").part_of("", args).await
    }

    async fn yes(&self, key: &str, name: &str, usual: &str) -> Step<bool> {
        let args = (&self.config, key, name, usual);
        self.bot.call("_extra_truthy", args).await
    }

    async fn setting(&self, key: &str, name: &str, usual: &str) -> Step<Value> {
        let args = (&self.settings, key, name, usual);
        self.own("_extra_or_secret").call("", args).await
    }

    async fn account(&self, extra: &Value) -> Step<()> {
        let bot = self.bot;
        let most: i64 = self
            .own("_resolve_max_message_length")
            .call("", [&self.config])
            .await?;
        // The server, the name and the device are from the profile of the bot, as its key is. Else the key of one profile
        // would go to the server of another one.
        let chosen = async |key: &str, name: &str| -> Step<Value> {
            match &extra[key] {
                value if is_true(value) => Ok(value.clone()),
                _ => word(bot, name).await.map(Value::from),
            }
        };
        let server = str_of(&chosen("homeserver", "MATRIX_HOMESERVER").await?);
        let mut token: Value = self.config.field("token").await?;
        if !is_true(&token) {
            token = word(bot, "MATRIX_ACCESS_TOKEN").await?.into();
        }
        let user = chosen("user_id", "MATRIX_USER_ID").await?;
        let password = chosen("password", "MATRIX_PASSWORD").await?;
        let mode: String = self
            .own("_resolve_e2ee_mode")
            .call("", [&self.settings])
            .await?;
        let window: Value = self
            .own("resolve_catch_up_window")
            .call("", [&self.settings])
            .await?;
        fill(
            bot,
            json!({
                "max_message_length": most,
                "MAX_MESSAGE_LENGTH": most,
                // A part near the limit has a next part almost always.
                "_SPLIT_THRESHOLD": (most - 100).max(100),
                "_homeserver": server.trim_end_matches('/'),
                "_access_token": token,
                "_user_id": user,
                "_password": password,
                "_encryption": mode != "off",
                "_e2ee_mode": mode,
                "_device_id": chosen("device_id", "MATRIX_DEVICE_ID").await?,
                "_device_id_unverified": false,
                "_client": null,
                "_crypto_db": null,
                "_store_dir": null,
                "_sync_task": null,
                "_invite_join_tasks": {},
                "_closing": false,
                "_catch_up": self.own("MatrixCatchUp").part_of("", [window]).await?,
                "_startup_ts": 0.0,
            }),
        )
        .await
    }

    async fn rooms(&self) -> Step<()> {
        let bot = self.bot;
        fill(
            bot,
            json!({
                "_last_sync_ts": 0.0,
                "_dm_rooms": {},
                "_room_identities": {},
                "_room_identity_cached_at": {},
                "_room_identity_ttl_seconds":
                    self.number("MATRIX_ROOM_IDENTITY_TTL_SECONDS", 60.0.into(), "float").await?,
                "_room_identity_cache_max": 256,
                "_joined_rooms": self.set().await?,
                // The last events, so that none counts two times.
                "_processed_events": bot
                    .other("collections:deque")
                    .part_of_named("", (), json!({"maxlen": 1000}))
                    .await?,
                "_processed_events_set": self.set().await?,
                "_warned_encrypted_drop_rooms": self.set().await?,
                "_threads": self.own("ThreadParticipationTracker").part_of("", ["matrix"]).await?,
                "_parked_voices": self.own("ParkedVoices").part_of("", ()).await?,
            }),
        )
        .await
    }

    async fn choices(&self) -> Step<()> {
        let bot = self.bot;
        let rooms = self.list("allowed_rooms", "MATRIX_ALLOWED_ROOMS").await?;
        let scope = str_of(
            &self
                .setting("session_scope", "MATRIX_SESSION_SCOPE", "auto")
                .await?,
        );
        let scope = strip(&scope).to_lowercase();
        let is_known = ["auto", "room", "thread"].contains(&scope.as_str());
        let reactions = str_of(
            &self
                .setting("reactions", "MATRIX_REACTIONS", "true")
                .await?,
        );
        let proxy = json!({"platform_env_var": "MATRIX_PROXY"});
        let proxy: Value = self
            .own("resolve_proxy_url")
            .call_named("", (), proxy)
            .await?;
        fill(
            bot,
            json!({
                "_require_mention": bot.call::<Value>("_parse_require_mention", [&self.config]).await?,
                "_thread_require_mention":
                    bot.call::<Value>("_parse_thread_require_mention", [&self.config]).await?,
                "_free_rooms": self.list("free_response_rooms", "MATRIX_FREE_RESPONSE_ROOMS").await?,
                "_allowed_rooms": rooms,
                "_allow_room_mentions": is_on(bot, "MATRIX_ALLOW_ROOM_MENTIONS", "false").await?,
                "_auto_thread": self.yes("auto_thread", "MATRIX_AUTO_THREAD", "true").await?,
                "_dm_auto_thread": is_on(bot, "MATRIX_DM_AUTO_THREAD", "false").await?,
                "_dm_mention_threads":
                    self.yes("dm_mention_threads", "MATRIX_DM_MENTION_THREADS", "false").await?,
                "_matrix_session_scope": if is_known { &scope } else { "auto" },
                "_process_notices": self.yes("process_notices", "MATRIX_PROCESS_NOTICES", "false").await?,
                "_reactions_enabled": !["false", "0", "no"].contains(&reactions.to_lowercase().as_str()),
                "_pending_reactions": {},
                // Some apps show a wrong text when the answer comes after the end of the reaction.
                "_reaction_redaction_delay_seconds": 5.0,
                "_reaction_redaction_tasks": self.set().await?,
                "_proxy_url": proxy,
            }),
        )
        .await?;
        if is_true(&proxy) {
            let shown: Value = self
                .own("safe_proxy_url_for_log")
                .call("", [&proxy])
                .await?;
            tracing::info!("Matrix: proxy configured — {}", str_of(&shown));
        }

        Ok(())
    }

    async fn limits(&self) -> Step<()> {
        let bot = self.bot;
        // Some apps split a long message, and the bot puts it together again.
        let delay = async |name: &str, usual: &str| -> Step<Value> {
            let text: Value = self.own("os.getenv").call("", (name, usual)).await?;
            bot.function("builtins:float", [text]).await
        };
        let users = self.list("allowed_users", "MATRIX_ALLOWED_USERS").await?;
        fill(
            bot,
            json!({
                "_max_media_bytes":
                    self.number("MATRIX_MAX_MEDIA_BYTES", (100 * 1024 * 1024).into(), "int").await?,
                "_text_batch_delay_seconds":
                    delay("HERMES_MATRIX_TEXT_BATCH_DELAY_SECONDS", "0.6").await?,
                "_text_batch_split_delay_seconds":
                    delay("HERMES_MATRIX_TEXT_BATCH_SPLIT_DELAY_SECONDS", "2.0").await?,
                "_approval_reaction_map": {
                    "✅": "once", "🌀": "session", "\u{267e}\u{fe0f}": "always", "\u{267e}": "always",
                    "❌": "deny", "❎": "deny",
                },
                "_approval_prompts_by_event": {},
                "_approval_prompt_by_session": {},
                "_approval_require_sender": is_on(bot, "MATRIX_APPROVAL_REQUIRE_SENDER", "true").await?,
                "_approval_timeout_seconds":
                    self.number("MATRIX_APPROVAL_TIMEOUT_SECONDS", 300.into(), "int").await?,
                "_model_picker_prompts_by_event": {},
                "_choice_picker_prompts_by_event": {},
                "_allowed_user_ids": users,
                "_allowed_room_ids":
                    bot.other("builtins:set").part_of("", [bot.part("_allowed_rooms").await?]).await?,
            }),
        )
        .await
    }

    async fn ignored(&self) -> Step<()> {
        let bot = self.bot;
        let mut ignored = Vec::new();
        let names = self
            .setting("ignore_user_patterns", "MATRIX_IGNORE_USER_PATTERNS", "")
            .await?;
        for name in entries(&names).items {
            match self.own("re.compile").part_of("", [&name]).await {
                Err(error) if is_a(bot, &error, &["re:error"]).await? => tracing::warn!(
                    "Matrix: ignoring invalid MATRIX_IGNORE_USER_PATTERNS entry {}: {}",
                    crate::python::repr(&name.into()),
                    error.text()
                ),
                pattern => ignored.push(json!(pattern?)),
            }
        }
        bot.set("_ignored_user_patterns", ignored).await
    }
}
