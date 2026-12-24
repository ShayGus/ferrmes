//! Copies of the settings file: of each version that Hermes could read, and of each broken one. It is
//! `hermes_cli.config_backups`.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{Dictionary, backend, layout::close_file};
use crate::{
    helpers::{
        folders::failed,
        paths::{sent, text},
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath},
    },
    step::Step,
};

macro_rules! backups {
    ($name:literal) => {
        concat!("hermes_cli.config_backups:", $name)
    };
}

const LOG: &str = backups!("logger");
const KEPT: usize = 5;

/// A smaller file is no loss.
const LARGE: u64 = 1024;

pub(super) const RULES: &[Rule] =
    &[
        flow!(
            backups!("backups_dir"),
            |call, config_path: AnyPath| async move {
                Ok::<_, HermesError>(sent(folder(&config_path.0)))
            }
        )
        .alone(),
        flow!(
            backups!("list_config_backups"),
            |call, config_path: AnyPath, reason: Option<String>| async move {
                let all = list(&config_path.0, reason.as_deref());
                Ok::<_, HermesError>(all.into_iter().map(sent).collect::<Vec<_>>())
            }
        )
        .alone(),
        flow!(
            backups!("backup_config"),
            |call, config_path: AnyPath, reason: String, keep: usize| async move {
                let near = Live::name(call, LOG);
                make_some(&near, &config_path.0, &reason, keep)
                    .await
                    .map(|copy| copy.map(sent))
            }
        )
        .alone(),
        flow!(
            backups!("_prune_backups"),
            |call, backups: Vec<HermesPath>, reason: String, keep: usize| {
                async move {
                    let backups: Vec<_> = backups.into_iter().map(|it| it.path).collect();
                    prune(&backups, &reason, keep).map_err(|(error, path)| failed(&error, &path))
                }
            }
        ),
        flow!(
            backups!("backup_before_shrink"),
            |call, config_path: AnyPath, existing: Value, proposed: Value| async move {
                let (old, new) = (
                    Dictionary::or_empty(Some(&existing)),
                    Dictionary::or_empty(Some(&proposed)),
                );
                let near = Live::name(call, LOG);
                before_loss(&near, &config_path.0, &old, &new)
                    .await
                    .map(|copy| copy.map(sent))
            }
        )
        .alone(),
        flow!(
            backups!("load_newest_good_backup"),
            |call, config_path: AnyPath| async move {
                newest_good(&Live::name(call, LOG), &config_path.0).await
            }
        )
        .alone(),
    ];

fn folder(config: &Path) -> PathBuf {
    config
        .parent()
        .unwrap_or(Path::new("."))
        .join("backups")
        .join("config")
}

fn name_of(config: &Path) -> String {
    config
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The copies, the newest first.
fn list(config: &Path, reason: Option<&str>) -> Vec<PathBuf> {
    let start = reason.map_or_else(
        || name_of(config) + ".",
        |reason| format!("{}.{reason}.", name_of(config)),
    );
    let Ok(rows) = fs::read_dir(folder(config)) else {
        return Vec::new();
    };
    let paths = rows.flatten().map(|row| row.path());
    let mut all: Vec<_> = paths
        .filter(|path| path.is_file() && name_of(path).starts_with(&start))
        .collect();
    all.sort_by_key(|path| std::cmp::Reverse(name_of(path)));
    all
}

/// Keeps a copy of the file. `None` when the newest copy is the same, or when there is nothing to copy.
pub(crate) async fn make(near: &Live<'_>, config: &Path, reason: &str) -> Step<Option<PathBuf>> {
    make_some(near, config, reason, KEPT).await
}

async fn make_some(
    near: &Live<'_>,
    config: &Path,
    reason: &str,
    keep: usize,
) -> Step<Option<PathBuf>> {
    if !backend::has_files(near).await? {
        return Ok(None);
    }
    let is_there = fs::metadata(config).is_ok_and(|facts| facts.is_file() && facts.len() > 0);
    if !is_there {
        return Ok(None);
    }
    match copy(near, config, reason, keep).await {
        Err(error) if backend::is_os(near, &error).await? => {
            let args = (
                "Could not back up %s (%s): %s",
                text(config),
                reason,
                error.text(),
            );
            near.other(LOG).call::<()>("warning", args).await?;
            Ok(None)
        }
        done => done,
    }
}

async fn copy(near: &Live<'_>, config: &Path, reason: &str, keep: usize) -> Step<Option<PathBuf>> {
    let root = folder(config);
    fs::create_dir_all(&root).map_err(|error| failed(&error, &root))?;
    sweep(near, config, &root).await?;
    for old in list(config, None) {
        if !old.is_symlink() {
            backend::drop_others(near, &old).await?;
        }
    }
    let known = list(config, Some(reason));
    let content = fs::read(config).map_err(|error| failed(&error, config))?;
    if let Some(newest) = known.first()
        && fs::read(newest).map_err(|error| failed(&error, newest))? == content
    {
        return Ok(None);
    }
    let now: String = near.function("time:strftime", ["%Y%m%d-%H%M%S"]).await?;
    let copy = root.join(format!("{}.{reason}.{now}", name_of(config)));
    if copy.is_symlink() || copy.exists() {
        return Ok(None);
    }
    let write = || {
        // It copies the rights too.
        fs::copy(config, &copy)?;
        let facts = fs::metadata(config)?;
        let times = fs::FileTimes::new()
            .set_accessed(facts.accessed()?)
            .set_modified(facts.modified()?);
        fs::File::options()
            .write(true)
            .open(&copy)?
            .set_times(times)
    };
    write().map_err(|error| failed(&error, &copy))?;
    close_file(near, &copy).await?;
    let all: Vec<_> = std::iter::once(copy.clone()).chain(known).collect();
    prune(&all, reason, keep).map_err(|(error, path)| failed(&error, &path))?;
    Ok(Some(copy))
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |facts| facts.len())
}

