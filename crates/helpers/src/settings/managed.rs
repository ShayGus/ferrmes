//! The rules of the administrator: settings and variables that the user cannot change. It is `hermes_cli.managed_scope`.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{
    Dictionary, backend, env_refs,
    files::{keep, of_version, signature, with_digest},
    merge::{merged, models},
};
use crate::{
    helpers::{
        env::{var, word},
        folders::failed,
        paths::{path, sent, text},
    },
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, Set, Tuple},
    },
    secrets::env_files,
    step::Step,
};

macro_rules! rules {
    ($name:literal) => {
        concat!("hermes_cli.managed_scope:", $name)
    };
}

const LOG: &str = rules!("logger");
const LOCK: &str = rules!("_CACHE_LOCK");

pub(super) const RULES: &[Rule] = &[
    flow!(rules!("_under_pytest"), |call| async {
        is_test(&Live::name(call, LOG)).await
    }),
    flow!(rules!("get_managed_dir"), |call| async {
        let folder = given_folder(&Live::name(call, LOG)).await?;
        Ok::<_, HermesError>(folder.filter(|path| path.is_dir()).map(sent))
    })
    .alone(),
    flow!(rules!("_raise_if_managed_dir_unreadable"), |call| async {
        check_folder(&Live::name(call, LOG)).await
    })
    .alone(),
    flow!(rules!("invalidate_managed_cache"), |call| async {
        forget(&Live::name(call, LOG)).await
    }),
    flow!(
        rules!("load_managed_config"),
        |call, strict: bool| async move { config(&Live::name(call, LOG), strict).await }
    )
    .alone(),
    flow!(
        rules!("_parse_managed_config"),
        |call, path: AnyPath| async move {
            let value = backend::read_file(&Live::name(call, LOG), &path.0).await?;
            Ok::<_, HermesError>(if value.is_null() { json!({}) } else { value })
        }
    ),
    flow!(rules!("load_managed_env"), |call| async {
        variables(&Live::name(call, LOG)).await
    })
    .alone(),
    flow!(
        rules!("promote_bare_models"),
        |call, config: Value, managed: Value| async move {
            let rows = |value: &Value| Dictionary::or_empty(Some(value));
            Ok::<_, HermesError>(Tuple {
                items: same_models(rows(&config), rows(&managed)),
            })
        }
    ),
    flow!(
        rules!("apply_managed_overlay"),
        |call, strict: bool, expand: bool| async move {
            let config = Live::argument(call, "config");
            let known: Value = config.field("").await?;
            let known = Dictionary::or_empty(Some(&known));
            Ok::<_, HermesError>(match overlay(&config, known, strict, expand).await? {
                Some(done) => json!(done),
                None => json!(config),
            })
        }
    )
    .alone(),
    flow!(
        rules!("_flatten_keys"),
        |call, d: Value, prefix: String| async move {
            let mut all = BTreeSet::new();
            flat(&Dictionary::or_empty(Some(&d)), &prefix, &mut all);
            Ok::<_, HermesError>(Set {
                items: all.into_iter().collect::<Vec<_>>(),
                is_frozen: false,
            })
        }
    ),
    flow!(rules!("managed_config_keys"), |call| async {
        let all = names(&Live::name(call, LOG)).await?;
        Ok::<_, HermesError>(Set {
            items: all.into_iter().collect::<Vec<_>>(),
            is_frozen: false,
        })
    })
    .alone(),
    flow!(
        rules!("is_key_managed"),
        |call, dotted_key: String| async move {
            Ok::<_, HermesError>(names(&Live::name(call, LOG)).await?.contains(&dotted_key))
        }
    )
    .alone(),
    flow!(rules!("is_env_managed"), |call, name: String| async move {
        Ok::<_, HermesError>(variables(&Live::name(call, LOG)).await?.contains_key(&name))
    })
    .alone(),
    flow!(rules!("pinned_terminal_backend"), |call| async {
        let near = Live::name(call, LOG);
        let config = overlay(&near, Dictionary::default(), false, true)
            .await?
            .unwrap_or_default();
        let backend = config.part("terminal").value("backend");
        let backend = backend.as_str().map(|name| strip(name).to_owned());
        Ok::<_, HermesError>(backend.filter(|name| !name.is_empty()))
    })
    .alone(),
];

/// The folder of the administrator of this computer must not change a test.
async fn is_test(near: &Live<'_>) -> Step<bool> {
    var(near, "PYTEST_CURRENT_TEST")
        .await
        .map(|found| found.is_some())
}

/// The path of the folder, also when it is not there.
async fn given_folder(near: &Live<'_>) -> Step<Option<PathBuf>> {
    let given = word(near, "HERMES_MANAGED_DIR").await?;
    if !given.is_empty() {
        return Ok(Some(path(&given)));
    }
    if is_test(near).await? {
        return Ok(None);
    }
    let default: Option<AnyPath> = near.other(rules!("_DEFAULT_MANAGED_DIR")).field("").await?;
    Ok(default.map(|path| path.0))
}

pub(crate) async fn folder(near: &Live<'_>) -> Step<Option<PathBuf>> {
    let folder: Option<AnyPath> = near.other(rules!("get_managed_dir")).call("", ()).await?;
    Ok(folder.map(|path| path.0))
}

async fn check_folder(near: &Live<'_>) -> Step<()> {
    let Some(path) = given_folder(near).await? else {
        return Ok(());
    };
    match fs::metadata(&path) {
        Err(error)
            if ![io::ErrorKind::NotFound, io::ErrorKind::NotADirectory].contains(&error.kind()) =>
        {
            Err(failed(&error, &path))
        }
        _ => Ok(()),
    }
}

