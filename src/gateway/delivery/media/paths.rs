//! Which files of this computer may go to a chat.
//!
//! The agent writes the path of a file, and a message of another person can make it write a wrong one. So a file with
//! passwords, keys or old chats never goes. A public bot can allow only the folders that Hermes and the user name.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde_json::{Value, json};

use super::{Result, is_bad_path, logs::safe_path, tags::path_of, tidy, with_home};
use crate::gateway::{
    files::resolve,
    python::{number, pattern, strip},
    rules::{
        Call, Rule,
        live::Live,
        values::{AnyText, HermesPath, Truth, Tuple, members},
    },
};

const ROOT: &str = "gateway.platforms.base:_HERMES_ROOT";
const HOME: &str = "hermes_constants:get_hermes_home()";
const KANBAN: &str = "$env:HERMES_KANBAN_HOME";
const KANBAN_FILES: &str = "$env:HERMES_KANBAN_ATTACHMENTS_ROOT";
const CACHE_FOLDERS: &str = "gateway.platforms.base:_MEDIA_DELIVERY_CACHE_SUBDIRS";
const DOWNLOADS: &str = "gateway.platforms.base:CONNECTOR_DOWNLOADS_SUBDIR";
const SAFE: &str = ":MEDIA_DELIVERY_SAFE_ROOTS";
const DENIED: &str = ":_MEDIA_DELIVERY_DENIED_PREFIXES";
const DENIED_IN_HOME: &str = ":_MEDIA_DELIVERY_DENIED_HOME_SUBPATHS";
const SECRETS: &str = ":_ROOT_CREDENTIAL_PATHS";
const USER_HOME: &str = "$env:HOME";
const SECONDS: &str = ":_MEDIA_DELIVERY_TRUST_RECENT_DEFAULT_SECONDS";

