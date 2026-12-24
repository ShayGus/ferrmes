//! The settings of the gateway: the file of the profile, the variables that come from it, and the settings of a channel.

use serde_json::{Value, json};

use super::super::{
    served::homes::folder,
    tools::{attributes, or_log, or_nothing, plain_name, quiet, some},
};
use crate::gateway::{
    access::{
        ask::{Done, must, set_variable, variable},
        dictionary::{Dictionary, field, is_dictionary},
    },
    busy::{NONE, made},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Object, Tuple, is_true, is_word},
    },
};

const HOME: &str = "gateway.run:_hermes_home";
const LOAD: &str = "gateway.run:_load_gateway_config";
const LOAD_FILE: &str = "gateway.run:_load_bridge_config";
const FROM_FILE: &str = "hermes_cli.config_effective:load_user_config_effective";
const OTHER_HOME: &str = "gateway.run:get_hermes_home_override";
const MARKER: &str = "gateway.run:_planned_restart_notification_path";
const OF_PLATFORM: &str = ".platform.value";
/// Words for "the folder of the gateway". `hermes_cli.terminal_env:TERMINAL_CWD_PLACEHOLDERS` of Hermes.
const NO_PLACES: [&str; 3] = [".", "auto", "cwd"];
const STEPS: &str = "HERMES_MAX_ITERATIONS";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(
        "gateway.run:_home_target_env_var",
        |call, platform_name: String| async {
            let own = "cron.scheduler_delivery:_resolve_home_env_var";
            let own: Value = Live::name(call, own).call("", [&platform_name]).await?;
            Ok(if is_true(&own) {
                own
            } else {
                format!("{}_HOME_CHANNEL", platform_name.to_uppercase()).into()
            })
        }
    ),
    flow!(
        "gateway.run:_home_thread_env_var",
        |call, platform_name: Value| async {
            let chat = Live::name(call, "gateway.run:_home_target_env_var");
            let chat: String = chat.call("", [platform_name]).await?;
            Ok(format!("{chat}_THREAD_ID"))
        }
    ),
    plain!(
        "gateway.run:_restart_notification_pending",
        &[HOME],
        |call| {
            let home: HermesPath = call.need(HOME)?;
            home.path.join(".restart_notify.json").exists()
        }
    ),
    plain!("gateway.run:_platform_config_key", &[OF_PLATFORM], |call| {
        let app: Value = call.need(OF_PLATFORM)?;
        if is_word(&app, "local") {
            "cli".into()
        } else {
            app
        }
    }),
    plain!(
        "gateway.cwd_placeholder:resolve_placeholder_terminal_cwd",
        &[],
        |_call,
         configured_cwd: Value,
         terminal_backend: Value,
         messaging_cwd: Value,
         docker_mount_cwd_to_workspace: Value,
         home_fallback: Value| {
            let mounts = is_true(&docker_mount_cwd_to_workspace);
            let asked = or_nothing(&messaging_cwd);
            match (or_nothing(&configured_cwd), strip(&asked)) {
                (place, _) if !place.is_empty() && !NO_PLACES.contains(&place.as_str()) => {
                    place.into()
                }
                (_, asked) => match plain_name(&terminal_backend).as_str() {
                    "" | "local" if asked.is_empty() => home_fallback,
                    "" | "local" => asked.into(),
                    "docker" if mounts && !asked.is_empty() && !NO_PLACES.contains(&asked) => {
                        asked.into()
                    }
                    // The other backends have a folder of their own.
                    _ => Value::Null,
                },
            }
        }
    ),
    flow!(MARKER, |call| async {
        let find = Live::name(call, "gateway.restart_notice:planned_restart_marker_path");
        find.call::<Value>("", [Object::name(HOME)]).await
    }),
    flow!(
        "gateway.run:_planned_restart_notification_pending",
        |call| async {
            let marker: HermesPath = Live::name(call, MARKER).call("", ()).await?;
            Ok(marker.path.exists())
        }
    ),
    flow!(
        "gateway.run:_reload_runtime_env_preserving_config_authority",
        |call| async {
            let load = Live::name(call, "gateway.run:load_hermes_dotenv");
            // With more than one profile the keys come with each turn, and no other profile sees them.
            let many = "agent.secret_scope:is_multiplex_active";
            if !load.function::<bool>(many, ()).await? {
                let program = made("gateway.run:project_root_str", &NONE);
                let named = json!({
                    "hermes_home": Object::name(HOME),
                    "project_env": made("pathlib:Path", &(program, ".env")),
                });
                load.call_named::<Value>("", (), named).await?;
            }
            let steps = "gateway.run:_bridge_max_turns_from_config";
            load.function::<Value>(steps, [Object::name(HOME)])
                .await
                .map(drop)
        }
    ),
    flow!(
        "gateway.run:_bridge_max_turns_from_config",
        |call, home: HermesPath| async {
            let near = Live::argument(call, "home");
            // The variables belong to the profile that started the program.
            let is_other = "gateway.platforms._shared:profile_scoped";
            if near.function::<bool>(is_other, ()).await? {
                return Ok(());
            }
            let Some(config) = file_of(&near, home).await? else {
                return Ok(());
            };
            let part = |name: &str| field(&config, name).cloned().unwrap_or_else(|| json!({}));
            let steps = "gateway.run:_bridge_max_turns_to_env";
            near.function::<Value>(steps, [part("agent")]).await?;
            let names = Object::name("gateway.run:_SESSIONS_ENV_BRIDGE");
            let bridge = "gateway.run:_bridge_section_to_env";
            near.function::<Value>(bridge, (part("sessions"), names))
                .await
                .map(drop)
        }
    ),
    flow!("gateway.run:_current_max_iterations", |call| async {
        let near = Live::name(call, OTHER_HOME);
        let reload = "gateway.run:_reload_runtime_env_preserving_config_authority";
        near.function::<Value>(reload, ()).await?;
        let home: Value = near.call("", ()).await?;
        let steps = if is_true(&home) {
            let path = HermesPath {
                path: folder(&home),
            };
            let config = file_of(&near, path).await?.unwrap_or_default();
            let agent = field(&config, "agent").and_then(|agent| field(agent, "max_turns"));
            agent.cloned().unwrap_or_default()
        } else {
            json!(variable(&near, STEPS).await?)
        };
        Ok(made("hermes_cli.config:resolve_turn_limit", &[steps]))
    }),
    flow!(
        "gateway.run:_bridge_section_to_env",
        |call, section: Value, mapping: Dictionary| async {
            let mut values = Dictionary::default();
            let section = Dictionary::or_empty(Some(&section));
            for (key, name) in mapping.0 {
                if let Some(value) = section.get(&key) {
                    values.set(name, str_of(value).into());
                }
            }
            if values.0.is_empty() {
                return Ok(());
            }
            let all = Live::name(call, "os:environ.update");
            all.call::<Value>("", [values]).await.map(drop)
        }
    ),
    flow!(
        "gateway.run:_bridge_max_turns_to_env",
        |call, agent_cfg: Value| async {
            let agent = Dictionary::or_empty(Some(&agent_cfg));
            let Some(steps) = agent.named("max_turns") else {
                return Ok(());
            };
            // An empty setting is the normal limit, and the word `None` would be no limit.
            let steps = Some(steps).filter(|steps| !steps.is_null()).map(str_of);
            let near = Live::name(call, "os:environ");
            set_variable(&near, STEPS, steps.as_deref()).await
        }
    ),
    flow!(LOAD_FILE, |call| async {
        let snapshot = "agent.safe_worker_policy:worker_config_snapshot";
        let snapshot = Live::name(call, snapshot).make("", ()).await?;
        // A worker with fewer rights must not read the file.
        Ok(match snapshot {
            Some(snapshot) => json!(snapshot),
            None => made(FROM_FILE, &[Object::argument("config_path")]),
        })
    }),
    flow!("gateway.run:load_gateway_config_for_runner", |call| async {
        for_gateway(&Live::name(call, "gateway.run:load_gateway_config")).await
    }),
    flow!("gateway.run:_gateway_config_home", |call| async {
        let near = Live::name(call, OTHER_HOME);
        home_of(&near).await
    }),
    flow!(LOAD, |call, config_path: Option<Value>| async {
        let near = Live::name(call, FROM_FILE);
        let path = if let Some(path) = config_path {
            path
        } else {
            let home = near.other("gateway.run:_gateway_config_home");
            let home: HermesPath = home.call("", ()).await?;
            let path = home.path.join("config.yaml");
            json!(HermesPath { path })
        };
        let config = near.make("", [&path]).await;
        let line = format!(
            "Could not load gateway config from {}",
            folder(&path).display()
        );
        Ok(match or_log(config, &line)? {
            Some(config) => json!(config),
            None => json!({}),
        })
    }),
    flow!("gateway.run:_resolve_gateway_model", |call| async {
        let near = Live::name(call, "hermes_cli.anon_auth:trial_model");
        let config = match Live::optional(call, "config") {
            Some(config) => config,
            None => near.other(LOAD).part_of("", ()).await?,
        };
        let model: Value = config.call("get", ["model"]).await?;
        let model = if is_dictionary(&model) {
            let name = |name| field(&model, name).and_then(some);
            name("default").or_else(|| field(&model, "model")).cloned()
        } else {
            Some(model)
        };
        match model.filter(|model| model.is_string() && is_true(model)) {
            Some(model) => Ok(model),
            None => near.call("", ()).await,
        }
    })
    .keeps(&["config"]),
    plain!(
        "gateway.run:_channel_override_lookup_keys",
        &[],
        |_call, chat_id: Value, thread_id: Value, parent_id: Value| {
            places([&chat_id, &thread_id, &parent_id])
        }
    ),
    flow!(
        "gateway.run:_get_channel_override",
        |call, chat_id: Value, thread_id: Value, parent_id: Value| async {
            let config = Live::argument(call, "config");
            let platform = Object::argument("platform");
            let Some(all) = config.child("platforms").await? else {
                return Ok(None);
            };
            let Some(of_app) = all.make("get", [platform]).await? else {
                return Ok(None);
            };
            let Some(channels) = of_app.child("channel_overrides").await? else {
                return Ok(None);
            };
            if !channels.is_true().await? {
                return Ok(None);
            }
            for key in places([&chat_id, &thread_id, &parent_id]) {
                if let Some(channel) = channels.make("get", [key]).await? {
                    return Ok(Some(channel));
                }
            }
            Ok(None)
        }
    )
    .keeps(&["config", "platform"]),
    flow!("gateway.run:_resolve_hermes_bin", |call| async {
        // The program that runs now comes first. Another `hermes` on the path can be a wrong one.
        let find = Live::name(call, "importlib.util:find_spec");
        if quiet(find.make("", ["hermes_cli"]).await)?
            .flatten()
            .is_some()
        {
            let python: Value = find.other("sys:executable").field("").await?;
            return Ok(json!([python, "-m", "hermes_cli.main"]));
        }
        let program: Value = find.function("shutil:which", ["hermes"]).await?;
        Ok(some(&program).map_or(Value::Null, |program| json!([program])))
    }),
    flow!(
        "gateway.run:_own_policy_open_startup_violation",
        |call| async { open_to_all(&Live::argument(call, "config")).await }
    )
    .keeps(&["config"]),
    flow!(
        "gateway.run:_platform_has_bot_credential",
        |call, platform: Value| async {
            has_key(&Live::argument(call, "platform_config"), &platform).await
        }
    )
    .keeps(&["platform_config"]),
];

