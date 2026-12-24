//! Where the settings are: in `config.yaml`, or in a store that the user names. It is `hermes_cli.config_backend`.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{
    files::{Version, signature, with_digest},
    worker,
};
use crate::{
    helpers::{
        env::{var, word},
        folders::{failed, is_shared, manager},
        homes::{active, key, of_routing},
        paths::sent,
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, HermesPath, Tuple},
    },
    step::Step,
    yaml,
};

macro_rules! backend {
    ($name:literal) => {
        concat!("hermes_cli.config_backend:", $name)
    };
}

pub(crate) const FILE: &str = "config.yaml";

pub(super) const RULES: &[Rule] = &[
    flow!(backend!("user_config_ignored"), |call| async {
        is_ignored(&Live::name(call, HERE)).await
    }),
    flow!(backend!("refuse_ignored_write"), |call| async {
        refuse(&Live::name(call, HERE)).await
    })
    .alone(),
    flow!(backend!("file_mode_manager"), |call, path: AnyPath| async move {
        manager_of(&Live::name(call, HERE), &path.0).await
    })
    .alone(),
    flow!(backend!("drop_other_access"), |call, path: AnyPath| async move {
        drop_others(&Live::name(call, HERE), &path.0).await
    })
    .alone(),
    flow!(backend!("_ensure_bootstrap_env"), |call| async {
        start(&Live::name(call, HERE)).await
    })
    .alone(),
    flow!("hermes_cli.config_backend_selection:selected_backend_name", |call| async {
        selected(&Live::name(call, HERE)).await
    })
    .alone(),
    flow!(backend!("get_config_backend"), |call| async {
        let near = Live::name(call, HERE);
        let kind = selected(&near).await?;
        near.other(backend!("_backend_for")).part_of("", [kind]).await
    })
    .alone(),
    flow!(backend!("read_config_doc"), |call, config_path: AnyPath| async move {
        let near = Live::name(call, HERE);
        read(&near, &config_path.0).await
    })
    .alone(),
    flow!(backend!("read_config_doc_readonly"), |call, config_path: AnyPath| async move {
        let near = Live::name(call, HERE);
        if let Some(other) = other(&near, &config_path.0).await? {
            let home = config_path.0.parent().unwrap_or(Path::new("."));
            return other.make("read_user_doc_readonly", [sent(home.into())]).await;
        }
        super::shared::read(&near, &config_path.0).await
    })
    .alone(),
    flow!(backend!("config_version"), |call, config_path: AnyPath| async move {
        let near = Live::name(call, HERE);
        version(&near, &config_path.0).await.map(|items| Tuple { items })
    })
    .alone(),
    flow!(backend!("config_cache_version"), |call, config_path: AnyPath| async move {
        let near = Live::name(call, HERE);
        cache_version(&near, &config_path.0).await.map(|items| Tuple { items })
    })
    .alone(),
    flow!(backend!("config_cache_version_or_none"), |call, config_path: AnyPath| async move {
        let near = Live::name(call, HERE);
        let version = or_none(&near, cache_version(&near, &config_path.0).await).await?;
        Ok(version.map(|items| Tuple { items }))
    })
    .alone(),
    flow!(backend!("config_version_or_none"), |call, config_path: AnyPath| async move {
        let near = Live::name(call, HERE);
        let version = or_none(&near, version(&near, &config_path.0).await).await?;
        Ok(version.map(|items| Tuple { items }))
    })
    .alone(),
    flow!(
        backend!("versioned_cache_entry"),
        |call, path_key: String, cache_key: Option<Tuple<Vec<Value>>>| async move {
            let Some(version) = cache_key else {
                return Ok(None);
            };
            let cache = Live::argument(call, "cache");
            let row = super::files::of_version(&cache, &path_key, &version.items);
            let Some(row) = row.await? else {
                return Ok(None);
            };
            let mut rest = Vec::new();
            for index in version.items.len()..row.length().await? {
                rest.push(json!(row.item(index).await?));
            }
            Ok::<_, HermesError>(Some(Tuple { items: rest }))
        }
    ),
    flow!(
        backend!("versioned_cache_value"),
        |call, path_key: String, cache_key: Option<Tuple<Vec<Value>>>| async move {
            let Some(version) = cache_key else {
                return Ok(None);
            };
            let cache = Live::argument(call, "cache");
            let row = super::files::of_version(&cache, &path_key, &version.items);
            match row.await? {
                Some(row) => row.item(version.items.len()).await,
                None => Ok(None),
            }
        }
    )
    .alone(),
    flow!(backend!("config_exists"), |call, config_path: AnyPath| async move {
        let near = Live::name(call, HERE);
        match other(&near, &config_path.0).await? {
            Some(other) => {
                let home = config_path.0.parent().unwrap_or(Path::new("."));
                other.call("exists", [sent(home.into())]).await
            }
            None => Ok(config_path.0.exists()),
        }
    })
    .alone(),
    flow!(backend!("probe_config_readable"), |call, config_path: AnyPath| async move {
        probe(&Live::name(call, HERE), &config_path.0).await
    })
    .alone(),
    flow!(backend!("supports_file_tooling"), |call| async {
        has_files(&Live::name(call, HERE)).await
    })
    .alone(),
    flow!(backend!("FileBackend.version_path"), |call, path: AnyPath| async move {
        file_version(&path.0).map(|items| Tuple { items })
    })
    .alone(),
    flow!(backend!("FileBackend.read_path"), |call, path: AnyPath| async move {
        read_file(&Live::name(call, HERE), &path.0).await
    })
    .alone(),
    flow!(backend!("FileBackend.read_path_readonly"), |call, path: AnyPath| async move {
        super::shared::read(&Live::name(call, HERE), &path.0).await
    })
    .alone(),
    plain!(backend!("FileBackend.config_path"), &[], |call, home: AnyPath| {
        sent(home.0.join(FILE))
    }),
    flow!(backend!("FileBackend.read_user_doc"), |call| async {
        let own = Live::argument(call, "self");
        let path: Value = own.call("config_path", [call_home(&own).await?]).await?;
        own.make("read_path", [path]).await
    })
    .alone(),
    flow!(backend!("FileBackend.read_user_doc_readonly"), |call| async {
        let own = Live::argument(call, "self");
        let path: Value = own.call("config_path", [call_home(&own).await?]).await?;
        own.make("read_path_readonly", [path]).await
    })
    .alone(),
    flow!(backend!("FileBackend.version"), |call| async {
        let own = Live::argument(call, "self");
        let path: Value = own.call("config_path", [call_home(&own).await?]).await?;
        own.call::<Value>("version_path", [path]).await
    })
    .alone(),
    flow!(
        backend!("FileBackend.cache_version"),
        |call, version: Tuple<Vec<Value>>| async move {
            let own = Live::argument(call, "self");
            let mut version = version.items;
            if worker(&own).await?.is_some() {
                version.push("".into());
            } else {
                let path: HermesPath = own.call("config_path", [call_home(&own).await?]).await?;
                version.push(fresh_digest(&path.path)?);
            }
            Ok::<_, HermesError>(Tuple { items: version })
        }
    )
    .alone(),
    flow!(backend!("FileBackend.exists"), |call| async {
        let own = Live::argument(call, "self");
        let path: HermesPath = own.call("config_path", [call_home(&own).await?]).await?;
        Ok::<_, HermesError>(path.path.exists())
    })
    .alone(),
    flow!(backend!("FileBackend.probe_readable"), |call| async {
        let own = Live::argument(call, "self");
        let path: HermesPath = own.call("config_path", [call_home(&own).await?]).await?;
        fs::File::open(&path.path)
            .map(drop)
            .map_err(|error| failed(&error, &path.path))
    })
    .alone(),
    plain!(backend!("FileBackend.locked"), &[], |call, home: Value, dotted: Value| {
        drop((home, dotted));
        Value::Null
    }),
    plain!(backend!("FileBackend.supports_file_tooling"), &[], || true),
    plain!(backend!("FileBackend.honors_managed_config"), &[], || true),
    plain!(backend!("FileBackend.boot"), &[], |call, home: Value| {
        drop(home);
        Value::Null
    }),
    plain!(backend!("FileBackend.protected_env_names"), &[], || nothing()),
    plain!(backend!("FileBackend.deployment_env_names"), &[], || nothing()),
    plain!(backend!("FileBackend.bootstrap_env_names"), &[], || nothing()),
    plain!(backend!("FileBackend.doctor_warnings"), &[], |call, home: Value| {
        drop(home);
        Tuple { items: Vec::<Value>::new() }
    }),
    flow!(backend!("FileBackend.describe"), |call| async {
        let own = Live::argument(call, "self");
        let path: HermesPath = own.call("config_path", [call_home(&own).await?]).await?;
        Ok::<_, HermesError>(crate::helpers::paths::text(&path.path))
    }),
    flow!(backend!("FileBackend.destination"), |call| async {
        let own = Live::argument(call, "self");
        let path: HermesPath = own.call("config_path", [call_home(&own).await?]).await?;
        Ok::<_, HermesError>(crate::helpers::paths::text(&path.path))
    }),
    flow!(backend!("_bootstrap_names"), |call, kind: Value| async move {
        let near = Live::name(call, HERE);
        let names = async {
            let backend = near.other(backend!("_backend_for")).part_of("", [kind]).await?;
            backend.call::<Value>("bootstrap_env_names", ()).await
        };
        match names.await {
            Err(error) if error.class_name() == "ConfigBackendUnavailable" => Ok(nothing()),
            names => names,
        }
    }),
    flow!(
        backend!("bootstrap_deployment"),
        |call, home: Option<AnyPath>, project_env: Option<AnyPath>, home_elsewhere: Value| async move {
            let path = |path: Option<AnyPath>| path.map(|path| sent(path.0));
            let near = Live::name(call, HERE);
            begin(&near, (path(home), path(project_env)), false, home_elsewhere).await
        }
    )
    .alone(),
    flow!(
        backend!("_bootstrap"),
        |call, home: Option<HermesPath>, project_env: Option<HermesPath>, once: bool, home_elsewhere: Value| async move {
            begin(&Live::name(call, HERE), (home, project_env), once, home_elsewhere).await
        }
    ),
    flow!(backend!("_backend_for"), |call, kind: String| async move {
        backend_for(&Live::name(call, HERE), &kind).await
    }),
    flow!(backend!("_route"), |call, config_path: AnyPath| async move {
        let near = Live::name(call, HERE);
        let path = config_path.0;
        let home = path.parent().unwrap_or(Path::new(".")).to_owned();
        let backend = if path.file_name().is_some_and(|name| name == FILE) {
            near.other(backend!("get_config_backend")).part_of("", ()).await?
        } else {
            near.other(backend!("_ExplicitFile")).part_of("", [sent(path)]).await?
        };
        Ok::<_, HermesError>(Tuple { items: (backend, sent(home)) })
    }),
];

