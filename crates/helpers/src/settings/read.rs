//! Reads the settings: as the user wrote them, with the rules of the administrator, and with all defaults. When a file
//! is broken, Hermes goes on with the last good settings. It is the core of `hermes_cli.config`,
//! `hermes_cli.config_effective` and `hermes_cli.config_strict_read`.

use std::path::{Path, PathBuf};

use serde::{Serialize, Serializer};
use serde_json::{Map, Value, json};

use super::{
    Dictionary, backend, backups,
    env_refs::{self, in_one_scope},
    errors::{self, FAILED, Fault, empty_read, failed_read, no_mapping, section},
    files::{self, Version, keep, of_version},
    layout, managed, merge, path_of_config, worker,
};
use crate::{
    helpers::{
        homes::{active, key},
        paths::text,
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, Tuple},
    },
    step::Step,
};

macro_rules! config {
    ($name:literal) => {
        concat!("hermes_cli.config:", $name)
    };
}

macro_rules! effective {
    ($name:literal) => {
        concat!("hermes_cli.config_effective:", $name)
    };
}

pub(super) const LOCK: &str = config!("_CONFIG_LOCK");
pub(super) const RAW: &str = config!("_RAW_CONFIG_CACHE");
pub(super) const MERGED: &str = config!("_LOAD_CONFIG_CACHE");
/// The last settings that Hermes could read, by their path. `None` is a file that had none.
pub(super) const LAST: &str = config!("_LAST_EXPANDED_CONFIG_BY_PATH");
pub(super) const EFFECTIVE: &str = effective!("_EFFECTIVE_CACHE");
pub(super) const RECOVERED: &str = effective!("_RAW_RECOVERED");
pub(super) const LAST_RAW: &str = effective!("_LAST_GOOD_USER_RAW");
pub(super) const STRICT: &str = "hermes_cli.config_strict_read:_STRICT_READ_CACHE";

