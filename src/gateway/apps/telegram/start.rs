//! The start of the adapter: the objects of the library, the connections, the webhook or the calls for messages, and
//! the work after the start.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    ADAPTER, Done,
    adapter::Adapter,
    batches::read,
    errors::Problem,
    polling::{IS_BROKEN, TAKES_NEWS, closes},
    received::change,
    recovery::HEARTBEAT,
    stop::{AFTER_START, NAMES},
    tasks::{event_loop, is_running, is_this_task},
    watch::NAME_TIME,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::ask::is_a,
    delivery::caught,
    python::{repr, strip, whole_number, yes_or_no},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Object, Truth, Tuple, is_true},
    },
};

const TRIES: u32 = 8;
/// The seconds that the whole start may take longer than all its tries.
const MORE_TIME: f64 = 120.0;
const LONGEST_WAIT: i64 = 15;
const NO_FALLBACK: &str = "$env:HERMES_TELEGRAM_DISABLE_FALLBACK_IPS";
const FALLBACKS: &str = ":SEED_FALLBACK_IPS";
const FORGETS: &str = "_drop_pending_on_cold_boot";
const HAS_WEBHOOK: &str = "_webhook_mode";
const ADMISSION: &str = "plugins.platforms.telegram.update_admission";
const MENU: &str = "_command_menu_fingerprint";

fn adapter_name(name: &str) -> String {
    format!("{ADAPTER}:{name}")
}

/// A call that Python makes while it reads the arguments of another one.
pub(super) fn nested(name: &str, args: &Value) -> Value {
    json!({(NEW.as_str()): name, "args": args, "named": {}})
}

/// A secret without the spaces around it. Python reads it, so it never comes to Rust.
fn secret(name: &str) -> Value {
    nested(
        "builtins:str.strip",
        &json!([nested(&adapter_name("_get_scoped_secret"), &json!([name]))]),
    )
}

fn or_empty(value: Option<&Value>) -> String {
    value
        .filter(|value| is_true(value))
        .map_or_default(crate::gateway::python::str_of)
}

fn token() -> Object {
    Object::argument("self.config.token")
}

impl<'a> Adapter<'a> {
    fn extra(&self) -> serde_json::Map<String, Value> {
        self.setting::<Option<Dict>>("config.extra")
            .flatten()
            .unwrap_or_default()
            .0
    }

    async fn set_fatal(&self, code: &str, text: &str, can_retry: bool) -> Done<()> {
        self.it
            .call_named(
                "_set_fatal_error",
                (code, text),
                json!({"retryable": can_retry}),
            )
            .await
    }

    /// The two groups of connections: one gets the messages, and the other one does all other calls.
    async fn make_requests(&self) -> Done<Value> {
        let (near, own, extra) = (&self.it, self.name(), self.extra());
        let is_off = or_empty(self.outside::<Value>(NO_FALLBACK).as_ref());
        let is_off = yes_or_no(&is_off, false);
        let mut addresses: Vec<Value> = if is_off {
            Vec::new()
        } else {
            near.call("_fallback_ips", ()).await?
        };
        let usual = near
            .other(&adapter_name("platform_ssl_context"))
            .make("", ())
            .await?;
        let check = near.other(&adapter_name("telegram_verify"));
        let check = check
            .make("", (Object::argument("self.config.extra"), &usual))
            .await?;
        if addresses.is_empty() && !is_off {
            addresses = self.find_addresses(usual.as_ref(), check.as_ref()).await?;
        }
        let shown: Vec<String> = addresses
            .iter()
            .map(crate::gateway::python::str_of)
            .collect();
        let shown = shown.join(", ");
        let hosts = nested(
            &adapter_name("proxy_target_hosts"),
            &json!([extra.get("base_url"), addresses]),
        );
        let named = json!({"target_hosts": hosts, "configured": extra.get("proxy_url")});
        let proxy = near.other(&adapter_name("resolve_proxy_url"));
        let proxy: Value = proxy.call_named("", ["TELEGRAM_PROXY"], named).await?;
        near.set("_ptb_proxy_url", &proxy).await?;
        if is_true(&proxy) {
            let shown: String = near
                .function(&adapter_name("safe_proxy_url_for_log"), [&proxy])
                .await?;
            tracing::info!("[{own}] Proxy detected; passing explicitly to HTTPXRequest: {shown}");
        } else if !addresses.is_empty() {
            tracing::info!("[{own}] Telegram fallback IPs active: {shown}");
        } else if is_off {
            tracing::info!("[{own}] Telegram fallback-IP transport disabled via env");
        }
        let named = json!({"fallback_ips": addresses, "proxy_url": proxy, "verify": check});
        let make = near.other(&adapter_name("build_ptb_requests"));
        let both = make
            .part_of_named("", [Object::name(&adapter_name("HTTPXRequest"))], named)
            .await?;
        let (general, updates) = (both.item(0).await?, both.item(1).await?);
        let updates = near
            .part_of("_instrument_polling_request", [updates])
            .await?;
        Ok(json!({"$tuple": [general, updates]}))
    }

