//! The functions of `hermes_cli.config` that other parts call: they read the settings, the variables and the
//! descriptions of the chat apps.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use serde_json::{Map, Value, json};

use super::{
    Dictionary, backend,
    files::signature,
    layout, path_of_config,
    read::{Ask, AskUser, Settings, all, note_policy, raw, strict, user},
    worker,
};
use crate::{
    helpers::{
        folders::{close, failed},
        homes::active,
        paths::{real, sent, text},
    },
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, Set, Tuple},
    },
    secrets::{env_files, scope},
    step::Step,
};

macro_rules! config {
    ($name:literal) => {
        concat!("hermes_cli.config:", $name)
    };
}

const LOG: &str = config!("logger");

pub(super) const RULES: &[Rule] = &[
    flow!(config!("is_managed"), |call| async {
        super::manager(&Live::name(call, LOG))
            .await
            .map(|name| name.is_some())
    })
    .alone(),
    flow!(config!("get_config_path"), |call| async {
        path_of_config(&Live::name(call, LOG)).await.map(sent)
    })
    .alone(),
    flow!(config!("get_env_path"), |call| async {
        active(&Live::name(call, LOG))
            .await
            .map(|home| sent(home.join(".env")))
    })
    .alone(),
    flow!("hermes_cli._startup_fast:project_root_str", |call| async {
        project(&Live::name(call, LOG))
            .await
            .map(|root| text(&root))
    }),
    flow!(config!("get_project_root"), |call| async {
        project(&Live::name(call, LOG)).await.map(sent)
    })
    .alone(),
    flow!(config!("_secure_dir"), |call, path: AnyPath| async move {
        close(&Live::name(call, LOG), &path.0, None).await
    })
    .alone(),
    flow!(config!("ensure_hermes_home"), |call| async {
        let near = Live::name(call, LOG);
        let ensured = near.other(config!("_HERMES_HOME_ENSURED"));
        layout::initialize(&near, &active(&near).await?, Some(&ensured)).await
    })
    .alone(),
    plain!(config!("_is_env_config_key"), &[], |call, key: String| {
        is_variable(&key)
    }),
    plain!(
        config!("_is_secret_config_key"),
        &[],
        |call, key: String| is_secret(&key)
    ),
    flow!(config!("read_raw_config"), |call| async {
        raw(&Live::name(call, LOG), true, true, None).await
    })
    .alone(),
    flow!(config!("read_raw_config_readonly"), |call| async {
        raw(&Live::name(call, LOG), false, true, None).await
    })
    .alone(),
    flow!(
        config!("require_readable_config_before_write"),
        |call, config_path: Option<AnyPath>| {
            async move {
                let near = Live::name(call, LOG);
                before_write(&near, config_path.map(|path| path.0)).await
            }
        }
    )
    .alone(),
    flow!(config!("_omitted_config_paths"), |call,
                                             existing: Value,
                                             proposed: Value,
                                             prefix: Tuple<
        Vec<String>,
    >| async move {
        let rows = |value: &Value| Dictionary::or_empty(Some(value));
        Ok::<_, HermesError>(omitted(&rows(&existing), &rows(&proposed), &prefix.items))
    }),
    flow!(config!("load_config"), |call| async {
        load(&Live::name(call, LOG), false).await
    })
    .alone(),
    flow!(config!("load_config_readonly"), |call| async {
        load(&Live::name(call, LOG), true).await
    })
    .alone(),
    flow!(config!("load_env"), |call| async {
        variables(&Live::name(call, LOG)).await
    })
    .alone(),
    flow!(
        config!("_note_policy"),
        |call, setter: String, raw: Value| async move {
            note_policy(
                &Live::name(call, LOG),
                &format!("agent.redact:{setter}"),
                &raw,
            )
            .await
        }
    ),
    flow!(
        config!("_scoped_environ_get"),
        |call, key: String| async move { scope::get(&Live::name(call, LOG), &key).await }
    )
    .alone(),
    flow!(config!("get_env_value"), |call, key: String| async move {
        value_of(&Live::name(call, LOG), &key).await
    })
    .alone(),
    flow!(
        config!("apply_terminal_config_to_env"),
        |call, r#override: Option<bool>| async move {
            let near = Live::name(call, LOG);
            let target = Live::optional(call, "env").unwrap_or_else(|| near.other("os:environ"));
            let given: Option<Value> = match Live::optional(call, "config") {
                Some(config) => Some(config.field("").await?),
                None => None,
            };
            for_terminal(&near, &target, given, r#override).await?;
            Ok::<_, HermesError>(target)
        }
    )
    .alone(),
    flow!(config!("platform_manifest_stamp"), |call,
                                               home: Option<
        AnyPath,
    >| async move {
        let near = Live::name(call, LOG);
        let mut items = Vec::new();
        for found in descriptions(&near, home.map(|home| home.0), "user").await? {
            let row = match found.path {
                Ok((path, facts)) => json!(Tuple {
                    items: (
                        found.name,
                        text(&path),
                        Tuple {
                            items: signature(&facts)
                        }
                    )
                }),
                Err(error) => json!(Tuple {
                    items: (found.name, "None", error.class_name())
                }),
            };
            items.push(row);
        }
        Ok::<_, HermesError>(Tuple { items })
    })
    .alone(),
    flow!(
        config!("_platform_manifest_paths"),
        |call, home: Option<AnyPath>, source: String| async move {
            let near = Live::name(call, LOG);
            for found in descriptions(&near, home.map(|home| home.0), &source).await? {
                let row = match found.path {
                    Ok((path, _)) => {
                        let facts = near.other("os:stat").part_of("", [text(&path)]).await?;
                        json!(Tuple {
                            items: (found.name, sent(path), found.needs_kind, facts)
                        })
                    }
                    Err(error) => json!(Tuple {
                        items: (found.name, Value::Null, found.needs_kind, error)
                    }),
                };
                call.give::<Value>(row).await?;
            }
            Ok::<_, HermesError>(())
        }
    )
    .alone(),
    flow!(
        config!("_platform_plugin_manifests"),
        |call, home: Option<AnyPath>, source: String, strict: bool| async move {
            let near = Live::name(call, LOG);
            let skipped = Live::optional(call, "skipped");
            let found = apps(
                &near,
                home.map(|home| home.0),
                &source,
                strict,
                skipped.as_ref(),
            )
            .await?;
            for (name, description) in found {
                call.give::<Value>(Tuple {
                    items: (name, description),
                })
                .await?;
            }
            Ok::<_, HermesError>(())
        }
    )
    .alone(),
    flow!(
        config!("_platform_manifest_env_entries"),
        |call, manifest: Value, optional: bool| async move {
            for entry in entries(&Dictionary::or_empty(Some(&manifest)), optional) {
                call.give::<Value>(Tuple {
                    items: (entry.name, entry.is_secret, entry.more),
                })
                .await?;
            }
            Ok::<_, HermesError>(())
        }
    ),
    flow!(config!("_manifest_secret_envs"), |call,
                                             core: Option<
        Set<String>,
    >| async move {
        let near = Live::name(call, LOG);
        let all: Vec<Tuple<(Value, Value)>> = near
            .other("builtins:list")
            .call("", [Live::argument(call, "manifests")])
            .await?;
        let core = match core {
            Some(core) => core,
            None => {
                near.function(config!("core_declared_env_names"), ())
                    .await?
            }
        };
        let core: BTreeSet<_> = core.items.iter().map(|name| name.to_uppercase()).collect();
        let mut names = BTreeSet::new();
        for row in all {
            for entry in entries(&Dictionary::or_empty(Some(&row.items.1)), true) {
                let kind = entry.more.value("category");
                if entry.is_secret && (!is_true(&kind) || kind == "messaging") {
                    names.insert(entry.name.to_uppercase());
                }
            }
        }
        let items: Vec<_> = names.difference(&core).cloned().collect();
        Ok::<_, HermesError>(Set {
            items,
            is_frozen: true,
        })
    }),
    flow!(
        "hermes_cli.config_provider_env:core_declared_env_names",
        |call| async {
            let near = Live::name(call, "hermes_cli.config_provider_env:_STATIC_NAMES");
            // The first read of this table fills in the names of the providers.
            near.function::<Value>("hermes_cli.config_defaults:OPTIONAL_ENV_VARS.get", [""])
                .await?;
            let mut all: BTreeSet<String> = near
                .field::<Set<String>>("")
                .await?
                .items
                .into_iter()
                .collect();
            let more = near.other("hermes_cli.config_provider_env:_PROVIDER_NAMES");
            all.extend(
                near.other("builtins:list")
                    .call::<Vec<String>>("", [more])
                    .await?,
            );
            Ok::<_, HermesError>(Set {
                items: all.into_iter().collect::<Vec<_>>(),
                is_frozen: true,
            })
        }
    ),
];