pub(super) async fn forget(near: &Live<'_>) -> Step<()> {
    let work = async {
        for name in [rules!("_CONFIG_CACHE"), rules!("_ENV_CACHE")] {
            near.other(name).call::<Value>("clear", ()).await?;
        }
        Ok(())
    };
    near.other(LOCK).hold("", work).await
}

/// What `read` makes of a file, until the file changes. A file that nobody can read gives a warning, or an error with
/// `strict`.
async fn cached(
    near: &Live<'_>,
    path: &Path,
    cache: &str,
    strict: bool,
    read: impl Future<Output = Step<Value>>,
) -> Step<Option<Value>> {
    let facts = match fs::metadata(path) {
        Ok(facts) => facts,
        Err(error) if strict && error.kind() != io::ErrorKind::NotFound => {
            return Err(failed(&error, path));
        }
        Err(_) => return Ok(None),
    };
    let version = with_digest(path, signature(&facts), false);
    let (table, lock, name) = (near.other(cache), near.other(LOCK), text(path));
    let known = async {
        match of_version(&table, &name, &version).await? {
            Some(row) => row.value::<Value>(version.len()).await.map(Some),
            None => Ok(None),
        }
    };
    if let Some(known) = lock.hold("", known).await?.filter(|known| !known.is_null()) {
        return Ok(Some(known));
    }
    let value = match read.await {
        Ok(value) => value,
        Err(error) if strict || error.is_cancel() => return Err(error),
        Err(error) => {
            let text = "managed scope: failed to parse %s: %s — IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart.";
            near.other(LOG)
                .call::<()>("warning", (text, sent(path.into()), error.text()))
                .await?;
            return Ok(None);
        }
    };
    lock.hold("", keep(&table, &name, &version, [value.clone()]))
        .await?;
    Ok(Some(value))
}

async fn file(near: &Live<'_>, name: &str, strict: bool) -> Step<Dictionary> {
    let Some(folder) = folder(near).await? else {
        if strict {
            check_folder(near).await?;
        }
        return Ok(Dictionary::default());
    };
    let path = folder.join(name);
    let read = async {
        let value = if name == ".env" {
            let raw = fs::read(&path).map_err(|error| failed(&error, &path))?;
            backend::text_of(&raw)?;
            env_files::load(near, &path, false).await?.into()
        } else {
            backend::read_file(near, &path).await?
        };
        Ok(if value.is_null() { json!({}) } else { value })
    };
    let cache = if name == ".env" {
        rules!("_ENV_CACHE")
    } else {
        rules!("_CONFIG_CACHE")
    };
    match cached(near, &path, cache, strict, read).await? {
        None => Ok(Dictionary::default()),
        Some(value) => match Dictionary::of(&value) {
            Some(rows) => Ok(rows),
            None if strict => {
                let text = format!("managed {name}: the top level must be a mapping");
                Err(HermesError::new("builtins:ValueError", text))
            }
            None => Ok(Dictionary::default()),
        },
    }
}

/// The settings of the administrator. They are empty when there are none.
pub(crate) async fn config(near: &Live<'_>, strict: bool) -> Step<Dictionary> {
    if !backend::has_rules(near).await? {
        return Ok(Dictionary::default());
    }
    file(near, "config.yaml", strict).await
}

pub(crate) async fn variables(near: &Live<'_>) -> Step<Map<String, Value>> {
    let rows = file(near, ".env", false).await?.0.into_iter();
    Ok(rows
        .filter_map(|(name, value)| Some((name.as_str()?.to_owned(), value)))
        .collect())
}

/// When one side has only the name of the model and the other has more, both get the longer form.
pub(super) fn same_models(
    mut config: Dictionary,
    mut rules: Dictionary,
) -> (Dictionary, Dictionary) {
    let long = |model: Value| json!({"default": model});
    if rules.value("model").is_string() {
        let model = long(rules.value("model"));
        rules.put("model", model);
    }
    if config.value("model").is_string() && rules.named("model").and_then(Dictionary::of).is_some()
    {
        let model = long(config.value("model"));
        config.put("model", model);
    }
    (config, rules)
}

/// The settings with the rules over them. `None` when no rule changes them.
pub(crate) async fn overlay(
    near: &Live<'_>,
    settings: Dictionary,
    strict: bool,
    expand: bool,
) -> Step<Option<Dictionary>> {
    let work = async {
        let rules = config(near, strict).await?;
        if rules.0.is_empty() {
            return Ok::<_, HermesError>(None);
        }
        let rules = if expand {
            Dictionary::or_empty(Some(&env_refs::expand(near, json!(rules)).await?))
        } else {
            rules
        };
        let (settings, rules) = same_models(settings, models(near, rules).await?);
        Ok(Some(merged(&settings, rules)))
    };
    match work.await {
        Err(error) if !strict && !error.is_cancel() => {
            let text = "managed scope: failed to apply config overlay";
            crate::step::log_error(near, "hermes_cli.managed_scope", "warning", text, &error)
                .await?;
            Ok(None)
        }
        done => done,
    }
}

fn flat(rows: &Dictionary, prefix: &str, all: &mut BTreeSet<String>) {
    for (key, value) in &rows.0 {
        let key = str_of(key);
        let name = if prefix.is_empty() {
            key
        } else {
            format!("{prefix}.{key}")
        };
        match Dictionary::of(value).filter(|rows| !rows.0.is_empty()) {
            Some(rows) => flat(&rows, &name, all),
            None => drop(all.insert(name)),
        }
    }
}

async fn names(near: &Live<'_>) -> Step<BTreeSet<String>> {
    let mut all = BTreeSet::new();
    flat(&config(near, false).await?, "", &mut all);
    Ok(all)
}