/// The module, for its names and for the environment.
pub(crate) const HERE: &str = backend!("__dict__");

fn nothing() -> Value {
    json!({"$set": [], "frozen": true})
}

async fn call_home<'a>(own: &Live<'a>) -> Step<Live<'a>> {
    Ok(own.given("home"))
}

/// Whether this run takes only the settings that Hermes comes with.
pub(crate) async fn is_ignored(near: &Live<'_>) -> Step<bool> {
    let given = var(near, "HERMES_IGNORE_USER_CONFIG").await?;
    Ok(given.is_some_and(|given| given == "1"))
}

pub(crate) async fn refuse(near: &Live<'_>) -> Step<()> {
    if !is_ignored(near).await? {
        return Ok(());
    }
    let text = "config.yaml is ignored in this run (--ignore-user-config, --safe-mode): start Hermes without it to change settings";
    Err(HermesError::new(backend!("ConfigIgnoredError"), text).with("code", "config_ignored"))
}

/// The program that has the files of the home in its hands, such as `nixos`.
pub(crate) async fn manager_of(near: &Live<'_>, path: &Path) -> Step<Option<String>> {
    let home = match path.parent() {
        Some(home) if path.file_name().is_some_and(|name| name == FILE) => home.to_owned(),
        _ => active(near).await?,
    };
    let is_own = is_of_process(near, &home).await?;
    manager(near, Some(home), is_own).await
}