/// Reads the settings of the active home with all defaults.
pub(crate) async fn load<'a>(near: &Live<'a>, is_readonly: bool) -> Step<Settings<'a>> {
    let backup = !near
        .other("hermes_cli.config_store:_NO_BACKUPS")
        .call::<bool>("get", ())
        .await?;
    let ask = Ask {
        copy: !is_readonly,
        path: None,
        backup,
        copies: backup,
        strict: false,
    };
    all(near, &ask).await
}

async fn before_write<'a>(near: &Live<'a>, path: Option<PathBuf>) -> Step<Settings<'a>> {
    let path = match path {
        Some(path) => path,
        None => {
            if let Some(settings) = worker(near).await? {
                return Ok(Settings::Kept(settings));
            }
            path_of_config(near).await?
        }
    };
    strict(near, &path).await.map(Settings::New)
}

/// The folder with the code of Hermes.
async fn project(near: &Live<'_>) -> Step<PathBuf> {
    let file: AnyPath = near
        .other("hermes_cli._startup_fast:__file__")
        .field("")
        .await?;
    let folder = real(file.0.parent().unwrap_or(Path::new(".")));
    let parent = folder.parent().unwrap_or(&folder).to_owned();
    let mut places = parent.ancestors().take(2);
    let found = places.find(|place| place.join("hermes_agent/compat").is_dir());
    Ok(found.unwrap_or(&parent).to_owned())
}

