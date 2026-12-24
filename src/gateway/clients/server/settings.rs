//! The file `config.yaml` as the older server reads and writes it.

use std::path::Path;

use serde_json::{Value, json};

use super::own;
use crate::gateway::{
    busy::{NONE, made},
    clients::module,
    commands::step::{Step, except, is_a},
    python::{is_true, str_of, strip, whole_number},
    rules::{Rule, live::Live, macros::flow, values::Set},
    turn::tools::set_all,
};

const SERVER: &str = "tui_gateway.server";
const NO_SETTINGS: &str = "hermes_cli.config_backend:ConfigBackendUnavailable";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.server:_ws_orphan_setting",
        |call, env_var: String, default: f64| async {
            let key = Live::argument(call, "cfg_key");
            let raw: Option<String> = own(&key, "os.environ.get").call("", [env_var]).await?;
            let raw = match raw.filter(|raw| !strip(raw).is_empty()) {
                Some(raw) => json!(raw),
                None => except(dashboard_setting(&key).await)?.unwrap_or_default(),
            };
            let seconds = match &raw {
                Value::Null => Some(default),
                // `float(value)` of Python knows more texts than Rust.
                raw => except(key.function::<f64>("builtins:float", [raw]).await)?.ok(),
            };
            Ok(seconds.unwrap_or(default).max(0.0))
        }
    ),
    flow!(
        "tui_gateway.server:_resolve_ws_orphan_reap_grace",
        |call| async {
            let read = Live::name(call, "tui_gateway.server:_ws_orphan_setting");
            let known = (
                "HERMES_TUI_WS_ORPHAN_REAP_GRACE_S",
                "ws_orphan_reap_grace_s",
                20.0,
            );
            read.call::<Value>("", known).await
        }
    ),
    flow!("tui_gateway.server:_display_cfg", |call| async {
        let read = Live::name(call, "tui_gateway.server:_load_cfg");
        let display = read
            .part_of("", NONE)
            .await?
            .make("get", ["display"])
            .await?;
        if let Some(display) = display
            && display.is_one_of(&["builtins:dict"]).await?
        {
            return Ok(json!(display));
        }
        Ok(json!({}))
    }),
    flow!("tui_gateway.server:_active_config_path", |call| async {
        let find = Live::name(call, "tui_gateway.server:get_hermes_home_override");
        let other: Value = find.call("", NONE).await?;
        let home = match other.as_str().filter(|home| !home.is_empty()) {
            Some(home) => json!(home),
            None => json!(own(&find, "_hermes_home")),
        };
        find.other("pathlib:Path")
            .make("", (home, "config.yaml"))
            .await
    }),
    flow!("tui_gateway.server:_load_cfg_raw", |call| async {
        let server = module(&Live::name(call, "tui_gateway.server:_cfg_lock"), SERVER).await?;
        match read_as_written(&server).await {
            Err(error) if !error.is_cancel() || is_a(&server, &error, &[NO_SETTINGS]).await? => {
                // It reads as empty settings, and nobody can write it back.
                server
                    .other("hermes_cli.config_read_errors:FailedConfigRead")
                    .part_of_named("", NONE, json!({"error": error}))
                    .await
            }
            settings => settings,
        }
    }),
    flow!("tui_gateway.server:_load_cfg", |call| async {
        let read = Live::name(
            call,
            "hermes_cli.config_effective:load_user_config_effective",
        );
        let load = async {
            let path = own(&read, "_active_config_path").part_of("", NONE).await?;
            read.make("", [path]).await
        };
        Ok(match except(load.await)? {
            Ok(settings) => json!(settings),
            Err(_) => json!({}),
        })
    }),
    flow!("tui_gateway.server:_save_cfg", |call| async {
        let settings = Live::argument(call, "cfg");
        let path = own(&settings, "_active_config_path")
            .part_of("", NONE)
            .await?;
        settings
            .other("hermes_cli.config:atomic_config_replace")
            .call::<Value>("", (&path, &settings))
            .await?;
        let is_file = settings.other("hermes_cli.config_backend:supports_file_tooling");
        if !is_file.part_of("", NONE).await?.is_true().await? {
            // Such a store can refuse a part. So the next one reads what it took.
            return own(&settings, "_drop_cfg_cache").call("", NONE).await;
        }
        let server = module(&settings, SERVER).await?;
        let keep = async {
            let copy = made("copy:deepcopy", &[&settings]);
            let rows = [("_cfg_cache", copy), ("_cfg_path", json!(path))];
            set_all(&server, &rows).await?;
            let version = settings.other("hermes_cli.config_backend:config_cache_version");
            let sign = except(version.make("", [&path]).await)?;
            server.set("_cfg_sig", sign.unwrap_or_default()).await
        };
        server.hold("_cfg_lock", keep).await
    }),
    flow!("tui_gateway.server:_drop_cfg_cache", |call| async {
        let server = module(&Live::name(call, "tui_gateway.server:_cfg_lock"), SERVER).await?;
        let rows = ["_cfg_cache", "_cfg_sig", "_cfg_path"].map(|name| (name, Value::Null));
        server.hold("_cfg_lock", set_all(&server, &rows)).await
    }),
    flow!("tui_gateway.server:_write_config_changes", |call| async {
        let sets = Live::argument(call, "sets");
        let write = async {
            let path = own(&sets, "_active_config_path").part_of("", NONE).await?;
            let store = sets
                .other("hermes_cli.config_store:ConfigStore.for_path")
                .part_of("", [path])
                .await?;
            let named = json!({"set_keys": sets, "unset_keys": sets.given("unsets")});
            store.call_named::<Value>("patch_keys", NONE, named).await
        };
        let done = write.await;
        own(&sets, "_drop_cfg_cache").call::<()>("", NONE).await?;
        done.map(drop)
    }),
    flow!(
        "tui_gateway.server:_coerce_int_config_value",
        |call, default: Value, min_value: i64| async {
            let value = Live::argument(call, "value");
            Ok(whole(&value, min_value).await?.unwrap_or(default))
        }
    ),
    flow!(
        "tui_gateway.server:_load_dashboard_process_isolation_config",
        |call| async {
            let any = Live::name(call, "tui_gateway.server:_load_cfg");
            let settings = match any.given_or_none("cfg") {
                Some(settings) => settings,
                None => any.part_of("", NONE).await?,
            };
            isolation(&settings).await
        }
    ),
    flow!(
        "tui_gateway.server:_configured_cwd_from_cfg",
        |call, cfg: Value| async {
            let any = Live::argument(call, "cfg");
            let folder = &cfg["terminal"]["cwd"];
            let folder = if is_true(folder) {
                str_of(folder)
            } else {
                String::new()
            };
            let folder = strip(&folder);
            let words: Set<String> = own(&any, "_CWD_PLACEHOLDERS").field("").await?;
            if folder.is_empty() || words.items.iter().any(|word| word == folder) {
                return Ok(None);
            }
            let folder = any
                .function::<String>("os.path:expanduser", [folder])
                .await?;
            let folder: String = any.function("os.path:abspath", [folder]).await?;
            Ok(Some(folder).filter(|folder| Path::new(folder).is_dir()))
        }
    ),
    flow!("tui_gateway.server:_profile_configured_cwd", |call| async {
        let Some(home) = Live::optional(call, "profile_home") else {
            return Ok(None);
        };
        let read = async {
            let path = home.other("pathlib:Path");
            let path = path.part_of("", (&home, "config.yaml")).await?;
            let is_there = own(&home, "config_exists").part_of("", [&path]).await?;
            if !is_there.is_true().await? {
                return Ok(None);
            }
            let settings = home
                .other("hermes_cli.config_effective:load_user_config_effective")
                .make("", [path])
                .await?;
            own(&home, "_configured_cwd_from_cfg")
                .make("", [settings])
                .await
        };
        match read.await {
            Err(error) if is_a(&home, &error, &[NO_SETTINGS]).await? => {
                let form = "terminal.cwd of %s unavailable: %s";
                let known = (form, &home, error.field("code"));
                own(&home, "logger").call::<()>("warning", known).await?;
                Ok(None)
            }
            folder => Ok(except(folder)?.unwrap_or_default()),
        }
    }),
    flow!("tui_gateway.server:_launch_configured_cwd", |call| async {
        let read = Live::name(call, "tui_gateway.server:_profile_configured_cwd");
        let home = made("pathlib:Path", &[own(&read, "_hermes_home")]);
        read.make("", [home]).await
    }),
];

