//! The variables of a profile. It is `hermes_cli.profile_env`.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::dotenv;
use crate::{
    helpers::{
        homes::{key, of_routing},
        paths::text,
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, Bytes},
    },
    step::Step,
};

macro_rules! profile {
    ($name:literal) => {
        concat!("hermes_cli.profile_env:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(
        "hermes_constants:is_launch_only_env_key",
        &[],
        |call, name: String| { is_of_launch(&name) }
    ),
    flow!(profile!("is_global_env"), |call, name: String| async move {
        Ok::<_, HermesError>(is_global(&name))
    })
    .alone(),
    flow!(
        profile!("is_process_home"),
        |call, hermes_home: AnyPath| async move {
            is_of_process(&Live::name(call, CACHE), &hermes_home.0).await
        }
    )
    .alone(),
    flow!(
        profile!("global_env_snapshot"),
        |call, home: Option<AnyPath>| async move {
            let all: Value = Live::name(call, "builtins:dict")
                .call("", [Live::name(call, "os:environ")])
                .await?;
            let mut all = dotenv::table(&all);
            all.retain(|name, _| is_global(name));
            if let Some(home) = home {
                all.insert("HERMES_HOME".to_owned(), text(&home.0).into());
            }
            Ok::<_, HermesError>(all)
        }
    )
    .alone(),
    flow!(profile!("env_file_generation"), |call| async {
        Live::name(call, GENERATION).field::<i64>("").await
    }),
    flow!(profile!("invalidate_env_file_cache"), |call,
                                                  env_path: Option<
        AnyPath,
    >| async move {
        let near = Live::name(call, CACHE);
        let work = async {
            let number: i64 = near.other(GENERATION).field("").await?;
            near.other(profile!("__dict__"))
                .put("", "_ENV_FILE_GENERATION", number + 1)
                .await?;
            match env_path {
                None => near.call("clear", ()).await,
                Some(path) => near
                    .call::<Value>("pop", (text(&path.0), Value::Null))
                    .await
                    .map(drop),
            }
        };
        near.other(LOCK).hold("", work).await
    }),
    flow!(
        profile!("_parse_env_text"),
        |call, text: String| async move { parse(&Live::name(call, CACHE), &text).await }
    )
    .alone(),
    flow!(
        profile!("load_env_file"),
        |call, env_path: AnyPath, for_overwrite_check: bool| async move {
            load(&Live::name(call, CACHE), &env_path.0, for_overwrite_check).await
        }
    )
    .alone(),
];

const CACHE: &str = profile!("_ENV_FILE_CACHE");
const LOCK: &str = profile!("_ENV_FILE_CACHE_LOCK");
const GENERATION: &str = profile!("_ENV_FILE_GENERATION");

/// Files in the memory.
const KEPT: usize = 64;

/// A name that only the start of the program can set.
pub(crate) fn is_of_launch(name: &str) -> bool {
    [
        "HERMES_MANAGED_DIR",
        "HERMES_HOME",
        "GATEWAY_STATUS_REPORT_URL",
        "HERMES_INSTALL_STATE_DIR",
        "HERMES_POOL_CLAIM_SECRET",
    ]
    .contains(&name.to_uppercase().as_str())
}

/// A name that is the same for all profiles of the program.
pub(crate) fn is_global(name: &str) -> bool {
    GLOBAL.contains(&name)
        || ["HERMES_KANBAN_", "HERMES_TELEGRAM_", "TERMINAL_"]
            .iter()
            .any(|start| name.starts_with(start))
        || is_of_launch(name)
}

const GLOBAL: [&str; 37] = [
    "HERMES_HOME",
    "HERMES_PROFILE",
    "HERMES_GATEWAY_LOCK_DIR",
    "HERMES_MAX_ITERATIONS",
    "HERMES_API_TIMEOUT",
    "HERMES_REDACT_SECRETS",
    "HERMES_NOUS_TIMEOUT_SECONDS",
    "_HERMES_GATEWAY",
    "HERMES_MANAGED_DIR",
    "PATH",
    "HOME",
    "USER",
    "LANG",
    "LC_ALL",
    "TZ",
    "PWD",
    "SHELL",
    "TMPDIR",
    "VIRTUAL_ENV",
    "PYTHONPATH",
    "SSL_CERT_FILE",
    "HERMES_KANBAN_DB",
    "HERMES_KANBAN_WORKSPACES_ROOT",
    "HERMES_KANBAN_BOARD",
    "API_SERVER_ENABLED",
    "API_SERVER_HOST",
    "API_SERVER_PORT",
    "API_SERVER_CORS_ORIGINS",
    "GATEWAY_RELAY_URL",
    "GATEWAY_RELAY_ENDPOINT",
    "GATEWAY_RELAY_ALLOW_DIRECT_PLATFORMS",
    "GATEWAY_RELAY_PLATFORMS",
    "GATEWAY_RELAY_BOT_IDS",
    "GATEWAY_RELAY_ROUTE_KEYS",
    "GATEWAY_RELAY_INSTANCE_ID",
    "GATEWAY_RELAY_WAKE_URL",
    "GATEWAY_RELAY_DISPLAY_NAME",
];

pub(crate) async fn is_of_process(near: &Live<'_>, home: &Path) -> Step<bool> {
    let own = of_routing(near).await?;
    Ok(key(near, home).await? == key(near, &own).await?)
}

async fn parse(near: &Live<'_>, text: &str) -> Step<Map<String, Value>> {
    let rows = dotenv::assignments(near, text).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?.into())))
        .collect())
}

/// The names and the texts of a file, without the values of variables in them. A file that is not there is empty.
pub(crate) async fn load(
    near: &Live<'_>,
    path: &Path,
    for_check: bool,
) -> Step<Map<String, Value>> {
    let home = path.parent().unwrap_or(Path::new("."));
    if !for_check && super::elsewhere::is_elsewhere(near, home).await? {
        return Ok(Map::new());
    }
    let (cache, lock, name) = (near.other(CACHE), near.other(LOCK), text(path));
    let Ok(raw) = std::fs::read(path) else {
        let work = cache.call::<Value>("pop", (&name, Value::Null));
        lock.hold("", work).await?;
        return Ok(Map::new());
    };
    let kept = async {
        let Some(row) = cache.make("get", [&name]).await? else {
            return Ok(None);
        };
        if row.value::<Bytes>(0).await?.0 != raw {
            return Ok(None);
        }
        cache.call::<Value>("move_to_end", [&name]).await?;
        row.value::<Value>(1).await.map(Some)
    };
    if let Some(known) = lock.hold("", kept).await? {
        return Ok(dotenv::table(&known));
    }
    let secrets = parse(near, &dotenv::decode(&raw, true, true)).await?;
    let keep = async {
        cache
            .put("", &name, json!({"$tuple": [Bytes(raw), secrets]}))
            .await?;
        cache.call::<Value>("move_to_end", [&name]).await?;
        while cache.length().await? > KEPT {
            cache
                .call_named::<Value>("popitem", (), json!({"last": false}))
                .await?;
        }
        Ok(())
    };
    lock.hold("", keep).await?;
    Ok(secrets)
}