    /// Asks other name servers for the addresses of Telegram, because some networks block its name.
    async fn find_addresses(
        &self,
        usual: Option<&Live<'a>>,
        check: Option<&Live<'a>>,
    ) -> Done<Vec<Value>> {
        let (near, own) = (&self.it, self.name());
        let limit = ("HERMES_TELEGRAM_FALLBACK_DISCOVERY_TIMEOUT", 5.0);
        let limit: f64 = near
            .call_named("_env_float_clamped", limit, json!({"min_value": 0.0}))
            .await?;
        tracing::warn!("[{own}] Discovering Telegram API fallback IPs via DNS-over-HTTPS…");
        let is_usual = match (usual, check) {
            (Some(usual), Some(check)) => usual.same(check).await?,
            (None, None) => true,
            _ => false,
        };
        let find = near.other(&adapter_name("discover_fallback_ips"));
        let find = if is_usual {
            find.later("", ()).await?
        } else {
            find.later("", [check]).await?
        };
        let wait = near.other(&adapter_name("_await_with_thread_deadline"));
        let found = wait
            .call_named::<Vec<Value>>("", [find], json!({"timeout": limit}))
            .await;
        match caught(found)? {
            Ok(found) => {
                let shown: Vec<String> = found.iter().map(crate::gateway::python::str_of).collect();
                tracing::info!(
                    "[{own}] Auto-discovered Telegram fallback IPs: {}",
                    shown.join(", ")
                );
                Ok(found)
            }
            Err(error) => {
                let proxy = nested(&adapter_name("env_proxy_for_redaction"), &json!([]));
                let shown = self.redacted(&error, Some(proxy)).await?;
                tracing::warn!(
                    "[{own}] Telegram fallback-IP discovery failed after {limit:.0}s; using seed IPv4 Telegram API IPs \
                     so a blackholed IPv6 hostname path cannot hang initialize() (#87015): {shown}"
                );
                near.function("builtins:list", [Object::need(FALLBACKS)])
                    .await
            }
        }
    }

