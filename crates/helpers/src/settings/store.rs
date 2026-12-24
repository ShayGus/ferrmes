//! The object that reads the settings of one home. It is `hermes_cli.config_store`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{
    backend, managed, path_of_config,
    read::{self, Ask, AskUser, Settings, all, fresh, good_raw, raw, strict, user},
    worker,
};
use crate::{
    helpers::{
        homes::{active, key, root_for},
        paths::{sent, text},
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath, Tuple},
    },
    step::{Step, new},
};

macro_rules! store {
    ($name:literal) => {
        concat!("hermes_cli.config_store:", $name)
    };
}

const ACTIVE: &str = store!("_ACTIVE_STORE");

pub(super) const RULES: &[Rule] =
    &[
        flow!(
            store!("ConfigStore.__init__"),
            |call, home: Option<AnyPath>, config_path: Option<AnyPath>, _is_root: bool| async move {
                let me = Live::argument(call, "self");
                let wrong = |text: &str| Err(HermesError::new("builtins:ValueError", text));
                if home.is_some() && config_path.is_some() {
                    return wrong("pass either home or config_path, not both");
                }
                if _is_root && (home.is_some() || config_path.is_some()) {
                    return wrong(
                        "ConfigStore.root() cannot be combined with explicit home/config_path",
                    );
                }
                let path = config_path
                    .map(|path| path.0)
                    .or_else(|| Some(home?.0.join(backend::FILE)));
                me.set("_explicit_path", path.map(sent)).await?;
                me.set("_is_root", _is_root).await
            }
        ),
        flow!(store!("ConfigStore.active"), |call| async {
            Ok::<_, HermesError>(json!(Live::name(call, ACTIVE)))
        }),
        flow!(store!("ConfigStore.root"), |call| async {
            Ok::<_, HermesError>(json!(Live::name(call, store!("_ROOT_STORE"))))
        }),
        flow!(store!("ConfigStore.for_home"), |call| async {
            let home = Live::argument(call, "home");
            Live::argument(call, "cls")
                .make_named("", (), json!({"home": home}))
                .await
        }),
        flow!(store!("ConfigStore.for_path"), |call| async {
            let path = Live::argument(call, "config_path");
            Live::argument(call, "cls")
                .make_named("", (), json!({"config_path": path}))
                .await
        }),
        flow!(store!("ConfigStore.config_path"), |call| async {
            path_of(&Live::argument(call, "self")).await.map(sent)
        })
        .alone(),
        flow!(store!("ConfigStore.home"), |call| async {
            Ok::<_, HermesError>(sent(home_of(
                &path_of(&Live::argument(call, "self")).await?,
            )))
        })
        .alone(),
        flow!(store!("ConfigStore.layout"), |call| async {
            let me = Live::argument(call, "self");
            let home = home_of(&path_of(&me).await?);
            Ok::<_, HermesError>(new(
                "hermes_cli.home_layout:HomeLayout",
                [sent(home)],
                json!({}),
            ))
        }),
        flow!(store!("ConfigStore.exists"), |call| async {
            let me = Live::argument(call, "self");
            let path = path_of(&me).await?;
            me.other("hermes_cli.config_backend:config_exists")
                .call::<bool>("", [sent(path)])
                .await
        }),
        flow!(store!("ConfigStore.version"), |call| async {
            let me = Live::argument(call, "self");
            let version = backend::cache_version(&me, &path_of(&me).await?).await?;
            Ok::<_, HermesError>(Tuple { items: version })
        })
        .alone(),
        flow!(store!("ConfigStore.version_or_none"), |call| async {
            let me = Live::argument(call, "self");
            let version = backend::cache_version(&me, &path_of(&me).await?).await;
            Ok::<_, HermesError>(
                backend::or_none(&me, version)
                    .await?
                    .map(|items| Tuple { items }),
            )
        })
        .alone(),
        flow!(store!("ConfigStore.cas_version"), |call| async {
            let me = Live::argument(call, "self");
            let version = backend::version(&me, &path_of(&me).await?).await;
            Ok::<_, HermesError>(
                backend::or_none(&me, version)
                    .await?
                    .map(|items| Tuple { items }),
            )
        })
        .alone(),
        flow!(
            store!("ConfigStore.read"),
            |call, layer: Value, on_error: Value, readonly: bool, backup: bool| async move {
                let me = Live::argument(call, "self");
                let layer = word(&layer, "ConfigLayer", &["raw", "effective", "merged"])?;
                let error = word(&on_error, "OnReadError", &["recover", "raise", "empty"])?;
                let way = Way {
                    layer,
                    error,
                    is_readonly: readonly,
                };
                read(&me, &way, backup).await
            }
        )
        .alone(),
        flow!(store!("ConfigStore.read_unbuffered"), |call| async {
            let me = Live::argument(call, "self");
            let inner = async || match worker(&me).await? {
                Some(settings) => Ok(Settings::New(settings.field("").await?)),
                None => fresh(&me, None).await,
            };
            if me.field("_is_root").await? {
                return at_root(&me, inner()).await;
            }
            if let Some(path) = explicit(&me).await? {
                if worker(&me).await?.is_some() {
                    refuse_other_home(&me, &home_of(&path)).await?;
                }
                return fresh(&me, Some(path)).await;
            }
            inner().await
        })
        .alone(),
        flow!(store!("ConfigStore.invalidate"), |call| async {
            let me = Live::argument(call, "self");
            let path = path_of(&me).await?;
            forget(&me, Some(&text(&path)), false).await
        })
        .alone(),
        flow!(store!("ConfigStore.clear_all_caches"), |call| async {
            forget(&Live::argument(call, "cls"), None, false).await
        })
        .alone(),
        flow!(
            store!("_evict_caches"),
            |call, path_key: Option<String>, keep_lkg: bool| async move {
                forget(&Live::name(call, ACTIVE), path_key.as_deref(), keep_lkg).await
            }
        )
        .alone(),
        flow!(
            store!("_refuse_worker_cross_profile"),
            |call, home: AnyPath| async move {
                refuse_other_home(&Live::name(call, ACTIVE), &home.0).await
            }
        )
        .alone(),
        flow!(store!("without_config_backups"), |call| async {
            let state = Live::name(call, store!("_NO_BACKUPS"));
            let token = state.part_of("set", [true]).await?;
            let given = call.give::<Value>(Value::Null).await;
            state.call::<Value>("reset", [token]).await?;
            given.map(drop)
        }),
    ];