/// The settings in the folder of a profile. `None` means that there is no file, or that nobody can read it.
async fn file_of(near: &Live<'_>, home: HermesPath) -> Done<Option<Value>> {
    let path = home.path.join("config.yaml");
    let path = HermesPath { path };
    let is_there = "gateway.run:config_exists";
    if !near.function::<bool>(is_there, [&path]).await? {
        return Ok(None);
    }
    quiet(near.function(LOAD_FILE, [path]).await)
}

/// The folder of the profile whose settings count now.
async fn home_of(near: &Live<'_>) -> Done<HermesPath> {
    let home: Value = near.function(OTHER_HOME, ()).await?;
    if is_true(&home) {
        let path = folder(&home);
        return Ok(HermesPath { path });
    }
    near.other(HOME).field("").await
}

/// The ids for the settings of a channel. The settings of the chat itself come first.
fn places(ids: [&Value; 3]) -> Vec<String> {
    let mut places = Vec::new();
    for id in ids.into_iter().filter_map(some).map(str_of) {
        if !places.contains(&id) {
            places.push(id);
        }
    }
    places
}

/// The settings for the whole gateway. With more than one profile they come from the main profile, also when another
/// profile started the program.
async fn for_gateway<'a>(load: &Live<'a>) -> Done<Live<'a>> {
    const MANY: &str = "multiplex_profiles";
    let config = load.part_of("", ()).await?;
    let mode = |name: &str| load.other(&format!("hermes_cli.gateway_multiplex_mode:{name}"));
    let decision = mode("resolve_multiplex_mode").make("", [&config]).await?;
    mode("log_multiplex_decision")
        .call::<Value>("", [decision])
        .await?;
    if !config.is_on(MANY).await? {
        return Ok(config);
    }
    let set = load.function::<Value>("agent.secret_scope:set_multiplex_active", [true]);
    let line = "could not set multiplex-active before primary config load";
    or_log(set.await, line)?;
    let root = load.function::<Value>("hermes_constants:get_default_hermes_root", ());
    let Some(root) = quiet(root.await)? else {
        return Ok(config);
    };
    let scope = load.other("gateway.run:_profile_runtime_scope");
    let root = made("pathlib:Path", &[root]);
    let own = scope.within("", [root], load.part_of("", ())).await;
    let line = "multiplex default-scope config reload failed; using unscoped load";
    let Some(own) = or_log(own, line)? else {
        return Ok(config);
    };
    let many: Value = config.field(MANY).await?;
    own.set(MANY, many).await?;
    Ok(own)
}