/// Names that belong into `.env`, also without an ending that says so.
static VARIABLES: LazyLock<BTreeSet<&str>> =
    LazyLock::new(|| VARIABLE_NAMES.split_whitespace().collect());

const VARIABLE_NAMES: &str = "OPENROUTER_API_KEY OPENAI_API_KEY ANTHROPIC_API_KEY VOICE_TOOLS_OPENAI_KEY EXA_API_KEY \
    PARALLEL_API_KEY FIRECRAWL_API_KEY FIRECRAWL_API_URL FIRECRAWL_GATEWAY_URL TOOL_GATEWAY_URL \
    CONNECTOR_GATEWAY_URL TOOL_GATEWAY_DOMAIN TOOL_GATEWAY_SCHEME TOOL_GATEWAY_USER_TOKEN TAVILY_API_KEY \
    PERPLEXITY_API_KEY API_SERVER_KEY BROWSERBASE_API_KEY BROWSERBASE_PROJECT_ID BROWSER_USE_API_KEY \
    FAL_KEY TELEGRAM_BOT_TOKEN DISCORD_BOT_TOKEN TERMINAL_SSH_HOST TERMINAL_SSH_USER TERMINAL_SSH_KEY \
    SUDO_PASSWORD SLACK_BOT_TOKEN SLACK_APP_TOKEN GITHUB_TOKEN";

fn ends_with_any(text: &str, ends: &[&str]) -> bool {
    ends.iter().any(|end| text.ends_with(end))
}

pub(crate) fn is_variable(key: &str) -> bool {
    let name = key.to_uppercase();
    !key.contains('.')
        && (VARIABLES.contains(name.as_str())
            || ends_with_any(&name, &["_API_KEY", "_TOKEN", "_SECRET"])
            || name.starts_with("TERMINAL_SSH"))
}

pub(crate) fn is_secret(key: &str) -> bool {
    const NAMES: [&str; 15] = [
        "api_key",
        "apikey",
        "key",
        "token",
        "access_token",
        "refresh_token",
        "id_token",
        "secret",
        "client_secret",
        "password",
        "passwd",
        "authorization",
        "private_key",
        "bearer",
        "jwt",
    ];
    let leaf = key
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_lowercase()
        .replace('-', "_");
    if is_variable(key) {
        return !ends_with_any(
            &leaf,
            &["_url", "_host", "_user", "_id", "_domain", "_scheme"],
        );
    }
    NAMES.contains(&leaf.as_str())
        || ends_with_any(
            &leaf,
            &[
                "_api_key",
                "_token",
                "_secret",
                "_password",
                "_key",
                "_access_key",
            ],
        )
}