fn home_of(path: &Path) -> PathBuf {
    path.parent().unwrap_or(Path::new(".")).to_owned()
}

/// The value of a choice, given as itself or as its text.
fn word(given: &Value, class: &str, choices: &[&'static str]) -> Step<&'static str> {
    let text = given.get("v").unwrap_or(given);
    let found = choices.iter().find(|choice| text == **choice);
    found.copied().ok_or_else(|| {
        let text = format!("{} is not a valid {class}", crate::python::repr(text));
        HermesError::new("builtins:ValueError", text)
    })
}

async fn explicit(me: &Live<'_>) -> Step<Option<PathBuf>> {
    let path: Option<HermesPath> = me.field("_explicit_path").await?;
    Ok(path.map(|path| path.path))
}

async fn path_of(me: &Live<'_>) -> Step<PathBuf> {
    if let Some(path) = explicit(me).await? {
        return Ok(path);
    }
    if me.field("_is_root").await? {
        return Ok(root_for(me, None).await?.join(backend::FILE));
    }
    path_of_config(me).await
}

/// What a caller wants to read, and what it wants when the file is broken.
struct Way {
    layer: &'static str,
    error: &'static str,
    is_readonly: bool,
}

async fn read<'a>(me: &Live<'a>, way: &Way, backup: bool) -> Step<Settings<'a>> {
    let backup = backup
        && !me
            .other(store!("_NO_BACKUPS"))
            .call::<bool>("get", ())
            .await?;
    if (way.layer, way.error) != ("raw", "empty") && way.error == "empty" {
        let text = format!(
            "{} does not support OnReadError.EMPTY",
            way.layer.to_uppercase()
        );
        return Err(HermesError::new("builtins:ValueError", text));
    }
    if me.field("_is_root").await? {
        return at_root(me, one(me, way, None, backup, backup)).await;
    }
    let Some(path) = explicit(me).await? else {
        return one(me, way, None, backup, backup).await;
    };
    if (way.layer, way.error) == ("raw", "raise") {
        return one(me, way, Some(path), backup, false).await;
    }
    let home = home_of(&path);
    if worker(me).await?.is_some() {
        refuse_other_home(me, &home).await?;
        return one(me, way, None, backup, backup).await;
    }
    let is_active = key(me, &home).await? == key(me, &active(me).await?).await?
        && path.file_name().is_some_and(|name| name == backend::FILE);
    let work = one(me, way, Some(path), backup, backup && is_active);
    if way.layer != "raw" && !is_active {
        return in_home(me, &home, work).await;
    }
    work.await
}