    /// Makes the first call to Telegram. Each try has a limit of time, and a new app after a failure.
    async fn first_call(&self, builder: &Live<'a>) -> Done<()> {
        let (near, own) = (&self.it, self.name());
        let limit = ("HERMES_TELEGRAM_INIT_TIMEOUT", 30.0);
        let limit: f64 = near.function(&adapter_name("env_float"), limit).await?;
        let clock = async || event_loop(near).await?.call::<f64>("time", ()).await;
        let all = limit.mul_add(f64::from(TRIES), MORE_TIME);
        let end = clock().await? + all;
        let late =
            format!("Telegram initialization timed out after {TRIES} attempts ({limit:.0}s each)");
        for tries in 1..=TRIES {
            let work = async {
                if clock().await? >= end {
                    let text = format!(
                        "{late} — total connect watchdog deadline ({all:.0}s) exceeded. Check network connectivity to \
                         api.telegram.org or set HERMES_TELEGRAM_HTTP_CONNECT_TIMEOUT / HERMES_TELEGRAM_INIT_TIMEOUT \
                         to a lower value."
                    );
                    return Err(HermesError::new("builtins:OSError", text));
                }
                tracing::warn!("[{own}] Connecting to Telegram (attempt {tries}/{TRIES})…");
                let app = near.part("_app").await?;
                let begin = app.later("initialize", ()).await?;
                // The library can go on after the limit, so its connections must close then.
                let named =
                    json!({"timeout": limit, "on_abandon": closes(&app), "label": "telegram-init"});
                let wait = near.other(&adapter_name("_await_with_thread_deadline"));
                wait.call_named::<()>("", [begin], named).await
            };
            let Err(error) = work.await else {
                return Ok(());
            };
            if error.is_cancel() {
                tracing::warn!(
                    "[{own}] Connect attempt {tries}/{TRIES} interrupted by CancelledError — propagating"
                );
                return Err(error);
            }
            let is_last = tries == TRIES;
            let next = async {
                let wait = 2_i64.pow(tries - 1).min(LONGEST_WAIT);
                if is_a(near, &error, &["builtins:TimeoutError"]).await? {
                    if is_last {
                        let text = format!(
                            "{late}. Check network connectivity to api.telegram.org or set \
                             HERMES_TELEGRAM_HTTP_CONNECT_TIMEOUT to a lower value."
                        );
                        return Err(HermesError::new("builtins:OSError", text));
                    }
                    tracing::warn!(
                        "[{own}] Connect attempt {tries}/{TRIES} timed out after {limit:.0}s — retrying in {wait}s"
                    );
                } else {
                    let can_retry = is_a(near, &error, &["builtins:OSError"]).await?
                        || near
                            .call::<Truth>("_looks_like_network_error", [&error])
                            .await?
                            .0;
                    if !can_retry || is_last {
                        return Err(error);
                    }
                    let shown = Problem::new(near, error).await?.shown;
                    tracing::warn!(
                        "[{own}] Connect attempt {tries}/{TRIES} failed: {shown} — retrying in {wait}s"
                    );
                }
                self.sleep(&wait.into()).await
            };
            let result = next.await;
            if !is_last {
                self.new_app(builder).await?;
            }
            result?;
        }
        Ok(())
    }