async fn dashboard_setting(key: &Live<'_>) -> Step<Value> {
    let all = key.other("hermes_cli.config:load_config");
    let all = all.part_of("", NONE).await?;
    let Some(part) = all.make("get", ["dashboard"]).await? else {
        return Ok(Value::Null);
    };
    if !part.is_true().await? {
        return Ok(Value::Null);
    }
    part.call("get", [key]).await
}

/// The settings with nothing added, so that they can go back to the file.
async fn read_as_written<'a>(server: &Live<'a>) -> Step<Live<'a>> {
    let path = server.part_of("_active_config_path", NONE).await?;
    let version = server.other("hermes_cli.config_backend:config_cache_version");
    let sign = match version.make("", [&path]).await {
        Err(error) if is_a(server, &error, &["builtins:FileNotFoundError"]).await? => None,
        sign => sign?,
    };
    let known = async {
        let Some(kept) = server.child("_cfg_cache").await? else {
            return Ok(None);
        };
        let is_same = async |name: &str, value: Value| {
            let kept = server.child(name).await?;
            server.function::<bool>("operator:eq", (kept, value)).await
        };
        if !is_same("_cfg_sig", json!(sign)).await? || !is_same("_cfg_path", json!(path)).await? {
            return Ok(None);
        }
        server.other("copy:deepcopy").make("", [kept]).await
    };
    if let Some(known) = server.hold("_cfg_lock", known).await? {
        return Ok(known);
    }
    let is_there = server.other("hermes_cli.config_backend:config_exists");
    let settings = if is_there.part_of("", [&path]).await?.is_true().await? {
        let read = server.other("hermes_cli.config:read_user_config_raw");
        read.part_of("", [&path]).await?
    } else {
        server.other("builtins:dict").part_of("", NONE).await?
    };
    let rows = [
        ("_cfg_cache", made("copy:deepcopy", &[&settings])),
        ("_cfg_sig", json!(sign)),
        ("_cfg_path", json!(path)),
    ];
    server.hold("_cfg_lock", set_all(server, &rows)).await?;
    Ok(settings)
}