pub(super) const RULES: &[Rule] = &[
    flow!(config!("_raw_config_cache_hit"), |call, path_key: String, cache_key: Tuple<Vec<Value>>| {
        async move { hit(&Live::name(call, RAW), &path_key, &cache_key.items).await }
    })
    .alone(),
    flow!(
        config!("_raw_config_cache_store"),
        |call, path_key: String, cache_key: Tuple<Vec<Value>>, data: Value| async move {
            keep(&Live::name(call, RAW), &path_key, &cache_key.items, [data]).await
        }
    ),
    flow!(config!("_raw_config_cache_last"), |call, path_key: String| async move {
        last_raw(&Live::name(call, RAW), &path_key).await
    }),
    flow!(config!("_worker_config_snapshot"), |call| async {
        worker(&Live::name(call, RAW)).await
    })
    .alone(),
    flow!(
        config!("_read_raw_config_impl"),
        |call, want_deepcopy: bool, warn: bool, config_path: Option<AnyPath>| async move {
            raw(&Live::name(call, RAW), want_deepcopy, warn, config_path.map(|path| path.0)).await
        }
    )
    .alone(),
    flow!(config!("read_user_config_raw"), |call, config_path: Option<AnyPath>| async move {
        fresh(&Live::name(call, RAW), config_path.map(|path| path.0)).await
    })
    .alone(),
    flow!(config!("_load_config_cache_sig"), |call, config_path: AnyPath, ignore_user: bool| async move {
        let near = Live::name(call, RAW);
        let (user, all) = versions(&near, &config_path.0, ignore_user).await?;
        let sent = |version: Option<Version>| version.map(|items| Tuple { items });
        Ok::<_, HermesError>(Tuple { items: (sent(user), sent(all)) })
    })
    .alone(),
    flow!(
        config!("_load_config_cache_hit"),
        |call, path_key: String, cache_sig: Option<Tuple<Vec<Value>>>| async move {
            let version = cache_sig.map(|version| version.items);
            known(&Live::name(call, RAW), &path_key, version.as_ref(), false).await
        }
    )
    .alone(),
    flow!(
        config!("_usable_load_hit"),
        |call, path_key: String, cache_sig: Option<Tuple<Vec<Value>>>, fail_closed: bool| async move {
            let version = cache_sig.map(|version| version.items);
            known(&Live::name(call, RAW), &path_key, version.as_ref(), fail_closed).await
        }
    )
    .alone(),
    flow!(
        "hermes_cli.config_store:_merge_user_config_into",
        |call, target_path: AnyPath, path_key: String, config: Value, write_backup: bool| async move {
            let near = Live::name(call, RAW);
            let config = Dictionary::or_empty(Some(&config));
            let done = with_user(&near, (&target_path.0, &path_key), &config, write_backup).await?;
            Ok::<_, HermesError>(Tuple { items: done })
        }
    )
    .alone(),
    flow!(
        config!("_last_known_good_fallback"),
        |call, exc: HermesError, config_path: AnyPath, path_key: String, cache_sig: Option<Tuple<Vec<Value>>>| async move {
            let near = Live::name(call, RAW);
            let fault = Fault::known(&near, &exc).await?;
            let version = cache_sig.map(|version| version.items);
            last_good(&near, (&config_path.0, &path_key), version.as_ref(), &fault).await
        }
    )
    .alone(),
    flow!(
        config!("_load_config_impl"),
        |call, want_deepcopy: bool, config_path: Option<AnyPath>, backup: bool, allow_backup: Option<bool>, fail_closed: bool| {
            async move {
                let ask = Ask {
                    copy: want_deepcopy,
                    path: config_path.map(|path| path.0),
                    backup,
                    copies: allow_backup.unwrap_or(backup),
                    strict: fail_closed,
                };
                all(&Live::name(call, RAW), &ask).await
            }
        }
    )
    .alone(),
    flow!(
        effective!("_recover_user_raw"),
        |call, exc: HermesError, config_path: AnyPath, path_key: String, want_deepcopy: bool, include_raw_cache: bool| async move {
            let near = Live::name(call, RAW);
            let fault = Fault::known(&near, &exc).await?;
            recover(&near, (&config_path.0, &path_key), &fault, want_deepcopy, include_raw_cache).await
        }
    )
    .alone(),
    flow!(effective!("_effective"), |call, raw: Value| async move {
        let raw = Dictionary::or_empty(Some(&raw));
        with_overlay(&Live::name(call, RAW), raw).await
    })
    .alone(),
    flow!(
        effective!("load_user_config_effective"),
        |call, config_path: Option<AnyPath>, fail_closed: bool, backup: bool, allow_backup: Option<bool>| async move {
            let near = Live::name(call, RAW);
            let ask = AskUser { path: config_path.map(|path| path.0), strict: fail_closed, backup, copies: allow_backup };
            user(&near, &ask).await
        }
    )
    .alone(),
    flow!(
        effective!("load_user_config_raw_last_good"),
        |call, config_path: Option<AnyPath>, want_deepcopy: bool| async move {
            good_raw(&Live::name(call, RAW), config_path.map(|path| path.0), want_deepcopy).await
        }
    )
    .alone(),
    flow!("hermes_cli.config_strict_read:require_readable_strict_config", |call, config_path: AnyPath| {
        async move { strict(&Live::name(call, RAW), &config_path.0).await }
    })
    .alone(),
];

/// Settings for a caller: an object that others have too, or new ones.
pub(crate) enum Settings<'a> {
    Kept(Live<'a>),
    New(Value),
}

impl Serialize for Settings<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Kept(object) => object.serialize(serializer),
            Self::New(value) => value.serialize(serializer),
        }
    }
}

/// The object of the memory, or a copy of it that the caller can change. A copy has the same class.
async fn given<'a>(object: Live<'a>, copy: bool) -> Step<Settings<'a>> {
    Ok(Settings::Kept(if copy {
        object.other("copy:deepcopy").part_of("", [object]).await?
    } else {
        object
    }))
}

async fn hit<'a>(table: &Live<'a>, name: &str, version: &[Value]) -> Step<Option<Live<'a>>> {
    match of_version(table, name, version).await? {
        Some(row) => row.item(version.len()).await,
        None => Ok(None),
    }
}

async fn is_there(near: &Live<'_>, table: &str, name: &str) -> Step<bool> {
    near.other(table).call("__contains__", [name]).await
}

async fn remove(near: &Live<'_>, table: &str, name: &str) -> Step<()> {
    near.other(table)
        .call::<Value>("pop", (name, Value::Null))
        .await
        .map(drop)
}

async fn last_raw<'a>(near: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    let Some(row) = near.other(RAW).make("get", [name]).await? else {
        return Ok(None);
    };
    row.item(row.length().await?.saturating_sub(1)).await
}