    /// Makes the app from its plan, and gives it all functions of Hermes.
    async fn make_app(&self, builder: &Live<'a>) -> Done<Live<'a>> {
        let near = &self.it;
        let app = builder.part_of("build", ()).await?;
        near.set("_app", &app).await?;
        near.set("_bot", app.child("bot").await?).await?;
        // The library takes the first function that fits, so the plugins come before Hermes.
        near.call::<()>("_wire_plugin_handlers", [&app]).await?;
        near.call::<()>("_register_handlers", [&app]).await?;
        Ok(app)
    }

    async fn new_app(&self, builder: &Live<'a>) -> Done<()> {
        let old = self.it.child("_app").await?;
        self.make_app(builder).await?;
        let close = self
            .it
            .function::<()>(&adapter_name("_shutdown_abandoned_app"), [old]);
        caught(close.await).map(drop)
    }

    /// Lets Telegram send the messages to this computer. The secret is a must: without it, everybody who can reach the
    /// address could send false messages to the bot.
    async fn start_webhook(&self, address: &str, again: &Value) -> Done<()> {
        const NAME: &str = "TELEGRAM_WEBHOOK_SECRET";
        let near = &self.it;
        let port: Value = near
            .function(&adapter_name("env_int"), ("TELEGRAM_WEBHOOK_PORT", 8443))
            .await?;
        let host = strip(&or_empty(
            self.outside::<Value>("$env:TELEGRAM_WEBHOOK_HOST").as_ref(),
        ))
        .to_owned();
        let host = if host.is_empty() {
            strip(&or_empty(self.extra().get("webhook_host"))).to_owned()
        } else {
            host
        };
        let is_there = async |value: Value| near.function::<bool>("builtins:bool", [value]).await;
        let known = nested(&adapter_name("_get_scoped_secret"), &json!([NAME]));
        if !is_there(known).await? || !is_there(secret(NAME)).await? {
            return Err(HermesError::new("builtins:RuntimeError", NO_SECRET));
        }
        let parts = near
            .other("urllib.parse:urlparse")
            .part_of("", [address])
            .await?;
        let path: String = parts.field("path").await?;
        let path = if path.is_empty() { "/telegram" } else { &path };
        let forgets_old: Value = near
            .call_named(
                "_cold_boot_drop_pending",
                (),
                json!({"is_reconnect": again}),
            )
            .await?;
        let named = json!({
            "listen": host, "port": port, "url_path": path, "webhook_url": address, "secret_token": secret(NAME),
            "allowed_updates": Object::name(&adapter_name("Update.ALL_TYPES")), "drop_pending_updates": forgets_old,
            // One small fault must not leave the bot without its address.
            "bootstrap_retries": 1,
        });
        near.call_named::<()>("_app.updater.start_webhook", (), named)
            .await?;
        change(
            near,
            [
                (HAS_WEBHOOK, true.into()),
                (TAKES_NEWS, false.into()),
                (IS_BROKEN, false.into()),
            ],
        )
        .await?;
        let host = if host.is_empty() {
            "* (all interfaces, IPv4+IPv6)"
        } else {
            &host
        };
        let port = crate::gateway::python::str_of(&port);
        tracing::info!(
            "[{}] Webhook server listening on {host}:{port}{path}",
            self.name()
        );
        Ok(())
    }

    /// The plan of the app: the token, the addresses, the connections and the order of the updates.
    async fn plan(&self) -> Done<Live<'a>> {
        let near = &self.it;
        let builder = near
            .other(&adapter_name("Application.builder"))
            .part_of("", ())
            .await?;
        let mut builder = builder.part_of("token", [token()]).await?;
        let app = Object::name(&format!("{ADMISSION}:TelegramApplication"));
        builder
            .call::<()>("application_class", (app, json!({"adapter": near})))
            .await?;
        let own_server: Option<Dict> = near
            .function(
                &adapter_name("bot_api_urls"),
                [Object::argument("self.config.extra")],
            )
            .await?;
        if let Some(Dict(urls)) = own_server.filter(|urls| !urls.0.is_empty()) {
            builder = builder.part_of("base_url", [urls.get("base_url")]).await?;
            builder = builder
                .part_of("base_file_url", [urls.get("base_file_url")])
                .await?;
            let shown = or_empty(urls.get("base_url"));
            tracing::info!("[{}] Using custom Telegram base_url: {shown}", self.name());
        }
        if self.extra().get("local_mode").is_some_and(is_true) {
            // Such a server gives the place of a file on this computer, not an address.
            builder = builder.part_of("local_mode", [true]).await?;
            tracing::info!(
                "[{}] Using Telegram local_mode (read files from disk)",
                self.name()
            );
        }
        let both = near.part_of("_build_ptb_requests", ()).await?;
        builder = builder.part_of("request", [both.item(0).await?]).await?;
        builder = builder
            .part_of("get_updates_request", [both.item(1).await?])
            .await?;
        // The updates of one chat keep their order, and a slow chat does not stop the others.
        let order = near
            .other(&format!("{ADMISSION}:build_update_processor"))
            .part_of("", [near])
            .await?;
        builder.part_of("concurrent_updates", [order]).await
    }