/// Deletes old copies. One much larger than the new ones stays, because the new ones can have lost most settings.
fn prune(copies: &[PathBuf], reason: &str, keep: usize) -> Result<(), (io::Error, PathBuf)> {
    let (new, old) = copies.split_at(keep.min(copies.len()));
    let spared = new
        .iter()
        .map(|path| size(path))
        .max()
        .filter(|_| reason == "good")
        .and_then(|largest| {
            let enough = LARGE.max(largest * 2);
            old.iter()
                .filter(|path| size(path) >= enough)
                .max_by_key(|path| (size(path), name_of(path)))
        });
    for path in old.iter().filter(|path| Some(*path) != spared) {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err((error, path.clone()));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Copies the file when the new settings lose much of it.
pub(crate) async fn before_loss(
    near: &Live<'_>,
    config: &Path,
    old: &Dictionary,
    new: &Dictionary,
) -> Step<Option<PathBuf>> {
    if old.0.is_empty() || size(config) < LARGE {
        return Ok(None);
    }
    let dropped: Vec<_> = old
        .0
        .iter()
        .map(|(key, _)| key)
        .filter(|key| new.get(key).is_none())
        .collect();
    let is_main = dropped.iter().any(|key| {
        ["model", "plugins", "delegation"]
            .iter()
            .any(|main| **key == *main)
    });
    if dropped.is_empty() || !is_main && dropped.len() * 2 < old.0.len() {
        return Ok(None);
    }
    make(near, config, "pre-shrink").await
}

/// The settings of the newest copy that Hermes could read.
pub(crate) async fn newest_good(near: &Live<'_>, config: &Path) -> Step<Option<Value>> {
    if !backend::has_files(near).await? {
        return Ok(None);
    }
    let Some(newest) = list(config, Some("good")).into_iter().next() else {
        return Ok(None);
    };
    match backend::read_file(near, &newest).await {
        Ok(value) => Ok(Dictionary::of(&value).map(|_| value)),
        Err(error) if error.is_cancel() => Err(error),
        Err(error) => {
            let args = (
                "Last-known-good backup %s is unreadable: %s",
                text(&newest),
                error.text(),
            );
            near.other(LOG).call::<()>("warning", args).await?;
            Ok(None)
        }
    }
}

/// Moves the copies of older versions of Hermes into the folder of the copies.
async fn sweep(near: &Live<'_>, config: &Path, root: &Path) -> Step<()> {
    let home = config.parent().unwrap_or(Path::new("."));
    let is_old = |name: &str| {
        let after = |start: &str| name.strip_prefix(start);
        after("config.yaml.bak.")
            .is_some_and(|rest| rest.starts_with(|it: char| it.is_ascii_digit()))
            || after("config.yaml.corrupt.").is_some_and(|rest| rest.ends_with(".bak"))
            || after("config.yaml.bak-pre-migrate-").is_some()
    };
    let Ok(rows) = fs::read_dir(home) else {
        return Ok(());
    };
    for old in rows.flatten().map(|row| row.path()) {
        if !is_old(&name_of(&old)) || !old.is_file() || old.is_symlink() {
            continue;
        }
        let new = root.join(name_of(&old));
        match fs::rename(&old, &new) {
            Ok(()) => close_file(near, &new).await?,
            Err(error) => {
                let args = json!([
                    "Could not move legacy backup %s: %s",
                    text(&old),
                    failed(&error, &old).text()
                ]);
                near.other(LOG).call::<()>("debug", args).await?;
            }
        }
    }
    Ok(())
}