type Paths = Vec<HermesPath>;

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.platforms.base:_sqlite_files",
        &[],
        |_call, name: String| {
            Tuple {
                items: with_side_files(&name),
            }
        }
    ),
    plain!(
        "gateway.platforms.base:_profile_cache_roots",
        &[ROOT, HOME, CACHE_FOLDERS, DOWNLOADS],
        |call| all(profile_caches(call)?)
    ),
    plain!("gateway.platforms.base:_profile_dirs", &[ROOT], |call| all(
        profiles(call)?
    )),
    plain!(
        "gateway.platforms.base:_credential_home_roots",
        &[ROOT, HOME],
        |call| all(homes(call)?)
    ),
    flow!(
        "gateway.platforms.base:_media_delivery_allowed_roots",
        &[
            SAFE,
            ROOT,
            HOME,
            CACHE_FOLDERS,
            DOWNLOADS,
            KANBAN,
            KANBAN_FILES
        ],
        |call| async {
            let any = Live::name(call, "gateway.platforms.base:MEDIA_DELIVERY_SAFE_ROOTS");
            let more: String = any
                .function("gateway.media_policy:media_delivery_allow_dirs", ())
                .await?;
            let safe: Value = call.need(SAFE).unwrap_or_default();
            let mut folders: Vec<PathBuf> = members(&safe)
                .into_iter()
                .flatten()
                .filter_map(path_in)
                .collect();
            folders.extend(profile_caches(call).unwrap_or_default());
            folders.extend(kanban_files(&any, call).await?);
            for folder in more.split([':', ',']) {
                let folder = with_home(&any, strip(folder).to_owned()).await?;
                if folder.starts_with('/') {
                    folders.push(tidy(Path::new(&folder)));
                }
            }
            Ok(all(folders))
        }
    ),
    flow!(
        "gateway.platforms.base:_media_delivery_recency_seconds",
        &[SECONDS],
        |call| async {
            let any = Live::name(call, "gateway.media_policy:media_delivery_trust_recent");
            if !any.says("", ()).await? {
                return Ok(json!(0.0));
            }
            let seconds = "gateway.media_policy:media_delivery_trust_recent_seconds";
            let seconds: String = any.function(seconds, ()).await?;
            let seconds = number(&strip(&seconds).into()).map(|seconds| seconds.max(0.0));
            let seconds = seconds.unwrap_or(call.need(SECONDS).unwrap_or(600.0));
            Ok(if seconds.is_finite() {
                json!(seconds)
            } else {
                json!({"$float": "inf"})
            })
        }
    ),
    flow!(
        "gateway.platforms.base:_media_delivery_denied_paths",
        &[
            DENIED,
            DENIED_IN_HOME,
            SECRETS,
            ROOT,
            HOME,
            USER_HOME,
            KANBAN
        ],
        |call| async { Ok(all(denied(call).await?)) }
    ),
    flow!(
        "gateway.platforms.base:_resolve_path",
        &[],
        |call, path: HermesPath, strict: bool, expand: bool| async {
            let any = Live::argument(call, "path");
            let path = real(&any, path.path, strict, expand).await?;
            Ok(path.map(|path| HermesPath { path }))
        }
    ),
    flow!(
        "gateway.platforms.base:_path_under_denied_prefix",
        &[],
        |call, resolved: HermesPath| async {
            is_denied(&Live::argument(call, "resolved"), &resolved.path).await
        }
    ),
    plain!(
        "gateway.platforms.base:_file_is_recently_produced",
        &[":time.time()"],
        |call, resolved: HermesPath, window_seconds: f64| {
            window_seconds > 0.0
                && changed_at(&resolved.path).is_some_and(|time| {
                    call.need::<f64>(":time.time()")
                        .is_some_and(|now| now - time <= window_seconds)
                })
        }
    ),
    plain!(
        "gateway.platforms.base:_path_is_within",
        &[],
        |_call, path: HermesPath, root: HermesPath| path.path.starts_with(root.path)
    ),
    flow!(
        "gateway.platforms.base:validate_media_delivery_path",
        &[],
        |call, path: Option<String>| async {
            let any = Live::argument(call, "path");
            allowed(&any, path_of(&path.unwrap_or_default())).await
        }
    ),
    flow!(
        "gateway.platforms.base:_validated_delivery_path",
        &[],
        |call, raw_path: AnyText, session_key: Value, label: String| async {
            let any = Live::argument(call, "session_key");
            let dropped = Live::optional(call, "dropped");
            checked(&any, &raw_path.0, &session_key, &label, dropped.as_ref()).await
        }
    ),
    flow!(
        "gateway.platforms.base:_existing_regular_file",
        &[],
        |call, raw: String| async { super::is_file(&Live::argument(call, "raw"), &raw).await }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.validate_media_delivery_path",
        &[],
        |call, path: Value, session_key: Value| async {
            validated(&Live::argument(call, "path"), &path, &session_key).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.filter_media_delivery_paths",
        &[],
        |call, session_key: Value| async {
            let any = Live::argument(call, "session_key");
            let dropped = Live::optional(call, "dropped");
            let mut files = Vec::new();
            for file in things(call, "media_files").await? {
                let AnyText(path) = file.value(0).await?;
                let label = "MEDIA directive path";
                let path = checked(&any, &path, &session_key, label, dropped.as_ref()).await?;
                if let Some(path) = path.filter(|path| !path.is_empty()) {
                    let Truth(is_voice) = file.value(1).await?;
                    files.push(Tuple {
                        items: (path, is_voice),
                    });
                }
            }
            Ok(files)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.filter_local_delivery_paths",
        &[],
        |call, session_key: Value| async {
            let any = Live::argument(call, "session_key");
            let mut files = Vec::new();
            for file in things(call, "file_paths").await? {
                let AnyText(path) = file.field("").await?;
                let path = checked(&any, &path, &session_key, "local file path", None).await?;
                files.extend(path.filter(|path| !path.is_empty()));
            }
            Ok(files)
        }
    ),
    // The files and the data of the boards with tasks. All profiles share them.
    flow!(
        "gateway.platforms.base_kanban_media:_kanban_root",
        &[ROOT, KANBAN],
        |call| async {
            let path = kanban(&Live::name(call, ROOT), call).await?;
            Ok(HermesPath { path })
        }
    ),
    flow!(
        "gateway.platforms.base_kanban_media:_kanban_board_dirs",
        &[ROOT, KANBAN],
        |call| async { Ok(all(boards(&Live::name(call, ROOT), call).await?)) }
    ),
    flow!(
        "gateway.platforms.base_kanban_media:_kanban_attachment_roots",
        &[ROOT, KANBAN, KANBAN_FILES],
        |call| async { Ok(all(kanban_files(&Live::name(call, ROOT), call).await?)) }
    ),
    flow!(
        "gateway.platforms.base_kanban_media:_kanban_board_db_paths",
        &[ROOT, KANBAN],
        |call| async { Ok(all(kanban_data(&Live::name(call, ROOT), call).await?)) }
    ),
];

fn all(paths: Vec<PathBuf>) -> Paths {
    let paths = paths.into_iter();
    paths.map(|path| HermesPath { path }).collect()
}

/// The things in an argument that can be `None`.
async fn things<'a>(call: &'a Call, name: &str) -> Result<Vec<Live<'a>>> {
    match Live::optional(call, name) {
        Some(things) if things.is_true().await? => things.items().await,
        _ => Ok(Vec::new()),
    }
}