    /// The start behind the lock of the bot. `false` means that another program has the lock.
    async fn open(&self, again: &Value) -> Done<bool> {
        let (near, own) = (&self.it, self.name());
        let lock = ("telegram-bot-token", token(), "Telegram bot token");
        if !near.call::<Truth>("_acquire_platform_lock", lock).await?.0 {
            return Ok(false);
        }
        near.function::<()>(&adapter_name("mark_live_gate_baseline"), [near])
            .await?;
        let builder = self.plan().await?;
        self.make_app(&builder).await?;
        near.call::<()>("_initialize_app_with_retries", [builder])
            .await?;
        near.call::<()>("_app.start", ()).await?;
        // With more than one profile, each profile has its own address.
        let address: Value = near
            .function(
                &adapter_name("_get_scoped_secret"),
                ["TELEGRAM_WEBHOOK_URL"],
            )
            .await?;
        let address = strip(&or_empty(Some(&address))).to_owned();
        let named = json!({"is_reconnect": again});
        if address.is_empty() {
            near.call_named::<()>("_start_polling_mode", (), named)
                .await?;
        } else {
            near.call_named::<()>("_start_webhook_mode", [address], named)
                .await?;
        }
        near.call::<()>("_mark_connected", ()).await?;
        let has_webhook = near.field::<Truth>(HAS_WEBHOOK).await?.0;
        let mode = if has_webhook { "webhook" } else { "polling" };
        // The line of a try is a warning too, so the terminal shows the end of the start.
        tracing::warn!("[{own}] Connected to Telegram ({mode} mode)");
        if !has_webhook {
            let watch = near.later("_polling_heartbeat_loop", ()).await?;
            near.call::<()>("_restart_task_attr", (HEARTBEAT, watch))
                .await?;
        }
        let name: Option<Value> = near.known_field("_bot.username").await?;
        near.call::<()>("_note_bot_username", [name]).await?;
        near.set(NAME_TIME, self.time().await?).await?;
        if has_webhook {
            let keep = near.later("_bot_identity_refresh_loop", ()).await?;
            near.call::<()>("_restart_task_attr", (NAMES, keep)).await?;
        }
        near.call::<()>("_start_post_connect_housekeeping", ())
            .await?;
        Ok(true)
    }

    async fn connect(&self, again: &Value) -> Done<bool> {
        let (near, own) = (&self.it, self.name());
        change(
            near,
            [
                ("_polling_teardown_started", false.into()),
                (HAS_WEBHOOK, false.into()),
            ],
        )
        .await?;
        if !self
            .outside::<Truth>(":TELEGRAM_AVAILABLE")
            .is_some_and(|is_there| is_there.0)
        {
            tracing::error!(
                "[{own}] python-telegram-bot not installed. Run: pip install python-telegram-bot"
            );
            self.set_fatal(
                "missing_dependency",
                "python-telegram-bot not installed",
                false,
            )
            .await?;
            return Ok(false);
        }
        if !near.function::<bool>("builtins:bool", [token()]).await? {
            tracing::error!("[{own}] No bot token configured");
            self.set_fatal("missing_credentials", "No bot token configured", false)
                .await?;
            return Ok(false);
        }
        let error = match caught(self.open(again).await)? {
            Ok(is_open) => return Ok(is_open),
            Err(error) => error,
        };
        near.call::<()>("_release_platform_lock", ()).await?;
        let proxy = near
            .known_field::<Value>("_ptb_proxy_url")
            .await?
            .filter(is_true)
            .unwrap_or_else(|| {
                nested(
                    &adapter_name("env_proxy_for_redaction"),
                    &json!(["https://api.telegram.org"]),
                )
            });
        let shown = self.redacted(&error, Some(proxy)).await?;
        // Another try cannot repair a wrong token.
        if near
            .call::<Truth>("_looks_like_auth_error", [&error])
            .await?
            .0
        {
            let text = format!(
                "Telegram bot token rejected: {shown}. The token is invalid or was revoked — generate a new one with \
                 @BotFather and update TELEGRAM_BOT_TOKEN."
            );
            self.set_fatal("telegram_auth_error", &text, false).await?;
        } else {
            let text = format!("Telegram startup failed: {shown}");
            self.set_fatal("telegram_connect_error", &text, true)
                .await?;
        }
        tracing::error!("[{own}] Failed to connect to Telegram: {shown}");
        Ok(false)
    }