/// Whether the environment of this program belongs to the home.
pub(crate) async fn is_of_process(near: &Live<'_>, home: &Path) -> Step<bool> {
    let own = of_routing(near).await?;
    Ok(key(near, home).await? == key(near, &own).await?)
}

/// Takes the rights of all other users away. The rights of the group stay.
pub(crate) async fn drop_others(near: &Live<'_>, path: &Path) -> Step<()> {
    if manager_of(near, path).await?.is_some() || is_shared(near).await? {
        return Ok(());
    }
    if let Ok(facts) = fs::metadata(path) {
        let mode = facts.permissions().mode() & 0o7777;
        if mode & 0o7 != 0 {
            // The rights are a wish: a disk can have none.
            fs::set_permissions(path, fs::Permissions::from_mode(mode & !0o7)).ok();
        }
    }
    Ok(())
}

/// Reads the variables that say where the settings are, one time.
async fn start(near: &Live<'_>) -> Step<()> {
    if near.other(backend!("_BOOTSTRAPPED")).field("").await? {
        return Ok(());
    }
    begin(near, (None, None), true, Value::Null).await
}

async fn begin(
    near: &Live<'_>,
    (home, project): (Option<HermesPath>, Option<HermesPath>),
    once: bool,
    elsewhere: Value,
) -> Step<()> {
    let work = async {
        let thread: Value = near.function("threading:get_ident", ()).await?;
        let state = near.other(backend!("__dict__"));
        if once && near.other(backend!("_BOOTSTRAPPED")).field("").await?
            || near
                .other(backend!("_BOOTSTRAP_OWNER"))
                .field::<Value>("")
                .await?
                == thread
        {
            return Ok(());
        }
        state.put("", "_BOOTSTRAP_OWNER", thread).await?;
        let read = near.other("hermes_cli.env_loader:apply_config_bootstrap_env");
        let args = (near.other(backend!("_bootstrap_names")), home, project);
        let done = read
            .call_named::<Value>("", args, json!({"home_elsewhere": elsewhere}))
            .await;
        state.put("", "_BOOTSTRAP_OWNER", Value::Null).await?;
        state.put("", "_BOOTSTRAPPED", true).await?;
        match done {
            Err(error) if ["ImportError", "ModuleNotFoundError"].contains(&error.class_name()) => {
                Ok(())
            }
            done => done.map(drop),
        }
    };
    near.other(backend!("_BOOTSTRAP_LOCK")).hold("", work).await
}