/// The path that the caller gave, or the one of the active home.
async fn target(near: &Live<'_>, path: Option<&PathBuf>) -> Step<PathBuf> {
    match path {
        Some(path) => Ok(path.clone()),
        None => path_of_config(near).await,
    }
}

/// The settings as the user wrote them. A file that is broken gives an empty dictionary with the error in it.
pub(super) async fn raw<'a>(
    near: &Live<'a>,
    copy: bool,
    warn: bool,
    path: Option<PathBuf>,
) -> Step<Settings<'a>> {
    if path.is_none()
        && let Some(settings) = worker(near).await?
    {
        return Ok(Settings::Kept(settings));
    }
    let table = near.other(RAW);
    let from_memory = async |hit: Live<'a>| {
        if copy && hit.length().await? == 0 {
            return empty_read(near, None).await.map(Settings::Kept);
        }
        given(hit, copy).await
    };
    let path = target(near, path.as_ref()).await?;
    let name = text(&path);
    // Without the lock: a row of the table is always whole.
    if let Ok(version) = backend::cache_version(near, &path).await
        && let Some(found) = hit(&table, &name, &version).await?
    {
        return from_memory(found).await;
    }
    let read = async {
        let version = match backend::cache_version(near, &path).await {
            Ok(version) => version,
            Err(error) if error.is("builtins:FileNotFoundError") => {
                return if copy {
                    empty_read(near, None).await.map(Settings::Kept)
                } else {
                    Ok(Settings::New(json!({})))
                };
            }
            Err(error) if backend::is_os(near, &error).await? => {
                let fault = Fault::known(near, &error).await?;
                return failed_read(near, json!({}), &fault, json!({}))
                    .await
                    .map(Settings::Kept);
            }
            Err(error) => return Err(error),
        };
        if let Some(found) = hit(&table, &name, &version).await? {
            return from_memory(found).await;
        }
        let cache_key = Tuple {
            items: version.clone(),
        };
        let failed = async |fault: &Fault| {
            let more = json!({"cache_key": cache_key});
            failed_read(near, json!({}), fault, more)
                .await
                .map(Settings::Kept)
        };
        let value = match backend::read(near, &path).await {
            Ok(value) => value,
            Err(error) if error.is_cancel() => return Err(error),
            Err(error) => {
                let fault = Fault::known(near, &error).await?;
                if warn {
                    errors::warn(near, &path, &fault, "defaults").await?;
                }
                return failed(&fault).await;
            }
        };
        let rows = match Dictionary::of(&value) {
            Some(rows) => rows,
            None if !crate::python::is_true(&value) => Dictionary::default(),
            None => return failed(&Fault::known(near, &no_mapping(&value)).await?).await,
        };
        remove(near, errors::FAILURES, &name).await?;
        keep(&table, &name, &version, [json!(rows)]).await?;
        if !copy {
            return match hit(&table, &name, &version).await? {
                Some(kept) => Ok(Settings::Kept(kept)),
                None => Ok(Settings::New(json!(rows))),
            };
        }
        if rows.0.is_empty() {
            empty_read(near, None).await.map(Settings::Kept)
        } else {
            Ok(Settings::New(json!(rows)))
        }
    };
    near.other(LOCK).hold("", read).await
}

/// The settings of the file, without the memory. An error of the disk or of the text goes to the caller.
pub(super) async fn fresh<'a>(near: &Live<'a>, path: Option<PathBuf>) -> Step<Settings<'a>> {
    let path = target(near, path.as_ref()).await?;
    let value = match backend::read(near, &path).await {
        Err(error) if error.is("builtins:FileNotFoundError") => Value::Null,
        value => value?,
    };
    match Dictionary::of(&value).filter(|rows| !rows.0.is_empty()) {
        Some(_) => Ok(Settings::New(value)),
        None => empty_read(near, None).await.map(Settings::Kept),
    }
}

/// The version of a file that is not there.
fn none() -> Version {
    vec![json!(0), json!(0), json!(0), json!(0), json!("")]
}