    /// Tells Telegram the commands of Hermes, so that the app shows them as a menu.
    async fn send_menu(&self) -> Done<()> {
        const COMMANDS: &str = "hermes_cli.commands_platforms";
        let (near, own) = (&self.it, self.name());
        if !near
            .known_field::<Truth>("_bot")
            .await?
            .is_some_and(|bot| bot.0)
        {
            return Ok(());
        }
        let most: Value = near
            .function(&format!("{COMMANDS}:telegram_menu_max_commands"), ())
            .await?;
        // A slow disk can hold up the search for skills, so it does not run in the event loop.
        let find = Object::name(&format!("{COMMANDS}:telegram_menu_commands"));
        let thread = near.other("asyncio:to_thread");
        let found = thread
            .part_of_named("", [find], json!({"max_commands": most}))
            .await?;
        let commands = found.item(0).await?.ok_or_else(for_python)?;
        let hidden: Value = found.value(1).await?;
        let rows = near.part_of("_bot_commands", [&commands]).await?;
        let print: String = near.call("_menu_fingerprint", [&commands]).await?;
        if near.known_field::<String>(MENU).await?.unwrap_or_default() != print {
            near.call::<()>("_forum_command_registered.clear", ())
                .await?;
            near.set(MENU, print).await?;
        }
        let count = rows.length().await?;
        for place in [
            "BotCommandScopeDefault",
            "BotCommandScopeAllPrivateChats",
            "BotCommandScopeAllGroupChats",
        ] {
            let class = near.other(&format!("telegram:{place}"));
            let name = class
                .known_field::<Value>("__name__")
                .await?
                .map(|name| crate::gateway::python::str_of(&name));
            let name = name.unwrap_or_else(|| place.to_owned());
            let work = async {
                let place = class.part_of("", ()).await?;
                near.call_named::<()>("_bot.set_my_commands", [&rows], json!({"scope": place}))
                    .await
            };
            match caught(work.await)? {
                Ok(()) => {
                    tracing::info!("[{own}] set_my_commands OK for scope {name} ({count} cmds)");
                }
                Err(error) => {
                    let shown = Problem::new(near, error).await?.shown;
                    tracing::warn!("[{own}] set_my_commands FAILED for scope {name}: {shown}");
                }
            }
        }
        if is_true(&hidden) {
            let (count, str_of) = (commands.length().await?, crate::gateway::python::str_of);
            tracing::info!(
                "[{own}] Telegram menu: {count} commands registered, {} hidden (over {} limit). Use /help <page> for \
                 the full list.",
                str_of(&hidden),
                str_of(&most)
            );
        }
        Ok(())
    }

    /// The menu of commands of a forum. A forum does not use the menu that all groups have.
    async fn send_menu_to_forum(&self, message: &Live<'_>) -> Done<()> {
        const COMMANDS: &str = "hermes_cli.commands_platforms";
        const KNOWN: &str = "_forum_command_registered";
        let (near, own) = (&self.it, self.name());
        let Some(chat) = message.child("chat").await? else {
            return Ok(());
        };
        let [is_forum, id] = read(&chat, ["is_forum", "id"]).await?;
        if !is_true(&is_forum) {
            return Ok(());
        }
        let id = whole_number(&id).ok_or_else(for_python)?;
        if near
            .part(KNOWN)
            .await?
            .call::<bool>("__contains__", [id])
            .await?
        {
            return Ok(());
        }
        let most: Value = near
            .function(&format!("{COMMANDS}:telegram_menu_max_commands"), ())
            .await?;
        let find = Object::name(&format!("{COMMANDS}:telegram_menu_commands"));
        let found = near
            .other("asyncio:to_thread")
            .part_of_named("", [find], json!({"max_commands": most}))
            .await?;
        let commands = found.item(0).await?.ok_or_else(for_python)?;
        let rows = near.part_of("_bot_commands", [&commands]).await?;
        let place = nested("telegram:BotCommandScopeChat", &json!([id]));
        near.call_named::<Value>("_bot.set_my_commands", [&rows], json!({"scope": place}))
            .await?;
        near.call::<()>(&format!("{KNOWN}.add"), [id]).await?;
        tracing::info!(
            "[{own}] Lazy-registered {} commands for forum chat {id}",
            rows.length().await?
        );
        Ok(())
    }

    /// The slow work after the start. No fault of it stops the bot.
    async fn work_after_start(&self) -> Done<()> {
        let (near, own) = (&self.it, self.name());
        if let Err(error) = caught(near.call::<()>("_register_command_menu", ()).await)? {
            let shown = self.redacted(&error, None).await?;
            tracing::warn!("[{own}] Could not register Telegram command menu: {shown}");
        }
        let show = near.call_named::<()>("_set_status_indicator", (), json!({"online": true}));
        drop(caught(show.await)?);
        if let Err(error) = caught(near.call::<()>("_setup_dm_topics", ()).await)? {
            let shown = Problem::new(near, error).await?.shown;
            tracing::warn!("[{own}] DM topics setup failed (non-fatal): {shown}");
        }
        Ok(())
    }