/// `int(value)`, if it is not smaller than `least`.
async fn whole(value: &Live<'_>, least: i64) -> Step<Option<Value>> {
    match value.function::<Value>("builtins:int", [value]).await {
        Ok(number) => {
            Ok(Some(number)
                .filter(|number| whole_number(number).is_none_or(|number| number >= least)))
        }
        Err(error)
            if is_a(
                value,
                &error,
                &["builtins:TypeError", "builtins:ValueError"],
            )
            .await? =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Whether each turn of the web page runs in a program of its own.
async fn isolation(settings: &Live<'_>) -> Step<Value> {
    let is_dict = settings.is_one_of(&["builtins:dict"]).await?;
    let part: Value = if is_dict {
        settings.call("get", ["dashboard"]).await?
    } else {
        Value::Null
    };
    let known = |name: &str| json!(own(settings, name));
    let is_on: Value = own(settings, "is_truthy_value")
        .call_named(
            "",
            [&part["turn_isolation"]],
            json!({"default": known("_DASHBOARD_TURN_ISOLATION_DEFAULT")}),
        )
        .await?;
    let mut found = json!({"turn_isolation": is_on});
    for (name, default, least) in [
        (
            "compute_host_heartbeat_secs",
            "_DASHBOARD_COMPUTE_HOST_HEARTBEAT_SECS_DEFAULT",
            1,
        ),
        (
            "compute_host_respawn_max",
            "_DASHBOARD_COMPUTE_HOST_RESPAWN_MAX_DEFAULT",
            0,
        ),
    ] {
        let named = json!({"min_value": least});
        found[name] = own(settings, "_coerce_int_config_value")
            .call_named("", (&part[name], known(default)), named)
            .await?;
    }
    Ok(found)
}