fn path_in(value: &Value) -> Option<PathBuf> {
    let text = value.as_str().or_else(|| value.get("$path")?.as_str());
    Some(tidy(Path::new(text?)))
}

/// A database of `SQLite` and the files that it makes beside it.
fn with_side_files(name: &str) -> Vec<String> {
    ["", "-wal", "-shm", "-journal"]
        .iter()
        .map(|end| format!("{name}{end}"))
        .collect()
}

/// The folders in a folder, without an order. No folder gives nothing.
fn folders_in(path: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(path).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

fn root(call: &Call) -> Option<PathBuf> {
    call.need(ROOT).map(|HermesPath { path }| path)
}

fn home(call: &Call) -> Option<PathBuf> {
    call.need(HOME).map(|HermesPath { path }| path)
}

fn profiles(call: &Call) -> Option<Vec<PathBuf>> {
    root(call).map(|root| folders_in(&root.join("profiles")))
}

/// Each home of Hermes on this computer: the one of now, the shared one and the ones of the profiles.
fn homes(call: &Call) -> Option<Vec<PathBuf>> {
    let mut homes = vec![home(call)?, root(call)?];
    homes.extend(profiles(call)?);
    let mut seen = HashSet::new();
    homes.retain(|home| seen.insert(home.clone()));
    Some(homes)
}

/// The folders where each profile keeps files for the chats.
fn profile_caches(call: &Call) -> Option<Vec<PathBuf>> {
    let names: Tuple<Vec<String>> = call.need(CACHE_FOLDERS)?;
    let downloads: HermesPath = call.need(DOWNLOADS)?;
    let profiles = profiles(call)?;
    let in_cache = |profile: &PathBuf| {
        let cache = profile.join("cache");
        let paths = names.items.iter().map(|name| cache.join(name));
        paths.collect::<Vec<_>>()
    };
    let mut folders: Vec<PathBuf> = profiles.iter().flat_map(in_cache).collect();
    let mut homes = vec![home(call)?];
    homes.extend(profiles);
    folders.extend(homes.iter().map(|home| home.join(&downloads.path)));
    Some(folders)
}

/// `Path(path).expanduser()`.
async fn at_home(any: &Live<'_>, path: PathBuf) -> Result<PathBuf> {
    if !path.starts_with("~") && !path.to_string_lossy().starts_with('~') {
        return Ok(path);
    }
    let expand = "pathlib:Path.expanduser";
    let HermesPath { path } = any.function(expand, [HermesPath { path }]).await?;
    Ok(path)
}

async fn kanban(any: &Live<'_>, call: &Call) -> Result<PathBuf> {
    let own: Option<String> = call.need(KANBAN);
    let own = own.unwrap_or_default();
    let path = match strip(&own) {
        "" => root(call).unwrap_or_default(),
        own => tidy(Path::new(own)),
    };
    at_home(any, path).await
}

async fn boards(any: &Live<'_>, call: &Call) -> Result<Vec<PathBuf>> {
    let root = kanban(any, call).await?;
    Ok(folders_in(&root.join("kanban/boards")))
}

/// The folders with the files of tasks.
async fn kanban_files(any: &Live<'_>, call: &Call) -> Result<Vec<PathBuf>> {
    let own: Option<String> = call.need(KANBAN_FILES);
    let own = own.unwrap_or_default();
    let own = strip(&own);
    if !own.is_empty() {
        return Ok(vec![at_home(any, tidy(Path::new(own))).await?]);
    }
    let mut folders = vec![kanban(any, call).await?.join("kanban/attachments")];
    let is_name = pattern(r"^[a-z0-9][a-z0-9_-]{0,63}$");
    for board in boards(any, call).await? {
        let name = board.file_name().and_then(|name| name.to_str());
        if !board.is_symlink()
            && name.is_some_and(|name| is_name.is_match(name))
            && board.join("kanban.db").is_file()
        {
            folders.push(board.join("attachments"));
        }
    }
    Ok(folders)
}

/// The data of the boards. It has all tasks and comments, and it is next to the files that may go.
async fn kanban_data(any: &Live<'_>, call: &Call) -> Result<Vec<PathBuf>> {
    let files = with_side_files("kanban.db");
    let boards = boards(any, call).await?;
    let paths = boards
        .iter()
        .flat_map(|board| files.iter().map(|file| board.join(file)));
    Ok(paths.collect())
}

/// The files and folders that never go.
async fn denied(call: &Call) -> Result<Vec<PathBuf>> {
    let any = Live::name(call, "hermes_constants:get_real_home");
    let list = |name: &'static str| {
        let paths: Value = call.need(name).unwrap_or_default();
        let paths = members(&paths).cloned().unwrap_or_default();
        paths.iter().filter_map(path_in).collect::<Vec<_>>()
    };
    let real = match any.call::<Value>("", ()).await {
        Err(error) if is_bad_path(&error) => Value::Null,
        real => real?,
    };
    let user: Option<String> = call.need(USER_HOME);
    let mut people = vec![with_home(&any, "~".to_owned()).await?];
    people.extend(user);
    people.push(path_in(&real).map_or(String::new(), |path| path.to_string_lossy().into_owned()));
    let mut places: Vec<PathBuf> = Vec::new();
    let people = people.iter().filter(|home| !home.is_empty());
    let people = people.map(|home| tidy(Path::new(home)));
    let homes = homes(call).unwrap_or_default();
    // The programs of a profile can have a home of their own in the home of the profile.
    for home in people.chain(homes.iter().map(|home| home.join("home"))) {
        if !places.contains(&home) {
            places.push(home);
        }
    }
    let mut paths = list(DENIED);
    let in_home = list(DENIED_IN_HOME);
    paths.extend(
        places
            .iter()
            .flat_map(|home| in_home.iter().map(|name| home.join(name))),
    );
    let secrets = list(SECRETS);
    paths.extend(
        homes
            .iter()
            .flat_map(|home| secrets.iter().map(|name| home.join(name))),
    );
    paths.extend(kanban_data(&any, call).await?);
    Ok(paths)
}