/// Whether a variable has a word for yes.
fn is_yes(text: &str) -> bool {
    ["true", "1", "yes"].contains(&text.to_lowercase().as_str())
}

/// The first app that lets everybody in without the setting that allows this. The gateway does not start then.
async fn open_to_all(config: &Live<'_>) -> Done<Option<String>> {
    let find = "hermes_cli.plugins:discover_plugins";
    quiet(config.function::<Value>(find, ()).await)?;
    let Some(all) = config.child("platforms").await? else {
        return Ok(None);
    };
    let read = config.other("gateway.run:_getenv");
    let value = async |name: &Value, default: &str| -> Done<String> {
        if !is_true(name) {
            return Ok(default.to_owned());
        }
        let value: Value = read.call("", (name, default)).await?;
        Ok(some(&value).map_or_default(str_of))
    };
    for row in all.part_of("items", ()).await?.items().await? {
        let platform = must(row.item(0).await?)?;
        let settings = must(row.item(1).await?)?;
        if !settings.is_on("enabled").await? {
            continue;
        }
        let names = "gateway.run:_own_policy_envs";
        let names: Option<Tuple<[Value; 3]>> = config.function(names, [&platform]).await?;
        let Some(Tuple {
            items: [private, group, everybody],
        }) = names
        else {
            continue;
        };
        let extra: Option<Value> = settings.known_field("extra").await?;
        let extra = extra.unwrap_or_default();
        let mut is_open = false;
        for (key, name) in [("dm_policy", &private), ("group_policy", &group)] {
            let policy = match field(&extra, key).and_then(some) {
                Some(policy) => str_of(policy),
                None => value(name, "pairing").await?,
            };
            is_open = is_open || strip(&policy).to_lowercase() == "open";
        }
        if !is_open
            || is_yes(&value(&"GATEWAY_ALLOW_ALL_USERS".into(), "").await?)
            || is_yes(&value(&everybody, "").await?)
        {
            continue;
        }
        let platform = str_of(&platform.field("value").await?);
        return Ok(Some(format!(
            "{platform}: open policy without allow-all opt-in"
        )));
    }
    Ok(None)
}