/// One read. `copies` says whether to keep a copy of the file.
async fn one<'a>(
    near: &Live<'a>,
    way: &Way,
    path: Option<PathBuf>,
    backup: bool,
    copies: bool,
) -> Step<Settings<'a>> {
    let is_strict = way.error == "raise";
    match way.layer {
        "merged" => {
            let ask = Ask {
                copy: !way.is_readonly,
                path,
                backup,
                copies,
                strict: is_strict,
            };
            all(near, &ask).await
        }
        "effective" => {
            let ask = AskUser {
                path,
                strict: is_strict,
                backup,
                copies: Some(copies),
            };
            user(near, &ask)
                .await
                .map(|settings| Settings::New(json!(settings)))
        }
        _ if way.error == "empty" => raw(near, !way.is_readonly, true, path).await,
        _ if way.error == "recover" => good_raw(near, path, !way.is_readonly).await,
        _ => {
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
    }
}

/// Does the work for another home, with its own secrets.
async fn in_home<'a, T: 'a>(
    near: &Live<'a>,
    home: &Path,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    let bind = near.other("agent.runtime_scope:bind_profile_scope");
    let scope = bind
        .open("", [sent(home.into())], json!({"hydrate_secrets": false}))
        .await?;
    let done = work.await;
    scope.leave(done).await
}

/// Does the work for the main home.
async fn at_root<'a, T: 'a>(near: &Live<'a>, work: impl Future<Output = Step<T>>) -> Step<T> {
    let root = root_for(near, None).await?;
    if worker(near).await?.is_none() {
        return in_home(near, &root, work).await;
    }
    if key(near, &active(near).await?).await? != key(near, &root).await? {
        let text = "a managed worker serving a named profile cannot read the root config";
        return Err(HermesError::new(
            "hermes_cli.config_effective:RootConfigUnavailable",
            text,
        ));
    }
    work.await
}

async fn refuse_other_home(near: &Live<'_>, home: &Path) -> Step<()> {
    if key(near, home).await? == key(near, &active(near).await?).await? {
        return Ok(());
    }
    let text = format!(
        "a managed worker cannot access config for another profile: {}",
        text(home)
    );
    Err(HermesError::new("builtins:PermissionError", text))
}

/// Removes the settings of a file from the memory, or of all files. With `keep_last`, the last good ones stay.
pub(super) async fn forget(near: &Live<'_>, name: Option<&str>, keep_last: bool) -> Step<()> {
    let mut tables = vec![
        read::RAW,
        read::MERGED,
        read::EFFECTIVE,
        read::RECOVERED,
        read::STRICT,
        super::errors::FAILURES,
    ];
    if !keep_last {
        tables.extend([read::LAST, read::LAST_RAW]);
    }
    let work = async {
        for table in &tables {
            let cache = near.other(table);
            let Some(name) = name else {
                cache.call::<Value>("clear", ()).await?;
                continue;
            };
            cache.call::<Value>("pop", (name, Value::Null)).await?;
            if [read::MERGED, read::LAST].contains(table) {
                cache
                    .call::<Value>("pop", (format!("{name}\0ignored"), Value::Null))
                    .await?;
            }
        }
        Ok(())
    };
    near.other(read::LOCK).hold("", work).await?;
    if name.is_none() {
        managed::forget(near).await?;
    }
    Ok(())
}