/// The path without links. `None` for a path that cannot be right, and with `is_strict` for a file that is not there.
pub(super) async fn real(
    any: &Live<'_>,
    path: PathBuf,
    is_strict: bool,
    with_home: bool,
) -> Result<Option<PathBuf>> {
    let mut path = path;
    if with_home {
        path = match at_home(any, path).await {
            Err(error) if is_bad_path(&error) => return Ok(None),
            path => path?,
        };
    }
    if path.to_string_lossy().contains('\0') {
        return Ok(None);
    }
    if path.is_relative() {
        let here: String = match any.function("os:getcwd", ()).await {
            Err(error) if is_bad_path(&error) => return Ok(None),
            here => here?,
        };
        path = Path::new(&here).join(path);
    }
    let real = fs::canonicalize(&path).ok();
    Ok(real.or_else(|| (!is_strict).then(|| resolve(&path))))
}

fn changed_at(path: &Path) -> Option<f64> {
    let changed = fs::metadata(path).ok()?.modified().ok()?;
    Some(match changed.duration_since(UNIX_EPOCH) {
        Ok(time) => time.as_secs_f64(),
        Err(before) => -before.duration().as_secs_f64(),
    })
}

/// Whether a file is in a place that never goes. The home of the user of this gateway can be on that list, because it is
/// the home of another user for most gateways.
async fn is_denied(any: &Live<'_>, path: &Path) -> Result<bool> {
    let own = with_home(any, "~".to_owned()).await?;
    let own = real(any, PathBuf::from(own), false, false).await?;
    let denied = "gateway.platforms.base:_media_delivery_denied_paths";
    let denied: Paths = any.function(denied, ()).await?;
    // The disks of macOS and Windows do not see a difference between small and big letters.
    let check = "gateway.platforms.base:deny_path_under";
    let is_exact = !any.function::<bool>(check, ("/A", "/a")).await?;
    for place in denied {
        let Some(place) = real(any, place.path, false, true).await? else {
            continue;
        };
        let is_in = if is_exact {
            path.starts_with(&place)
        } else {
            let args = [path, &place].map(Path::to_string_lossy);
            any.function(check, args).await?
        };
        if is_in && Some(&place) != own.as_ref() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The full path of a file that may go to a chat.
async fn allowed(any: &Live<'_>, path: &str) -> Result<Option<String>> {
    let is_on = any.other("tools.context:host_feature_enabled");
    if !is_on.says("", ["media_delivery"]).await? || path.is_empty() {
        return Ok(None);
    }
    let path = match with_home(any, path.to_owned()).await {
        Err(error) if is_bad_path(&error) => return Ok(None),
        path => tidy(Path::new(&path?)),
    };
    if !path.is_absolute() {
        return Ok(None);
    }
    // An agent in a container of Docker gives a path that is right only there.
    let outside = any.other("gateway.platforms.base:_translate_docker_container_media_path");
    let about = json!({
        "session_key": any.given("session_key"),
        "terminal_task_id": any.given("terminal_task_id"),
    });
    let args = [HermesPath { path: path.clone() }];
    let outside: Option<HermesPath> = outside.call_named("", args, about).await?;
    let path = match outside {
        Some(HermesPath { path }) => Some(path),
        None => real(any, path, true, false).await?,
    };
    let Some(path) = path.filter(|path| path.is_file()) else {
        return Ok(None);
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let has_secrets = any.other("gateway.platforms.base:is_project_env_basename");
    if has_secrets.says("", [name]).await? {
        return Ok(None);
    }
    let text = path.to_string_lossy().into_owned();
    let roots = "gateway.platforms.base:_media_delivery_allowed_roots";
    for root in any.function::<Paths>(roots, ()).await? {
        let root = real(any, root.path, false, true).await?;
        if root.is_some_and(|root| path.starts_with(root)) {
            return Ok(Some(text));
        }
    }
    let is_strict = any.other("gateway.media_policy:media_delivery_strict");
    if !is_strict.says("", ()).await? {
        return Ok((!is_denied(any, &path).await?).then_some(text));
    }
    // A file that the agent made a moment ago may go too.
    let window = "gateway.platforms.base:_media_delivery_recency_seconds";
    let window: Value = any.function(window, ()).await?;
    if window.as_f64().is_some_and(|seconds| seconds <= 0.0) || is_denied(any, &path).await? {
        return Ok(None);
    }
    let is_new = any.other("gateway.platforms.base:_file_is_recently_produced");
    let is_new = is_new.says("", (HermesPath { path }, window)).await?;
    Ok(is_new.then_some(text))
}

async fn validated(any: &Live<'_>, path: &Value, session: &Value) -> Result<Option<String>> {
    let check = any.other("gateway.platforms.base:validate_media_delivery_path");
    let about = json!({"session_key": session});
    check.call_named("", [path], about).await
}

/// The same with a line in the log about a file that does not go. `dropped` gets the file and the reason, so that the
/// chat can hear about it.
async fn checked(
    any: &Live<'_>,
    path: &str,
    session: &Value,
    label: &str,
    dropped: Option<&Live<'_>>,
) -> Result<Option<String>> {
    let mut found = validated(any, &path.into(), session).await?;
    if found.as_ref().is_none_or(String::is_empty) {
        let fetch = "gateway.media_fetch:fetch_remote_media";
        found = any.function(fetch, [path]).await?;
    }
    if found.as_ref().is_some_and(|path| !path.is_empty()) {
        return Ok(found);
    }
    let reason = if super::is_file(any, path).await? {
        "denied by the delivery policy"
    } else {
        "not found on this host"
    };
    tracing::warn!("Skipping {label} ({reason}): {}", safe_path(path));
    if let Some(dropped) = dropped {
        let file = json!({"path": path, "reason": reason});
        dropped.run("append", [file]).await?;
    }
    Ok(found)
}