pub(crate) async fn selected(near: &Live<'_>) -> Step<String> {
    let near = near.other(HERE);
    start(&near).await?;
    let given = word(&near, "HERMES_CONFIG_BACKEND").await?.to_lowercase();
    Ok(if given.is_empty() {
        "file".to_owned()
    } else {
        given
    })
}

async fn backend_for<'a>(near: &Live<'a>, kind: &str) -> Step<Live<'a>> {
    if kind == "file" {
        return Ok(near.other(backend!("_FILE_BACKEND")));
    }
    let unknown = || {
        let text = format!(
            "HERMES_CONFIG_BACKEND={} is not a config backend this build provides (expected 'file' or 'remote').",
            crate::python::quoted(kind)
        );
        HermesError::new(backend!("ConfigBackendUnavailable"), text)
    };
    let mut letters = kind.bytes();
    let is_name = kind.len() <= 64
        && letters.next().is_some_and(|it| it.is_ascii_lowercase())
        && letters.all(|it| it.is_ascii_lowercase() || it.is_ascii_digit() || it == b'_');
    if !is_name {
        return Err(unknown());
    }
    let name = format!("plugins.config_backends.{kind}");
    let load = near.other("importlib:import_module");
    let module = match load.part_of("", [&name]).await {
        Err(error) if ["ImportError", "ModuleNotFoundError"].contains(&error.class_name()) => {
            let missing = error.field("name").as_str().unwrap_or_default();
            let is_this = missing == name || name.starts_with(&format!("{missing}."));
            return Err(if is_this {
                unknown().because(&error)
            } else {
                error
            });
        }
        module => module?,
    };
    match module.child("get_backend").await? {
        Some(get) if near.function("builtins:callable", [&get]).await? => get.part_of("", ()).await,
        _ => Err(unknown()),
    }
}

/// The store of the settings that is no file. `None` is the usual file.
pub(crate) async fn other<'a>(near: &Live<'a>, path: &Path) -> Step<Option<Live<'a>>> {
    if path.file_name().is_none_or(|name| name != FILE) {
        return Ok(None);
    }
    let kind = selected(near).await?;
    if kind == "file" {
        return Ok(None);
    }
    near.other(backend!("_backend_for"))
        .part_of("", [kind])
        .await
        .map(Some)
}

fn home_of(path: &Path) -> PathBuf {
    path.parent().unwrap_or(Path::new(".")).to_owned()
}

fn file_version(path: &Path) -> Step<Version> {
    let facts = fs::metadata(path).map_err(|error| failed(&error, path))?;
    Ok(signature(&facts).map(Value::from).into())
}

/// The digest of a file that changed a short time ago. It is empty for an older one.
fn fresh_digest(path: &Path) -> Step<Value> {
    let facts = fs::metadata(path).map_err(|error| failed(&error, path))?;
    Ok(with_digest(path, signature(&facts), false)
        .pop()
        .unwrap_or_default())
}

pub(crate) async fn version(near: &Live<'_>, path: &Path) -> Step<Version> {
    if let Some(other) = other(near, path).await? {
        let version: Tuple<Version> = other.call("version", [sent(home_of(path))]).await?;
        return Ok(version.items);
    }
    file_version(path)
}