/// The settings that the new ones do not have any more.
pub(super) fn omitted(old: &Dictionary, new: &Dictionary, prefix: &[String]) -> Vec<String> {
    let mut all = Vec::new();
    for (key, value) in &old.0 {
        let mut path = prefix.to_vec();
        path.push(str_of(key));
        let Some(new) = new.get(key) else {
            all.push(path.join("."));
            continue;
        };
        if let Some(part) = Dictionary::of(value) {
            match Dictionary::of(new) {
                Some(new) => all.extend(omitted(&part, &new, &path)),
                None if part.0.is_empty() => {}
                None => all.push(path.join(".")),
            }
        }
    }
    all
}

/// The variables of the active home.
async fn variables(near: &Live<'_>) -> Step<Map<String, Value>> {
    if worker(near).await?.is_some() {
        return Ok(Map::new());
    }
    let env = env_files::load(near, &active(near).await?.join(".env"), false).await?;
    let secrets = env
        .get("HERMES_REDACT_SECRETS")
        .cloned()
        .unwrap_or_default();
    note_policy(near, "agent.redact:note_env_policy", &secrets).await?;
    Ok(env)
}

/// The value of a variable: of the current task, or of the file of the active home.
pub(crate) async fn value_of(near: &Live<'_>, name: &str) -> Step<Option<Value>> {
    match scope::get(near, name).await? {
        Some(value) => Ok(Some(value)),
        None => Ok(variables(near).await?.remove(name)),
    }
}

/// Gives a program the settings of the terminal as variables.
async fn for_terminal(
    near: &Live<'_>,
    target: &Live<'_>,
    config: Option<Value>,
    wins: Option<bool>,
) -> Step<()> {
    let of_user = async || {
        let ask = AskUser {
            path: None,
            strict: false,
            backup: false,
            copies: None,
        };
        user(near, &ask)
            .await
            .map(|settings| settings.value("terminal"))
    };
    let is_rows = ferrmes_access::access::dictionary::is_dictionary;
    let (raw, default, wins) = if let Some(config) = config {
        let terminal = Dictionary::or_empty(Some(&config)).value("terminal");
        if !is_rows(&terminal) {
            return Ok(());
        }
        let wins = match wins {
            Some(wins) => wins,
            None => is_rows(&of_user().await?),
        };
        (terminal, json!({}), wins)
    } else {
        let mine = of_user().await?;
        let loaded: Value = match load(near, true).await? {
            Settings::New(value) => value,
            Settings::Kept(object) => object
                .make("get", ["terminal"])
                .await?
                .map_or(json!({}), |it| json!({"terminal": it})),
        };
        let loaded = Dictionary::or_empty(Some(&loaded)).value("terminal");
        let known: Value = near.function("copy:copy", [loaded]).await?;
        if !is_rows(&known) {
            return Ok(());
        }
        let wins = wins.unwrap_or_else(|| is_rows(&mine));
        (if is_rows(&mine) { mine } else { json!({}) }, known, wins)
    };
    let named = json!({
        "target": target, "raw_terminal": raw, "default_terminal": default, "should_override": wins,
    });
    near.other("hermes_cli.terminal_env:apply_terminal_env")
        .call_named::<Value>("", (), named)
        .await
        .map(drop)
}

/// The description of a chat app: `plugin.yaml` in its folder.
struct Description {
    name: String,
    /// The folder can have other plugins too, so the description must say that it is a chat app.
    needs_kind: bool,
    path: Result<(PathBuf, fs::Metadata), HermesError>,
}