    /// Puts the functions of a plugin before those of Hermes, because the library takes the first one that fits.
    async fn wire_plugins(&self, app: Option<&Live<'a>>) -> Done<()> {
        const BASE: &str = "gateway.platforms.base:BasePlatformAdapter._wire_plugin_handlers";
        let near = &self.it;
        let ids_of = async |list: Value| {
            let ids = nested("builtins:map", &json!([Object::name("builtins:id"), list]));
            near.function::<Vec<u64>>("builtins:list", [ids]).await
        };
        let groups = match app {
            Some(app) => app.child("handlers").await?,
            None => None,
        };
        let is_dict = match &groups {
            Some(groups) => groups.is_one_of(&["builtins:dict"]).await?,
            None => false,
        };
        let core: Vec<u64> = match near.child("_core_handler_ids").await? {
            Some(core) => near.function("builtins:list", [core]).await?,
            None => Vec::new(),
        };
        let wire = async || near.function::<()>(BASE, (near, app)).await;
        let (Some(groups), true, false) = (groups, is_dict, core.is_empty()) else {
            return wire().await; // the first time comes before the functions of Hermes
        };
        let names = async || {
            near.function::<Vec<Value>>("builtins:list", [&groups])
                .await
        };
        let mut before = Vec::new();
        for name in names().await? {
            let ids = ids_of(json!(groups.part_of("__getitem__", [&name]).await?)).await?;
            before.push((name, ids));
        }
        wire().await?;
        for name in names().await? {
            let list = groups.part_of("__getitem__", [&name]).await?;
            let ids = ids_of(json!(list)).await?;
            let old = before
                .iter()
                .find(|(old, _)| *old == name)
                .map_or_default(|(_, ids)| ids.as_slice());
            let (kept, added): (Vec<usize>, Vec<usize>) =
                (0..ids.len()).partition(|place| old.contains(&ids[*place]));
            let first = kept.iter().position(|place| core.contains(&ids[*place]));
            let (Some(first), false) = (first, added.is_empty()) else {
                continue;
            };
            let copy = near.other("builtins:list").part_of("", [&list]).await?;
            let order = kept[..first].iter().chain(&added).chain(&kept[first..]);
            let order: Vec<Value> = order
                .map(|place| nested("operator:getitem", &json!([copy, place])))
                .collect();
            let all = nested("builtins:slice", &json!([null]));
            list.call::<()>("__setitem__", (all, order)).await?;
        }
        Ok(())
    }

    /// The update that is in work now, as the file for the order of the updates keeps it.
    async fn mark_update(&self, field: &str) -> Done<()> {
        let Some(place) = self.it.child("_update_admission").await? else {
            return Ok(());
        };
        match place.make("get", ()).await? {
            Some(update) => update.set(field, true).await,
            None => Ok(()),
        }
    }
}