/// The version of the file of the user, and the one of both files. `None` when there are none.
async fn versions(
    near: &Live<'_>,
    path: &Path,
    ignored: bool,
) -> Step<(Option<Version>, Option<Version>)> {
    let user = if ignored {
        None
    } else {
        match backend::cache_version(near, path).await {
            Err(error) if error.is("builtins:FileNotFoundError") => None,
            version => Some(version?),
        }
    };
    let rules = match managed::folder(near).await? {
        Some(folder) => {
            files::version(&folder.join(backend::FILE), false).unwrap_or_else(|_| none())
        }
        None => none(),
    };
    if !ignored && user.is_none() && rules == none() {
        return Ok((None, None));
    }
    let all = user
        .clone()
        .unwrap_or_else(none)
        .into_iter()
        .chain(rules)
        .collect();
    Ok((user, Some(all)))
}

/// The settings of this version, if the variables in them did not change.
async fn known<'a>(
    near: &Live<'a>,
    name: &str,
    version: Option<&Version>,
    strict: bool,
) -> Step<Option<Live<'a>>> {
    let Some(version) = version else {
        return Ok(None);
    };
    let Some(row) = of_version(&near.other(MERGED), name, version).await? else {
        return Ok(None);
    };
    let Some(settings) = row.item(version.len()).await? else {
        return Ok(None);
    };
    if settings.is_one_of(&[FAILED]).await? {
        if settings
            .part("read_error")
            .await?
            .is_one_of(&["builtins:OSError"])
            .await?
        {
            // Hermes could not open the file. Perhaps it can now, also without a new version.
            return match backend::probe(near, Path::new(name)).await {
                Err(error) if backend::is_os(near, &error).await? => {
                    Ok((!strict).then_some(settings))
                }
                done => done.map(|()| None),
            };
        }
        if strict {
            return Ok(None);
        }
    }
    let variables: Map<String, Value> = if row.length().await? > version.len() + 1 {
        row.value(version.len() + 1).await?
    } else {
        Map::new()
    };
    Ok(env_refs::is_current(near, &variables)
        .await?
        .then_some(settings))
}

/// The defaults with the settings of the user over them, and the settings of the user alone.
async fn with_user(
    near: &Live<'_>,
    (path, name): (&Path, &str),
    config: &Dictionary,
    copies: bool,
) -> Step<(Dictionary, Dictionary)> {
    let value = backend::read(near, path).await?;
    let mut user = match Dictionary::of(&value) {
        Some(rows) => rows,
        None if value.is_null() => Dictionary::default(),
        None => return Err(no_mapping(&value)),
    };
    remove(near, errors::FAILURES, name).await?;
    if user.has("agent") || user.has("max_turns") {
        let mut agent = section(near, &user, "agent").await?;
        if user.has("max_turns") && agent.value("max_turns").is_null() {
            agent.put("max_turns", user.value("max_turns"));
        }
        user.put("agent", json!(agent));
        user.take("max_turns");
    }
    let mut config = merge::merged(config, user.clone());
    merge::put_presets(&mut config, &user);
    if copies {
        backups::make(near, path, "good").await?;
    }
    Ok((config, user))
}

async fn defaults(near: &Live<'_>) -> Step<Dictionary> {
    let value: Value = near.other(config!("DEFAULT_CONFIG")).field("").await?;
    Ok(Dictionary::or_empty(Some(&value)))
}

async fn expanded(near: &Live<'_>, config: &Dictionary) -> Step<Dictionary> {
    let value = env_refs::expand(near, json!(config)).await?;
    Ok(Dictionary::or_empty(Some(&value)))
}

/// The settings to go on with when the file is broken: those of this program, or those of the newest copy.
async fn last_good<'a>(
    near: &Live<'a>,
    (path, name): (&Path, &str),
    version: Option<&Version>,
    fault: &Fault,
) -> Step<Option<Live<'a>>> {
    let (mut good, mut from) = (None, "last-known-good");
    if is_there(near, LAST, name).await? {
        let value: Value = near.other(LAST).call("get", [name]).await?;
        good = Dictionary::of(&value);
    } else if let Some(copy) = backups::newest_good(near, path).await?
        && let Some(mut copy) = Dictionary::of(&copy).filter(|rows| !rows.0.is_empty())
    {
        let agent = section(near, &copy, "agent").await?;
        copy.put("agent", json!(agent));
        let mut config = merge::merged(&defaults(near).await?, copy.clone());
        merge::put_presets(&mut config, &copy);
        let config = expanded(near, &merge::canonical(near, config).await?).await?;
        good = Some(merge::with_rules(near, config).await?.0);
        from = "last-known-good-backup";
    }
    errors::warn(
        near,
        path,
        fault,
        if good.is_some() { from } else { "defaults" },
    )
    .await?;
    let Some(good) = good else {
        return Ok(None);
    };
    let good = expanded(near, &good).await?;
    let good = failed_read(near, json!(good), fault, json!({})).await?;
    if let Some(version) = version {
        keep(&near.other(MERGED), name, version, [json!(good), json!({})]).await?;
    }
    Ok(Some(good))
}

