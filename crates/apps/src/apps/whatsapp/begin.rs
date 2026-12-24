//! The settings of WhatsApp when the gateway starts, what the bridge needs on this computer, and the entry of this app
//! in the list of the chat apps.

use std::{collections::BTreeSet, fs, path::Path};

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use crate::{
    apps::kit::{begin, failed, fill, plug_in, settings_of},
    commands::step::{Step, is_a, named, new},
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Set, Tuple},
    },
};

const FOLDER: &str = "plugins.platforms.whatsapp";
const GUARDED: &str = "plugins.platforms.whatsapp.adapter:_needs_bridge.<locals>._guarded";
/// The way to the bridge when the settings name no usable one.
const PORT: u16 = 3000;

pub const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.whatsapp.adapter:WhatsAppAdapter.__init__",
        |call| async { begin_adapter(&Live::argument(call, "self")).await }
    ),
    flow!("plugins.platforms.whatsapp.adapter:_wenv", |call| async {
        let name = Live::argument(call, "name");
        let read = own(&name, "get_scoped_secret");
        read.make("", (&name, name.given("default"))).await
    }),
    // A method with this in front of it needs the bridge, and without one it answers with the reason.
    flow!(
        "plugins.platforms.whatsapp.adapter:_needs_bridge",
        |call| async {
            let method = Live::argument(call, "method");
            let names = method
                .other("inspect:signature")
                .part_of("", [&method])
                .await?;
            let names: Vec<String> = method
                .function("builtins:list", [names.part("parameters").await?])
                .await?;
            let words: Vec<&str> = names.iter().map(String::as_str).collect();
            let known = json!({"method": method, "names": names});
            let guarded = method.callback(GUARDED, known, &words).await?;
            let wrap = own(&method, "wraps").part_of("", [&method]).await?;
            wrap.part_of("", [guarded]).await
        }
    ),
    inner!(GUARDED, |call, names: Vec<String>| async {
        let bot = Live::argument(call, "self");
        let why: Value = bot.call("_bridge_unavailable", ()).await?;
        if is_true(&why) {
            return Ok(failed(why));
        }
        let given = names
            .iter()
            .filter_map(|name| Some((name.clone(), json!(Live::optional(call, name)?))));
        let given: Map<String, Value> = given.collect();
        bot.given("method").call_named("", (), given.into()).await
    }),
    flow!(
        "plugins.platforms.whatsapp.adapter:_import_aiohttp",
        |call| async {
            let load = Live::name(call, "importlib:import_module");
            let library = load.part_of("", ["aiohttp"]).await?;
            if library
                .known_field::<IgnoredAny>("ClientSession")
                .await?
                .is_some()
            {
                return Ok(library);
            }
            // Somebody removed a part of the library.
            let file: Option<Value> = library.known_field("__file__").await?;
            let place = match file.filter(is_true) {
                Some(file) => str_of(&file),
                None => match library.known_field::<IgnoredAny>("__path__").await? {
                    Some(_) => {
                        let all = library.part("__path__").await?;
                        str_of(&library.function("builtins:list", [all]).await?)
                    }
                    None => "[]".to_owned(),
                },
            };
            let why = format!("aiohttp at {place} is an incomplete install");
            Err(HermesError::new("builtins:ImportError", why))
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:ensure_aiohttp",
        |call| async {
            get_aiohttp(&Live::name(
                call,
                "plugins.platforms.whatsapp.adapter:_import_aiohttp",
            ))
            .await
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:check_whatsapp_requirements",
        |call| async { has_node(&Live::name(call, "builtins:str")).await }
    ),
    // The lock of a file. The system frees it when the program ends.
    flow!(
        "plugins.platforms.whatsapp.adapter:_bridge_token_lock",
        |call| async {
            let file = Live::argument(call, "handle");
            let number: i64 = file.call("fileno", ()).await?;
            let lock = file.other("fcntl:flock");
            lock.call::<IgnoredAny>("", (number, file.other("fcntl:LOCK_EX")))
                .await?;
            let done = call.give::<IgnoredAny>(Value::Null).await;
            let number: i64 = file.call("fileno", ()).await?;
            lock.call::<IgnoredAny>("", (number, file.other("fcntl:LOCK_UN")))
                .await?;
            done.map(drop)
        }
    ),
    // Only the user of this computer can read the file, also when another program made it before.
    flow!(
        "plugins.platforms.whatsapp.adapter:_owner_only_opener",
        |call| async {
            const RIGHTS: u32 = 0o600;
            let path = Live::argument(call, "path");
            let file: i64 = own(&path, "os.open")
                .call("", (&path, path.given("flags"), RIGHTS))
                .await?;
            let change = own(&path, "os.fchmod").call::<IgnoredAny>("", (file, RIGHTS));
            if let Err(error) = change.await
                && !is_a(&path, &error, &["builtins:OSError"]).await?
            {
                return Err(error);
            }
            Ok(file)
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_windows_listener_pids",
        |call, port: Value| async {
            let near = Live::argument(call, "port");
            let mut about = named(&own(&near, "_RUN_TEXT")).await?;
            about["timeout"] = 5.into();
            about["check"] = false.into();
            about["creationflags"] = near
                .function("hermes_cli._subprocess_compat:windows_hide_flags", ())
                .await?;
            let order = ["netstat", "-ano", "-p", "TCP"];
            let run = own(&near, "subprocess.run");
            let output: String = run
                .part_of_named("", [order], about)
                .await?
                .field("stdout")
                .await?;
            let end = format!(":{}", str_of(&port));
            let programs: Vec<&str> = output
                .lines()
                .filter_map(|line| listener(line, &end))
                .collect();
            own(&near, "_safe_ints").call::<Value>("", [programs]).await
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:WhatsAppAdapter._bridge_req",
        |call, method: String, path: Value, timeout: Value| async {
            let bot = Live::argument(call, "self");
            let address: Value = bot.call("_bridge_url", [path]).await?;
            let mut about = named(&bot.given("kwargs")).await?;
            about["timeout"] = new("aiohttp:ClientTimeout", (), json!({"total": timeout}));
            let ask = bot.part("_http_session").await?.part(&method).await?;
            ask.later_named("", [address], about).await
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_apply_yaml_config",
        |call| async {
            let settings = Live::argument(call, "whatsapp_cfg");
            let apply = own(&settings, "_apply_yaml_bridge");
            apply
                .make("", (&settings, own(&settings, "_YAML_BRIDGE")))
                .await
        }
    ),
    // Another profile can have a bridge that does not run now. Its number is not free.
    flow!(
        "plugins.platforms.whatsapp.bridge_ownership:_sibling_claims",
        |call, home: HermesPath| async {
            let near = Live::argument(call, "home");
            let read = near.other("plugins.platforms.whatsapp.bridge_ownership:_read_port_record");
            let mut ports = BTreeSet::new();
            for record in records_of_others(&home.path) {
                match read.call::<i64>("", [HermesPath { path: record }]).await {
                    Ok(port) => {
                        ports.insert(port);
                    }
                    Err(error) => {
                        let classes = ["builtins:OSError", "builtins:ValueError"];
                        if !is_a(&near, &error, &classes).await? {
                            return Err(error);
                        }
                    }
                }
            }
            Ok(Set {
                items: ports.into_iter().collect::<Vec<_>>(),
                is_frozen: false,
            })
        }
    ),
    flow!(
        "gateway.platforms.whatsapp_common:web_version_from_config",
        |call| async {
            let home = Live::argument(call, "home");
            let read = home.other("gateway.config_loader:platform_blocks");
            let settings = read.part_of("", [&home]).await?;
            let Some(settings) = settings.make("get", ["whatsapp"]).await? else {
                return Ok(Value::Null);
            };
            if !settings.is_true().await? {
                return Ok(Value::Null);
            }
            let config = home.other("gateway.config:PlatformConfig.from_dict");
            let config = config.part_of("", [settings]).await?;
            config.call("extra.get", ["web_version"]).await
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:register",
        |call| async {
            let context = Live::argument(call, "ctx");
            let name = |name: &str| own(&context, name);
            let places = [
                "WHATSAPP_ENABLED",
                "WHATSAPP_MODE",
                "WHATSAPP_DM_POLICY",
                "WHATSAPP_ALLOWED_USERS",
            ];
            let target = "plugins.platforms.whatsapp.adapter:regex_stripped_parser";
            // The message to a person goes with a name only on this way.
            let way = json!({
                "label": "WhatsApp", "media": true, "captionable": true, "forward_force_document": true, "mentions": true,
                "text_direct": true,
            });
            let nothing: [&str; 0] = [];
            let about = json!({
                "target_ref_syntax_fn": new(target, [name("_SEND_JID_RE")], json!({})),
                "standalone_send": new("plugins.platforms.whatsapp.adapter:StandaloneSendPolicy", (), way),
                "name": "whatsapp",
                "label": "WhatsApp",
                "adapter_factory": name("WhatsAppAdapter"),
                "check_fn": name("check_whatsapp_requirements"),
                "dashboard_description": "Use Hermes through the bundled WhatsApp bridge with QR-based auth.",
                "docs_url": "https://github.com/tulir/whatsmeow",
                "dashboard_env_vars": Tuple { items: places },
                "dashboard_required_env": Tuple { items: nothing },
                "is_connected": name("_is_connected"),
                "required_env": ["WHATSAPP_ENABLED"],
                "install_hint": "WhatsApp requires a Node.js bridge — see the WhatsApp messaging docs",
                "setup_fn": name("interactive_setup"),
                "apply_yaml_config_fn": name("_apply_yaml_config"),
                "cron_deliver_env_var": "WHATSAPP_HOME_CHANNEL",
                "standalone_sender_fn": name("_standalone_send"),
                "max_message_length": 4096,
                "emoji": "💬",
                "allow_update_command": true,
                "platform_hint": name("_PLATFORM_HINT"),
                "display_tier": "medium",
            });
            plug_in(&context, FOLDER, about).await
        }
    ),
];

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{FOLDER}.adapter:{name}"))
}

/// The number of the program in a line of `netstat`, when it waits for calls at this place.
fn listener<'t>(line: &'t str, end: &str) -> Option<&'t str> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let [_, place, _, state, program, ..] = parts[..] else {
        return None;
    };
    (state == "LISTENING" && place.ends_with(end)).then_some(program)
}

/// The files where the other profiles keep the number of their bridge.
fn records_of_others(home: &Path) -> Vec<std::path::PathBuf> {
    let folders = home.parent().and_then(|all| fs::read_dir(all).ok());
    let folders = folders.into_iter().flatten().filter_map(Result::ok);
    folders
        .map(|folder| folder.path())
        .filter(|folder| folder != home)
        .map(|folder| folder.join("platforms/whatsapp/bridge_port"))
        .filter(|record| record.exists())
        .collect()
}

/// `None` when the library is there. Otherwise the reason, and whether a later try can help.
async fn get_aiohttp(load: &Live<'_>) -> Step<Option<Tuple<(String, bool)>>> {
    let missing = ["builtins:ImportError"];
    let answer = |why: String, is_later: bool| {
        Ok(Some(Tuple {
            items: (why, is_later),
        }))
    };
    match load.call::<IgnoredAny>("", ()).await {
        Ok(_) => return Ok(None),
        Err(error) if !is_a(load, &error, &missing).await? => return Err(error),
        // The library is there and does not work. Only the user can repair it.
        Err(error) if !is_a(load, &error, &["builtins:ModuleNotFoundError"]).await? => {
            return answer(error.text().to_string(), false);
        }
        Err(_) => (),
    }
    let root = load.other("pm.paths:repo_root").part_of("", ()).await?;
    let is_allowed = load.other("pm.install:lazy_installs_allowed");
    let mut can_install = is_true(&is_allowed.call("", ()).await?);
    if can_install {
        let is_own = load.other("pm.environments:running_from_selected_environment");
        can_install = is_true(&is_own.call("", [&root]).await?)
            || load
                .other("pm.environments_adopt:restart_needed")
                .make("", [&root])
                .await?
                .is_some();
    }
    let install = load.other("pm.extras:ensure_import");
    if let Err(error) = install.call::<IgnoredAny>("", ["sms"]).await {
        let known = [
            "builtins:RuntimeError",
            "builtins:OSError",
            "builtins:ValueError",
        ];
        if !is_a(load, &error, &known).await? {
            return Err(error);
        }
        let why = error.text().to_string();
        let why = if why.is_empty() {
            error.class_name().to_owned()
        } else {
            why
        };
        return answer(why, can_install);
    }
    match load.call::<IgnoredAny>("", ()).await {
        Ok(_) => Ok(None),
        Err(error) if is_a(load, &error, &missing).await? => answer(
            format!("{} after installing the sms extra", error.text()),
            false,
        ),
        Err(error) => Err(error),
    }
}

/// Whether Node.js works here. The bridge is a program for it.
async fn has_node(near: &Live<'_>) -> Step<bool> {
    let slow = own(near, "_node_probe_tls");
    slow.set("timed_out", false).await?;
    let node: Value = own(near, "find_node_executable").call("", ["node"]).await?;
    if !is_true(&node) {
        // The adapter installs it later, when it connects.
        return near.function("pm:lazy_installs_allowed", ()).await;
    }
    let mut about = named(&own(near, "_RUN_TEXT")).await?;
    about["timeout"] = 5.into();
    about["check"] = false.into();
    about["env"] = json!(own(near, "with_hermes_node_path").part_of("", ()).await?);
    let run = async {
        let run = own(near, "subprocess.run");
        let program = run.part_of_named("", [(node, "--version")], about).await?;
        program.field::<i64>("returncode").await
    };
    let error = match run.await {
        Ok(code) => return Ok(code == 0),
        Err(error) => error,
    };
    if is_a(near, &error, &["subprocess:TimeoutExpired"]).await? {
        slow.set("timed_out", true).await?;
        return Ok(false);
    }
    let known = ["builtins:OSError", "subprocess:SubprocessError"];
    if is_a(near, &error, &known).await? {
        Ok(false)
    } else {
        Err(error)
    }
}

async fn begin_adapter(bot: &Live<'_>) -> Step<()> {
    begin(bot, bot.other("gateway.config:Platform.WHATSAPP")).await?;
    let class = own(bot, "WhatsAppAdapter");
    let folder: Option<HermesPath> = class.field("_DEFAULT_BRIDGE_DIR").await?;
    let folder = match folder {
        Some(folder) => folder,
        None => {
            let find = "gateway.platforms.whatsapp_common:resolve_whatsapp_bridge_dir";
            let folder: HermesPath = bot.function(find, ()).await?;
            // The `__setattr__` of a class is for its objects.
            let given = (&class, "_DEFAULT_BRIDGE_DIR", &folder);
            bot.function::<IgnoredAny>("builtins:setattr", given)
                .await?;
            folder
        }
    };
    let (extra, known) = settings_of(bot).await?;
    let setting = |key: &str| known.get(key).cloned().unwrap_or_default();
    let home = bot
        .other("hermes_constants:get_hermes_home")
        .part_of("", ())
        .await?;
    let port = bot.other("plugins.platforms.whatsapp.bridge_ownership:standalone_bridge_port");
    let port = port
        .call::<Value>("", (&home, setting("bridge_port")))
        .await;
    let port = match port {
        Err(error) if is_a(bot, &error, &["builtins:ValueError"]).await? => {
            tracing::warn!("[whatsapp] {}; using port {PORT}", error.text());
            PORT.into()
        }
        port => port?,
    };
    let script = known.get("bridge_script").cloned();
    let script =
        script.unwrap_or_else(|| folder.path.join("bridge.js").display().to_string().into());
    let policy = async |key: &str, variable: &str| {
        let read = own(bot, "_extra_or_secret");
        let policy: Value = read.call("", (&extra, key, variable, "pairing")).await?;
        Ok::<_, HermesError>(strip(&str_of(&policy)).to_lowercase())
    };
    let read = own(bot, "_wenv");
    let people = Tuple {
        items: ("WHATSAPP_ALLOWED_USERS",),
    };
    let people: Value = bot
        .call("_select_dm_allowlist", (&extra, people, &read))
        .await?;
    let keys = Tuple {
        items: ("group_allow_from", "groupAllowFrom"),
    };
    let variables = Tuple {
        items: ("WHATSAPP_GROUP_ALLOW_FROM", "WHATSAPP_GROUP_ALLOWED_USERS"),
    };
    let groups = bot
        .part_of("_select_allowlist", (&extra, keys, variables, &read))
        .await?;
    let groups: Value = groups.value(1).await?;
    let says_read = match setting("send_read_receipts") {
        Value::Bool(says) => says,
        says if !is_true(&says) => false,
        says => {
            let says = str_of(&says);
            matches!(
                strip(&says).to_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        }
    };
    let mut fields = json!({
        "_profile_home": home,
        "_bridge_port": port,
        "_bridge_script": script,
        "_session_path": own(bot, "_session_dir").part_of("", [&extra]).await?,
        "_reply_prefix": setting("reply_prefix"),
        "_web_version_pin": setting("web_version"),
        "_dm_policy": policy("dm_policy", "WHATSAPP_DM_POLICY").await?,
        "_allow_from": bot.part_of("_coerce_allow_list", [people]).await?,
        "_group_policy": policy("group_policy", "WHATSAPP_GROUP_POLICY").await?,
        "_group_allow_from": bot.part_of("_coerce_allow_list", [groups]).await?,
        "_send_read_receipts": says_read,
        "_mention_patterns": bot.part_of("_compile_mention_patterns", ()).await?,
        "_message_queue": new("asyncio:Queue", (), json!({})),
        "_bridge_token": "",
    });
    for name in [
        "_bridge_probe_timed_out",
        "_bridge_holder_unproven",
        "_shutting_down",
    ] {
        fields[name] = false.into();
    }
    for name in [
        "_bridge_process",
        "_foreign_bridge_session",
        "_session_desync_message",
        "_bridge_log_fh",
        "_bridge_log",
        "_poll_task",
        "_http_session",
    ] {
        fields[name] = Value::Null;
    }
    fill(bot, fields).await?;
    // Parts of one long text come as many messages, and the adapter waits a short time for all of them.
    bot.call("_configure_text_batch_delays", ()).await
}