async fn descriptions(
    near: &Live<'_>,
    home: Option<PathBuf>,
    source: &str,
) -> Step<Vec<Description>> {
    let mut roots = Vec::new();
    if ["all", "bundled"].contains(&source) {
        roots.push((project(near).await?.join("plugins/platforms"), false));
    }
    if ["all", "user"].contains(&source) {
        let home = match home {
            Some(home) => home,
            None => active(near).await?,
        };
        roots.extend([
            (home.join("plugins/platforms"), false),
            (home.join("plugins"), true),
        ]);
    }
    let mut all = Vec::new();
    for (root, needs_kind) in roots {
        let rows = match fs::read_dir(&root) {
            Ok(rows) => rows,
            Err(error)
                if [io::ErrorKind::NotFound, io::ErrorKind::NotADirectory]
                    .contains(&error.kind()) =>
            {
                continue;
            }
            Err(error) => {
                all.push(Description {
                    name: text(&root),
                    needs_kind,
                    path: Err(failed(&error, &root)),
                });
                continue;
            }
        };
        for row in rows.flatten() {
            let name = row.file_name().to_string_lossy().into_owned();
            if name.starts_with("__") && name.ends_with("__") || !row.path().is_dir() {
                continue;
            }
            for file in ["plugin.yaml", "plugin.yml"] {
                let path = row.path().join(file);
                let found = match fs::metadata(&path) {
                    Ok(facts) if facts.is_file() => Ok((path, facts)),
                    Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                        Err(failed(&error, &path))
                    }
                    _ => continue,
                };
                all.push(Description {
                    name,
                    needs_kind,
                    path: found,
                });
                break;
            }
        }
    }
    Ok(all)
}

/// The chat apps with their descriptions. One that nobody can read goes into `skipped`.
async fn apps(
    near: &Live<'_>,
    home: Option<PathBuf>,
    source: &str,
    strict: bool,
    skipped: Option<&Live<'_>>,
) -> Step<Vec<(String, Value)>> {
    if near
        .function("agent.safe_worker_policy:safe_worker_enabled", ())
        .await?
    {
        return Ok(Vec::new());
    }
    let logger = near.other(LOG);
    let skip = async |name: &str| match skipped {
        Some(skipped) => skipped.call::<Value>("append", [name]).await.map(drop),
        None => Ok(()),
    };
    let mut all = Vec::new();
    for found in descriptions(near, home, source).await? {
        let path = match found.path {
            Ok((path, _)) => path,
            Err(error) => {
                let line = (
                    "Skipping unreadable plugin directory %s: %s",
                    &found.name,
                    error.text(),
                );
                logger.call::<()>("warning", line).await?;
                skip(&found.name).await?;
                continue;
            }
        };
        let value = match backend::read_file(near, &path).await {
            Ok(value) => value,
            Err(error) if error.is_cancel() => return Err(error),
            Err(error) => {
                if backend::is_os(near, &error).await? {
                    if strict && !found.needs_kind {
                        return Err(error);
                    }
                    let line = (
                        "Skipping unreadable plugin manifest %s: %s",
                        sent(path.clone()),
                        error.text(),
                    );
                    logger.call::<()>("warning", line).await?;
                }
                skip(&text(&path)).await?;
                continue;
            }
        };
        let rows = if is_true(&value) {
            Dictionary::of(&value)
        } else {
            Some(Dictionary::default())
        };
        if let Some(rows) =
            rows.filter(|rows| !found.needs_kind || rows.value("kind") == "platform")
        {
            all.push((found.name, json!(rows)));
        }
    }
    Ok(all)
}

/// A variable of a chat app.
struct Entry {
    name: String,
    is_secret: bool,
    more: Dictionary,
}

fn entries(description: &Dictionary, with_optional: bool) -> Vec<Entry> {
    let list = |name: &str| {
        description
            .value(name)
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    let mut all = list("requires_env");
    if with_optional {
        all.extend(list("optional_env"));
    }
    let entry = |entry: Value| {
        let mut more = Dictionary::or_empty(Some(&entry));
        if entry.is_string() {
            more.put("name", entry);
        }
        let name = more
            .value("name")
            .as_str()
            .filter(|name| !name.is_empty())?
            .to_owned();
        let is_marked = more.some("password").is_some() || more.some("secret").is_some();
        let ends = ["_TOKEN", "_SECRET", "_KEY", "_PASSWORD", "_JSON"];
        let is_secret = is_marked
            || more.value("password") != false && ends_with_any(&name.to_uppercase(), &ends);
        Some(Entry {
            name,
            is_secret,
            more,
        })
    };
    all.into_iter().filter_map(entry).collect()
}