const NO_SECRET: &str = "TELEGRAM_WEBHOOK_SECRET is required when TELEGRAM_WEBHOOK_URL is set. Without it, the webhook \
endpoint accepts forged updates from anyone who can reach it — see \
https://github.com/NousResearch/hermes-agent/security/advisories/GHSA-3vpc-7q5r-276h.\n\n\
Generate a secret and set it in your .env:\n  export TELEGRAM_WEBHOOK_SECRET=\"$(openssl rand -hex 32)\"\n\n\
Then register it with Telegram when setting the webhook via setWebhook's secret_token parameter.";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._build_ptb_requests",
        &["name", "config.extra", NO_FALLBACK, FALLBACKS],
        |call| async { Adapter::of(call).make_requests().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._initialize_app_with_retries",
        &["name"],
        |call| async {
            Adapter::of(call)
                .first_call(&Live::argument(call, "builder"))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cold_boot_drop_pending",
        &["name", FORGETS],
        |call, is_reconnect: Truth| async {
            let adapter = Adapter::of(call);
            if is_reconnect.0 {
                return Ok(Value::Bool(false));
            }
            let forgets: Value = adapter.setting(FORGETS).ok_or_else(for_python)?;
            let (does, set) = if is_true(&forgets) {
                ("dropping", "true")
            } else {
                ("preserving", "false")
            };
            tracing::info!(
                "[{}] Cold boot: {does} Telegram updates queued while offline \
                 (platforms.telegram.extra.drop_pending_on_cold_boot: {set})",
                adapter.name()
            );
            Ok::<_, HermesError>(forgets)
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._start_webhook_mode",
        &["name", "config.extra", "$env:TELEGRAM_WEBHOOK_HOST"],
        |call, webhook_url: String, is_reconnect: Value| async {
            Adapter::of(call)
                .start_webhook(&webhook_url, &is_reconnect)
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.connect",
        &["name", "config.extra", ":TELEGRAM_AVAILABLE"],
        |call, is_reconnect: Value| async { Adapter::of(call).connect(&is_reconnect).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._start_post_connect_housekeeping",
        |call| async {
            let near = Live::argument(call, "self");
            if is_running(near.child(AFTER_START).await?.as_ref()).await? {
                return Ok(());
            }
            let work = near.later("_run_post_connect_housekeeping", ()).await?;
            let task = near
                .other("asyncio:ensure_future")
                .later("", [work])
                .await?;
            near.set(AFTER_START, task).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._register_command_menu",
        &["name"],
        |call| async { Adapter::of(call).send_menu().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._ensure_forum_commands",
        &["name"],
        |call| async {
            let (adapter, message) = (Adapter::of(call), Live::argument(call, "message"));
            let work = async { caught(adapter.send_menu_to_forum(&message).await) };
            // Two first messages must not make the menu two times.
            if let Err(error) = adapter.it.hold("_forum_lock", work).await? {
                let shown = Problem::new(&adapter.it, error).await?.shown;
                let own = adapter.name();
                tracing::warn!("[{own}] Forum command lazy-registration failed: {shown}");
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._bot_commands",
        &[":_BOT_COMMAND_DESCRIPTION_LIMIT"],
        |call, menu_commands: Vec<Tuple<(Value, Value)>>| async {
            let most: usize = call
                .need(":_BOT_COMMAND_DESCRIPTION_LIMIT")
                .ok_or_else(for_python)?;
            let rows = menu_commands.into_iter().map(
                |Tuple {
                     items: (name, text),
                 }| {
                    let text: String = or_empty(Some(&text)).chars().take(most).collect();
                    nested("telegram:BotCommand", &json!([name, text]))
                },
            );
            let rows: Vec<Value> = rows.collect();
            Live::argument(call, "menu_commands")
                .other("builtins:list")
                .part_of("", [rows])
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._menu_fingerprint",
        &[":get_language()"],
        |call, menu_commands: Value| async {
            let language: Value = call.need(":get_language()").ok_or_else(for_python)?;
            let text = repr(&json!([language, menu_commands]));
            Ok::<_, HermesError>(base16ct::lower::encode_string(&Sha256::digest(text)))
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._run_post_connect_housekeeping",
        &["name"],
        |call| async {
            let adapter = Adapter::of(call);
            let result = adapter.work_after_start().await;
            if is_this_task(&adapter.it, AFTER_START).await? {
                adapter.it.set(AFTER_START, None::<()>).await?;
            }
            result
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._wire_plugin_handlers",
        |call| async {
            Adapter::of(call)
                .wire_plugins(Live::optional(call, "native").as_ref())
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._accept_update",
        |call| async { Adapter::of(call).mark_update("accepted").await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._fail_update_preparation",
        |call| async { Adapter::of(call).mark_update("failed").await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.handle_message",
        |call| async {
            const BASE: &str = "gateway.platforms.base:BasePlatformAdapter.handle_message";
            let (near, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
            near.call::<()>("_accept_update", ()).await?;
            near.function::<()>(
                &adapter_name("apply_root_dm_topic_transfer"),
                (&near, &event),
            )
            .await?;
            near.function::<()>(BASE, (&near, &event)).await
        }
    ),
];