/// How a caller wants the settings.
pub(super) struct Ask {
    /// Whether the caller can change them.
    pub(super) copy: bool,
    /// `None` is the file of the active home.
    pub(super) path: Option<PathBuf>,
    /// Whether the memory gets them.
    pub(super) backup: bool,
    /// Whether to keep a copy of the file.
    pub(super) copies: bool,
    /// Whether a broken file is an error for the caller.
    pub(super) strict: bool,
}

/// The settings with all defaults, the rules of the administrator and the values of the variables.
pub(super) async fn all<'a>(near: &Live<'a>, ask: &Ask) -> Step<Settings<'a>> {
    in_one_scope(near, Box::pin(load(near, ask))).await
}

async fn load<'a>(near: &Live<'a>, ask: &Ask) -> Step<Settings<'a>> {
    if ask.path.is_none()
        && let Some(settings) = worker(near).await?
    {
        let settings: Value = settings.field("").await?;
        let settings = merge::merged(
            &defaults(near).await?,
            Dictionary::or_empty(Some(&settings)),
        );
        return Ok(Settings::New(json!(settings)));
    }
    let ignored = backend::is_ignored(near).await?;
    let name = |path: &Path| {
        if ignored {
            text(path) + "\0ignored"
        } else {
            text(path)
        }
    };
    let path = target(near, ask.path.as_ref()).await?;
    if let Ok((_, version)) = versions(near, &path, ignored).await
        && let Ok(Some(found)) = known(near, &name(&path), version.as_ref(), ask.strict).await
    {
        return given(found, ask.copy).await;
    }
    let read = async {
        if ask.path.is_none() {
            let ensured = near.other(config!("_HERMES_HOME_ENSURED"));
            layout::initialize(near, &active(near).await?, Some(&ensured)).await?;
        }
        let path = target(near, ask.path.as_ref()).await?;
        make(near, ask, &path, &name(&path), ignored).await
    };
    near.other(LOCK).hold("", read).await
}

async fn make<'a>(
    near: &Live<'a>,
    ask: &Ask,
    path: &Path,
    name: &str,
    ignored: bool,
) -> Step<Settings<'a>> {
    let (user_version, version) = versions(near, path, ignored).await?;
    if let Some(found) = known(near, name, version.as_ref(), ask.strict).await? {
        return given(found, ask.copy).await;
    }
    let table = near.other(MERGED);
    let (mut config, mut user) = (defaults(near).await?, Dictionary::default());
    if user_version.is_some() {
        match with_user(near, (path, name), &config, ask.copies).await {
            Ok(done) => (config, user) = done,
            Err(error) if ask.strict || error.is_cancel() => return Err(error),
            Err(error) => {
                let fault = Fault::known(near, &error).await?;
                let version = version.as_ref().filter(|_| ask.backup);
                if let Some(good) = last_good(near, (path, name), version, &fault).await? {
                    return given(good, ask.copy).await;
                }
                let config = expanded(near, &merge::canonical(near, config).await?).await?;
                let config = merge::with_rules(near, config).await?.0;
                let more = json!({"fallback": "defaults"});
                let failed = failed_read(near, json!(config), &fault, more).await?;
                if let Some(version) = version {
                    keep(&table, name, version, [json!(failed), json!({})]).await?;
                }
                return given(failed, ask.copy).await;
            }
        }
    }
    let canonical = merge::canonical(near, config).await?;
    let (config, rules) = merge::with_rules(near, expanded(near, &canonical).await?).await?;
    let has_user = user_version.is_some() && !user.0.is_empty();
    if ask.backup {
        near.other(LAST)
            .put("", name, has_user.then_some(&config))
            .await?;
    }
    if ask.path.is_none() {
        let secrets = config.part("security").value("redact_secrets");
        note_policy(near, "note_config_policy", &secrets).await?;
    }
    let done = if has_user || ignored {
        Settings::New(json!(config))
    } else {
        Settings::Kept(empty_read(near, Some(json!(config))).await?)
    };
    if !ask.backup {
        return Ok(done);
    }
    let Some(version) = version else {
        remove(near, MERGED, name).await?;
        return Ok(done);
    };
    let kept = match &done {
        Settings::New(value) => value.clone(),
        Settings::Kept(object) => {
            json!(given(near.other("copy:copy").part_of("", [object]).await?, true).await?)
        }
    };
    let mut variables = Map::new();
    env_refs::snapshot(near, &json!(canonical), &mut variables).await?;
    if let Some(rules) = rules {
        env_refs::snapshot(near, &rules, &mut variables).await?;
    }
    keep(&table, name, &version, [kept, variables.into()]).await?;
    if ask.copy {
        return Ok(done);
    }
    Ok(match hit(&table, name, &version).await? {
        Some(kept) => Settings::Kept(kept),
        None => done,
    })
}