/// Whether the settings of an app have a key for its bot. Without one the gateway does not try again.
async fn has_key(settings: &Live<'_>, platform: &Value) -> Done<bool> {
    if is_word(platform, "whatsapp") {
        let find = "hermes_constants:get_hermes_dir";
        let names = ("platforms/whatsapp/session", "whatsapp/session");
        let normal: Value = settings.function(find, names).await?;
        let own: Value = settings.call("extra.get", ("session_path", normal)).await?;
        return Ok(folder(&own).join("creds.json").exists());
    }
    let names = settings.other("gateway.config:PLATFORM_TOKEN_ENV_NAMES");
    if !names.says("__contains__", [platform]).await? {
        return Ok(true);
    }
    let [token, key, extra] = attributes(settings, ["token", "api_key", "extra"]).await?;
    let is_text = |value: &Value| value.as_str().is_some_and(|text| !strip(text).is_empty());
    if is_text(&token) || is_text(&key) {
        return Ok(true);
    }
    // Matrix can also use a password. Its adapter needs all three values.
    let is_set = |name: &str| {
        let value = field(&extra, name).and_then(some);
        value.is_some_and(|value| !strip(&str_of(value)).is_empty())
    };
    Ok(is_word(platform, "matrix")
        && ["homeserver", "user_id", "password"]
            .into_iter()
            .all(is_set))
}