pub(crate) async fn cache_version(near: &Live<'_>, path: &Path) -> Step<Version> {
    if let Some(other) = other(near, path).await? {
        let home = sent(home_of(path));
        let version: Value = other.call("version", [&home]).await?;
        let version: Tuple<Version> = other.call("cache_version", (home, version)).await?;
        return Ok(version.items);
    }
    let mut version = file_version(path)?;
    version.push(if worker(near).await?.is_some() {
        "".into()
    } else {
        fresh_digest(path)?
    });
    Ok(version)
}

/// `None` for an error of the disk.
pub(crate) async fn or_none<T>(near: &Live<'_>, result: Step<T>) -> Step<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if is_os(near, &error).await? => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether it is an `OSError`.
pub(crate) async fn is_os(near: &Live<'_>, error: &HermesError) -> Step<bool> {
    if error.is("builtins:OSError") || error.has("errno") {
        return Ok(true);
    }
    crate::step::is_a(near, error, &["builtins:OSError"]).await
}

/// The content of the settings, as the file has them.
pub(crate) async fn read(near: &Live<'_>, path: &Path) -> Step<Value> {
    match other(near, path).await? {
        Some(other) => other.call("read_user_doc", [sent(home_of(path))]).await,
        None => read_file(near, path).await,
    }
}

/// The value of a file with YAML.
pub(crate) async fn read_file(near: &Live<'_>, path: &Path) -> Step<Value> {
    let bytes = fs::read(path).map_err(|error| failed(&error, path))?;
    let text = text_of(&bytes)?;
    value_of(near, text).await
}

/// The text of a file in UTF-8, without the mark at its begin.
pub(crate) fn text_of(bytes: &[u8]) -> Step<&str> {
    let text = std::str::from_utf8(bytes).map_err(|error| {
        let place = error.valid_up_to();
        let byte = bytes.get(place).copied().unwrap_or_default();
        let what = match error.error_len() {
            None => "unexpected end of data",
            Some(1) if !(0xc2..=0xf4).contains(&byte) => "invalid start byte",
            Some(_) => "invalid continuation byte",
        };
        let text =
            format!("'utf-8' codec can't decode byte 0x{byte:02x} in position {place}: {what}");
        HermesError::new("builtins:UnicodeDecodeError", text)
    })?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

pub(crate) async fn value_of(near: &Live<'_>, text: &str) -> Step<Value> {
    let document = yaml::read(text)?;
    if document.has_day {
        return with_days(near, document.value).await;
    }
    Ok(document.value)
}

/// Makes the days without a time, for which the wire has no form.
async fn with_days(near: &Live<'_>, value: Value) -> Step<Value> {
    match value {
        Value::Array(items) => {
            let mut done = Vec::with_capacity(items.len());
            for item in items {
                done.push(Box::pin(with_days(near, item)).await?);
            }
            Ok(Value::Array(done))
        }
        Value::Object(content) => {
            if let Some(day) = content.get("$day") {
                let day = near.other("datetime:date").part_of("", day).await?;
                return Ok(json!(day));
            }
            let mut done = serde_json::Map::new();
            for (key, value) in content {
                done.insert(key, Box::pin(with_days(near, value)).await?);
            }
            Ok(Value::Object(done))
        }
        other => Ok(other),
    }
}

pub(crate) async fn probe(near: &Live<'_>, path: &Path) -> Step<()> {
    match other(near, path).await? {
        Some(other) => other.call("probe_readable", [sent(home_of(path))]).await,
        None => fs::File::open(path)
            .map(drop)
            .map_err(|error| failed(&error, path)),
    }
}

/// Whether the settings are a file that other tools can copy and change.
pub(crate) async fn has_files(near: &Live<'_>) -> Step<bool> {
    let kind = selected(near).await?;
    if kind == "file" {
        return Ok(true);
    }
    let backend = near
        .other(backend!("_backend_for"))
        .part_of("", [kind])
        .await?;
    backend.call("supports_file_tooling", ()).await
}

/// Whether the rules of the administrator count.
pub(crate) async fn has_rules(near: &Live<'_>) -> Step<bool> {
    let kind = selected(near).await?;
    if kind == "file" {
        return Ok(true);
    }
    let backend = near
        .other(backend!("_backend_for"))
        .part_of("", [kind])
        .await?;
    backend.call("honors_managed_config", ()).await
}

/// The error of settings that Hermes did not save.
pub(crate) fn write_error(text: String, code: &str) -> HermesError {
    HermesError::new(backend!("ConfigWriteError"), text).with("code", code)
}