/// Tells the part that hides secrets what the settings say.
pub(super) async fn note_policy(near: &Live<'_>, setter: &str, value: &Value) -> Step<()> {
    let modules = near.other("sys:modules");
    let Some(redact) = modules.make("get", ["agent.redact"]).await? else {
        return Ok(());
    };
    let home = key(near, &active(near).await?).await?;
    let none = Value::Null;
    let args = (&redact, setter, none);
    let Some(note) = near.other("builtins:getattr").make("", args).await? else {
        return Ok(());
    };
    note.call::<Value>("", (home, value)).await.map(drop)
}

/// The last settings of the user that Hermes could read. They are empty when there are none.
async fn recover<'a>(
    near: &Live<'a>,
    (path, name): (&Path, &str),
    fault: &Fault,
    copy: bool,
    with_raw: bool,
) -> Step<Settings<'a>> {
    let mut good = if with_raw {
        last_raw(near, name).await?
    } else {
        None
    };
    if good.is_none() {
        good = near.other(LAST_RAW).make("get", [name]).await?;
    }
    let (from, good) = match good {
        Some(good) => ("last-known-good", Some(given(good, copy).await?)),
        None => (
            "last-known-good-backup",
            backups::newest_good(near, path).await?.map(Settings::New),
        ),
    };
    errors::warn(
        near,
        path,
        fault,
        if good.is_some() { from } else { "defaults" },
    )
    .await?;
    Ok(good.unwrap_or_else(|| Settings::New(json!({}))))
}

/// The settings of the user with the values of the variables and the rules of the administrator.
async fn with_overlay(near: &Live<'_>, mut raw: Dictionary) -> Step<Dictionary> {
    if raw.has("agent") {
        let agent = section(near, &raw, "agent").await?;
        raw.put("agent", json!(agent));
    }
    let settings = expanded(near, &raw).await?;
    let done = managed::overlay(near, settings.clone(), false, true).await?;
    merge::models(near, done.unwrap_or(settings)).await
}

pub(super) struct AskUser {
    pub(super) path: Option<PathBuf>,
    pub(super) strict: bool,
    pub(super) backup: bool,
    /// Whether to keep a copy of the file. `None` is only for the file of the active home.
    pub(super) copies: Option<bool>,
}

/// The settings of the user, without the defaults.
pub(super) async fn user(near: &Live<'_>, ask: &AskUser) -> Step<Dictionary> {
    in_one_scope(near, Box::pin(load_user(near, ask))).await
}

async fn load_user(near: &Live<'_>, ask: &AskUser) -> Step<Dictionary> {
    if let Some(settings) = worker(near).await? {
        let settings: Value = settings.field("").await?;
        return with_overlay(near, Dictionary::or_empty(Some(&settings))).await;
    }
    if backend::is_ignored(near).await? {
        return with_overlay(near, Dictionary::default()).await;
    }
    let path = target(near, ask.path.as_ref()).await?;
    let name = text(&path);
    if is_there(near, EFFECTIVE, &name).await?
        && let Some(version) = versions(near, &path, false).await?.1
        && let Some(row) = known_user(near, &name, &version).await?
        && (!ask.strict || row.is_mapping)
    {
        return Ok(row.settings);
    }
    near.other(LOCK)
        .hold("", make_user(near, ask, &path, &name))
        .await
}

/// A row of the memory: the settings, the variables in them, and whether the file had a dictionary at its top.
struct UserRow {
    settings: Dictionary,
    variables: Value,
    is_mapping: bool,
}

async fn known_user(near: &Live<'_>, name: &str, version: &Version) -> Step<Option<UserRow>> {
    let Some(row) = of_version(&near.other(EFFECTIVE), name, version).await? else {
        return Ok(None);
    };
    let start = version.len();
    let variables: Map<String, Value> = row.value(start + 1).await?;
    if !env_refs::is_current(near, &variables).await? {
        return Ok(None);
    }
    let settings: Value = row.value(start).await?;
    Ok(Some(UserRow {
        settings: Dictionary::or_empty(Some(&settings)),
        variables: variables.into(),
        is_mapping: row.value::<Value>(start + 2).await? == true,
    }))
}

/// The dictionary at the top of the file, or an error.
async fn mapping(near: &Live<'_>, path: &Path) -> Step<Dictionary> {
    let value = backend::read(near, path).await?;
    match Dictionary::of(&value) {
        Some(rows) => Ok(rows),
        None if value.is_null() => Ok(Dictionary::default()),
        None => Err(HermesError::new(
            "builtins:TypeError",
            "config.yaml root is not a mapping",
        )),
    }
}

async fn make_user(near: &Live<'_>, ask: &AskUser, path: &Path, name: &str) -> Step<Dictionary> {
    let table = near.other(EFFECTIVE);
    let (user_version, version) = versions(near, path, false).await?;
    if let Some(version) = &version
        && let Some(row) = known_user(near, name, version).await?
    {
        if ask.strict && !row.is_mapping {
            mapping(near, path).await?;
            if ask.backup {
                keep(
                    &table,
                    name,
                    version,
                    [json!(row.settings), row.variables, json!(true)],
                )
                .await?;
            }
        }
        return Ok(row.settings);
    }
    let raw_hit = match &user_version {
        Some(version) => hit(&near.other(RAW), name, version).await?,
        None => None,
    };
    let (mut raw, mut recovered) = (Dictionary::default(), false);
    let mut is_mapping = user_version.is_none().then_some(true);
    if let Some(found) = raw_hit {
        let value: Value = found.field("").await?;
        raw = Dictionary::or_empty(Some(&value));
        if ask.backup {
            near.other(LAST_RAW).put("", name, &raw).await?;
        }
    } else if let Some(version) = &user_version {
        match backend::read(near, path).await {
            Err(error) if ask.strict || error.is_cancel() => return Err(error),
            Err(error) => {
                let fault = Fault::known(near, &error).await?;
                raw = match recover(near, (path, name), &fault, false, false).await? {
                    Settings::New(value) => Dictionary::or_empty(Some(&value)),
                    Settings::Kept(object) => Dictionary::or_empty(Some(&object.field("").await?)),
                };
                recovered = true;
            }
            Ok(value) => {
                let rows = Dictionary::of(&value);
                is_mapping = Some(value.is_null() || rows.is_some());
                if ask.strict && is_mapping == Some(false) {
                    return Err(HermesError::new(
                        "builtins:TypeError",
                        "config.yaml root is not a mapping",
                    ));
                }
                raw = rows.unwrap_or_default();
                if ask.backup {
                    note_raw(near, ask, (path, name), version, &raw).await?;
                }
            }
        }
    }
    if ask.strict && is_mapping.is_none() {
        mapping(near, path).await?;
        is_mapping = Some(true);
    }
    let mut variables = Map::new();
    env_refs::snapshot(near, &json!(raw), &mut variables).await?;
    let rules = managed::config(near, false).await?;
    env_refs::snapshot(near, &json!(rules), &mut variables).await?;
    let settings = with_overlay(near, raw).await?;
    match version.filter(|_| !recovered) {
        _ if !ask.backup => {}
        Some(version) => {
            let row = [json!(settings), variables.into(), json!(is_mapping)];
            keep(&table, name, &version, row).await?;
        }
        None => remove(near, EFFECTIVE, name).await?,
    }
    Ok(settings)
}

async fn note_raw(
    near: &Live<'_>,
    ask: &AskUser,
    (path, name): (&Path, &str),
    version: &Version,
    raw: &Dictionary,
) -> Step<()> {
    keep(&near.other(RAW), name, version, [json!(raw)]).await?;
    near.other(LAST_RAW).put("", name, raw).await?;
    let copies = match ask.copies {
        Some(copies) => copies,
        None => path == path_of_config(near).await?,
    };
    if copies {
        backups::make(near, path, "good").await?;
    }
    Ok(())
}

/// The settings as the user wrote them, or the last ones that Hermes could read.
pub(super) async fn good_raw<'a>(
    near: &Live<'a>,
    path: Option<PathBuf>,
    copy: bool,
) -> Step<Settings<'a>> {
    let table = near.other(RECOVERED);
    if table.length().await? > 0 && (path.is_some() || worker(near).await?.is_none()) {
        let path = target(near, path.as_ref()).await?;
        let name = text(&path);
        if let Some(row) = table.make("get", [&name]).await? {
            let version = backend::or_none(near, backend::cache_version(near, &path).await).await?;
            let known: Option<Tuple<Version>> = row.value(0).await?;
            if known.map(|known| known.items) == version
                && let Some(settings) = row.item(1).await?
            {
                return given(settings, copy).await;
            }
        }
        remove(near, RECOVERED, &name).await?;
    }
    let settings = raw(near, copy, false, path.clone()).await?;
    let Settings::Kept(failed) = &settings else {
        return forget_recovered(near, path.as_ref())
            .await
            .map(|()| settings);
    };
    if !failed.is_one_of(&[FAILED]).await? {
        return forget_recovered(near, path.as_ref())
            .await
            .map(|()| settings);
    }
    let error: HermesError = failed.field("read_error").await?;
    let fault = Fault::known(near, &error).await?;
    let version: Option<Tuple<Version>> = failed.field("cache_key").await?;
    let work = async {
        let path = target(near, path.as_ref()).await?;
        let name = text(&path);
        let good = recover(near, (&path, &name), &fault, false, true).await?;
        if fault.is_os || version.is_none() {
            return match good {
                Settings::Kept(good) => given(good, copy).await,
                new => Ok(new),
            };
        }
        table
            .put(
                "",
                &name,
                Tuple {
                    items: (version, &good),
                },
            )
            .await?;
        match table.part_of("get", [&name]).await?.item(1).await? {
            Some(kept) => given(kept, copy).await,
            None => Ok(good),
        }
    };
    near.other(LOCK).hold("", work).await
}

async fn forget_recovered(near: &Live<'_>, path: Option<&PathBuf>) -> Step<()> {
    if near.other(RECOVERED).length().await? > 0 {
        let path = target(near, path).await?;
        remove(near, RECOVERED, &text(&path)).await?;
    }
    Ok(())
}

/// The settings of the user for a change of the file. Any fault is an error, so nobody writes over a broken file.
pub(super) async fn strict(near: &Live<'_>, path: &Path) -> Step<Value> {
    let refuse = async |error: &HermesError, reason: &str, fix: &str| -> Step<HermesError> {
        let fault = Fault::known(near, error).await?;
        Ok(fault.refusal(path, reason, fix).because(error))
    };
    let version = match backend::cache_version(near, path).await {
        Ok(version) => version,
        Err(error) if error.is("builtins:FileNotFoundError") => return Ok(json!({})),
        Err(error) if backend::is_os(near, &error).await? => {
            return Err(refuse(&error, "cannot be accessed", errors::FIX_RIGHTS).await?);
        }
        Err(error) => return Err(error),
    };
    let (table, name) = (near.other(STRICT), text(path));
    if let Some(found) = hit(&table, &name, &version).await? {
        return found.field("").await;
    }
    let value = match backend::read(near, path).await {
        Ok(value) => value,
        Err(error) if error.is_cancel() => return Err(error),
        Err(error) if backend::is_os(near, &error).await? => {
            return Err(refuse(&error, "cannot be read", errors::FIX_RIGHTS).await?);
        }
        Err(error) => {
            errors::warn(
                near,
                path,
                &Fault::known(near, &error).await?,
                "refuse-write",
            )
            .await?;
            return Err(refuse(
                &error,
                "has a formatting error",
                &errors::fix_yaml(near).await?,
            )
            .await?);
        }
    };
    if value.is_null() {
        return Ok(json!({}));
    }
    if Dictionary::of(&value).is_none() {
        let error = no_mapping(&value);
        errors::warn(
            near,
            path,
            &Fault::known(near, &error).await?,
            "refuse-write",
        )
        .await?;
        let reason = format!(
            "must start with settings names, but its top level is a {}",
            crate::python::class_name(&value)
        );
        return Err(refuse(&error, &reason, &errors::fix_yaml(near).await?).await?);
    }
    keep(&table, &name, &version, [value.clone()]).await?;
    Ok(value)
}
