//! The files of an agent that works in a container of Docker. There a file has another path than on this computer.

use std::{
    collections::HashMap,
    fs::OpenOptions,
    os::unix::fs::OpenOptionsExt as _,
    path::{Path, PathBuf},
};

use rustix::fs::{Access, access};
use serde_json::{Value, json};

use super::{Result, is_bad_path, logs::safe_path, paths::real, tidy, with_home};
use crate::{
    delivery::{caught, objects::in_thread, values::is_true},
    files::resolve,
    pattern::Pattern,
    python::strip,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Tuple},
    },
};

const VOLUMES: &str = "TERMINAL_DOCKER_VOLUMES";
const SHARED: &str = "TERMINAL_DOCKER_SHARED_CONTAINER_KEY";
const WORK: &str = "/workspace";

/// A folder of this computer and its path in the container.
type Place = Tuple<(HermesPath, HermesPath)>;

pub(super) const RULES: &[Rule] = &[
    // Tests replace these two in the module of the adapters.
    plain!(
        "gateway.platforms.docker_media_paths:_scope",
        &[],
        |_call| {
            let base = |name: &str| Object::name(&format!("gateway.platforms.base:{name}"));
            Tuple {
                items: (base("_tenv"), base("_docker_persistent_active")),
            }
        }
    ),
    flow!(
        "gateway.platforms.base:_tenv",
        &[],
        |call, name: String, default: String| async {
            setting(&Live::argument(call, "name"), &name, &default).await
        }
    ),
    flow!(
        "gateway.platforms.base:_docker_env_active",
        &[],
        |call| async { is_docker(&any(call)).await }
    ),
    flow!(
        "gateway.platforms.base:_docker_persistent_active",
        &[],
        |call| async { is_kept(&any(call)).await }
    ),
    flow!(
        "gateway.platforms.base:_parse_docker_volume_mounts",
        &[],
        |call| async { volumes(&any(call)).await }
    ),
    flow!(
        "gateway.platforms.base:_cache_dir_container_mounts",
        &[],
        |call| async { cache_folders(&any(call)).await }
    ),
    flow!(
        "gateway.platforms.base:_warn_unresolved_docker_media",
        &[],
        |call, candidate: HermesPath, session_key: String, reason: String, quiet: bool| async {
            if quiet {
                return Ok(());
            }
            not_found(&any(call), &candidate.path, &session_key, &reason).await
        }
    ),
    flow!(
        "gateway.platforms.base:_translate_docker_container_media_path",
        &[],
        |call, candidate: HermesPath, session_key: Option<String>, quiet: bool| async {
            let any = any(call);
            let chat = session_key.unwrap_or_default();
            let problem = match outside(&any, &candidate.path).await? {
                Ok(path) => return Ok(path.map(|path| HermesPath { path })),
                Err(problem) => problem,
            };
            if !quiet {
                not_found(&any, &candidate.path, &chat, problem).await?;
            }
            Ok(None)
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_cwd_mount_enabled",
        &[],
        |call| async { has_folder_of_user(&any(call)).await }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_docker_sandbox_dir_candidates",
        &[],
        |call, session_key: Option<String>, workspace_key: Option<String>| async {
            let (chat, key) = (
                session_key.unwrap_or_default(),
                workspace_key.unwrap_or_default(),
            );
            boxes(&any(call), &chat, &key).await
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_docker_persistent_sandbox_roots",
        &[],
        |call,
         session_key: Option<String>,
         leaf: String,
         workspace_key: Option<String>,
         own_only: bool| async {
            let (chat, key) = (
                session_key.unwrap_or_default(),
                workspace_key.unwrap_or_default(),
            );
            Ok(all(
                in_boxes(&any(call), &chat, &leaf, &key, own_only).await?
            ))
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_mounted_workspace_cwd",
        &[],
        |call, workspace_cwd: Option<String>| async {
            let folder = workspace_cwd.unwrap_or_default();
            Ok(all(folder_of_user(&any(call), &folder).await?))
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_session_mounted_workspace",
        &[],
        |call, workspace_key: String, workspace_cwd: Option<String>| async {
            let folder = workspace_cwd.unwrap_or_default();
            Ok(all(
                folder_of_chat(&any(call), &workspace_key, &folder).await?
            ))
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_shared_cwd_mount_guess",
        &[],
        |call, workspace_key: Option<String>| async {
            let key = workspace_key.unwrap_or_default();
            Ok(all(folder_of_shared(&any(call), &key).await?))
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_workspace_volume_taken",
        &[],
        |call| async { is_taken(&any(call)).await }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_task_workspace_roots",
        &[],
        |call, task_id: Value| async { Ok(all(folder_of_task(&any(call), &task_id).await?)) }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_default_docker_workspace_host_roots",
        &[],
        |call,
         session_key: Option<String>,
         workspace_key: Option<String>,
         workspace_cwd: Option<String>,
         terminal_task_id: Option<String>| async {
            let about = About {
                chat: session_key.unwrap_or_default(),
                key: workspace_key.unwrap_or_default(),
                folder: workspace_cwd.unwrap_or_default(),
                task: terminal_task_id,
            };
            Ok(all(about.work_folders(&any(call)).await?))
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:docker_media_mounts",
        &[],
        |call,
         candidate: HermesPath,
         session_key: Option<String>,
         workspace_key: Option<String>,
         workspace_cwd: Option<String>,
         terminal_task_id: Option<String>| async {
            let about = About {
                chat: session_key.unwrap_or_default(),
                key: workspace_key.unwrap_or_default(),
                folder: workspace_cwd.unwrap_or_default(),
                task: terminal_task_id,
            };
            about.places(&any(call), &candidate.path).await
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:stage_docker_media",
        &[],
        |call, media_files: Vec<Tuple<(String, Value)>>, local_files: Vec<String>| async {
            let copies = match Live::optional(call, "cleanup") {
                Some(cleanup) if !media_files.is_empty() || !local_files.is_empty() => {
                    let names = media_files.iter().map(|Tuple { items: (path, _) }| path);
                    let names = names.chain(&local_files).cloned().collect();
                    Copies::make(call, &cleanup, names).await?
                }
                _ => Copies::default(),
            };
            let tagged: Vec<_> = media_files
                .into_iter()
                .filter(|file| !copies.changed.contains(&file.items.0))
                .map(
                    |Tuple {
                         items: (path, is_voice),
                     }| Tuple {
                        items: (copies.of(path), is_voice),
                    },
                )
                .collect();
            let plain: Vec<_> = local_files
                .into_iter()
                .filter(|path| !copies.changed.contains(path))
                .map(|path| copies.of(path))
                .collect();
            Ok(Tuple {
                items: (tagged, plain),
            })
        }
    ),
    flow!(
        "gateway.platforms.docker_media_paths:_stage_file",
        &[],
        |call| async {
            let path = Live::argument(call, "path");
            let program = path.other("terminal_backends.docker:find_docker");
            let open = path.other("terminal_backends.docker_ownership:open_sandbox_media");
            let Some(from) = open.make("", (&path, program)).await? else {
                return Ok(false);
            };
            let copy = path.other("shutil:copyfileobj");
            let to = path.given("dest");
            let work = async {
                let to = to.open("open", ["r+b"], json!({})).await?;
                let done = copy.run("", (&from, to.object()?)).await;
                to.leave(done).await
            };
            from.hold("", work).await?;
            Ok(true)
        }
    ),
];

fn any(call: &Call) -> Live<'_> {
    Live::name(call, "terminal_backends.terminal_scope:terminal_env")
}

fn all(paths: Vec<PathBuf>) -> Vec<HermesPath> {
    let paths = paths.into_iter();
    paths.map(|path| HermesPath { path }).collect()
}

/// A setting of the terminal. Each profile has its own ones, so the environment alone can be wrong.
async fn setting(any: &Live<'_>, name: &str, default: &str) -> Result<String> {
    any.function(
        "terminal_backends.terminal_scope:terminal_env",
        (name, default),
    )
    .await
}

/// A setting without spaces around it. Without a value it is empty.
async fn word(any: &Live<'_>, name: &str) -> Result<String> {
    Ok(strip(&setting(any, name, "").await?).to_owned())
}

async fn is_docker(any: &Live<'_>) -> Result<bool> {
    Ok(word(any, "TERMINAL_ENV").await?.to_lowercase() == "docker")
}

/// Whether the containers stay after the work, and with them their folders on this computer.
async fn is_kept(any: &Live<'_>) -> Result<bool> {
    if !is_docker(any).await? {
        return Ok(false);
    }
    let kept = setting(any, "TERMINAL_CONTAINER_PERSISTENT", "true").await?;
    Ok(["1", "true", "yes", "on"].contains(&strip(&kept).to_lowercase().as_str()))
}

/// The folders that the user gives to the containers, as `/path/here:/path/there`.
async fn volumes(any: &Live<'_>) -> Result<Vec<Place>> {
    static DISK: Pattern = Pattern::new(r"[A-Za-z]:[/\\]", "");
    let list = word(any, VOLUMES).await?;
    let mut places = Vec::new();
    let Ok(Value::Array(entries)) = serde_json::from_str(&list) else {
        return Ok(places);
    };
    for entry in entries.iter().filter_map(Value::as_str).map(strip) {
        // Windows has a colon after the letter of a disk.
        let from = if DISK.fits_at(entry, 0).is_some() {
            2
        } else {
            0
        };
        let Some(colon) = entry[from..].find(":/").map(|place| place + from) else {
            continue;
        };
        let inside = entry[colon + 1..].split(':').next().unwrap_or_default();
        let here = with_home(any, entry[..colon].to_owned()).await?;
        // A volume with only a name has no folder here.
        if colon == 0 || !(here.starts_with('/') || here.get(1..2) == Some(":")) {
            continue;
        }
        let path = tidy(Path::new(&here));
        let resolve = "gateway.platforms.base:_resolve_path";
        let here: Option<HermesPath> = any.function(resolve, [HermesPath { path }]).await?;
        if let Some(here) = here {
            let path = tidy(Path::new(inside));
            places.push(Tuple {
                items: (here, HermesPath { path }),
            });
        }
    }
    Ok(places)
}

/// The folders for files of the chats. Each container has them.
async fn cache_folders(any: &Live<'_>) -> Result<Vec<Place>> {
    if !is_docker(any).await? {
        return Ok(Vec::new());
    }
    let folders = "terminal_backends.credential_files:get_cache_directory_mounts";
    let folders = any
        .function::<Vec<HashMap<String, Value>>>(folders, ())
        .await;
    let folders = caught(folders)?.unwrap_or_default();
    let place = |folder: &HashMap<String, Value>| {
        let path = |name| {
            let path = folder.get(name)?;
            let path = path.as_str().or_else(|| path.get("$path")?.as_str());
            let path = tidy(Path::new(path?));
            Some(HermesPath { path })
        };
        Some(Tuple {
            items: (path("host_path")?, path("container_path")?),
        })
    };
    let places: Option<Vec<_>> = folders.iter().map(place).collect();
    Ok(places.unwrap_or_default())
}

/// Says in the log why a file of a container was not found.
async fn not_found(any: &Live<'_>, path: &Path, chat: &str, reason: &str) -> Result<()> {
    if is_docker(any).await? {
        let path = safe_path(&path.to_string_lossy());
        let chat = if chat.is_empty() {
            String::new()
        } else {
            format!(", session_key={chat}")
        };
        tracing::warn!(
            "Docker MEDIA path {path} did not resolve to a host sandbox file ({reason}{chat}); the producing \
             container's sandbox directory may not exist yet or was pruned"
        );
    }
    Ok(())
}

/// The path on this computer for a path in a container. The inner error says why there is none.
async fn outside(
    any: &Live<'_>,
    path: &Path,
) -> Result<std::result::Result<Option<PathBuf>, &'static str>> {
    if !path.is_absolute() {
        return Ok(Ok(None));
    }
    let args = [
        "candidate",
        "session_key",
        "workspace_key",
        "workspace_cwd",
        "terminal_task_id",
    ];
    let places = "gateway.platforms.docker_media_paths:docker_media_mounts";
    let places: Vec<Place> = any
        .function(places, args.map(|name| any.given(name)))
        .await?;
    if places.is_empty() {
        return Ok(Err("no sandbox mounts resolved"));
    }
    let text = path.to_string_lossy();
    let mut fitting = Vec::new();
    for Tuple {
        items: (here, inside),
    } in places
    {
        let inside = inside.path.to_string_lossy().into_owned();
        let start = match inside.trim_end_matches('/') {
            "" => "/",
            start => start,
        };
        if text == start || text.starts_with(&format!("{start}/")) {
            fitting.push((start.to_owned(), here.path));
        }
    }
    if fitting.is_empty() {
        return Ok(Err("no mounted prefix matches"));
    }
    // The longest path is the nearest folder.
    fitting.sort_by_key(|(start, _)| std::cmp::Reverse(start.chars().count()));
    for (start, here) in fitting {
        let rest = path.strip_prefix(&start).unwrap_or(path);
        let path = tidy(&here.join(rest));
        // A link can go out of the folder, and then it is not a file of this container.
        if let Some(found) = real(any, path, true, false).await?
            && found.starts_with(&here)
        {
            return Ok(Ok(Some(found)));
        }
    }
    Ok(Err("host file missing from sandbox"))
}

/// Whether the containers get the folder where the user works.
async fn has_folder_of_user(any: &Live<'_>) -> Result<bool> {
    let read = "terminal_backends.config:_tenv_bool";
    any.function(read, ("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE", "false"))
        .await
}

fn is_key(key: &str) -> bool {
    let is_digit = |letter: u8| matches!(letter, b'0'..=b'9' | b'a'..=b'f');
    key.len() == 16 && key.bytes().all(is_digit)
}

async fn folder_name(any: &Live<'_>, name: String) -> Result<String> {
    let safe = "terminal_backends.path_utils:sanitize_task_id_for_path";
    any.function(safe, [name]).await
}

/// The names of the folders that a container can have here, the best one first.
async fn boxes(any: &Live<'_>, chat: &str, key: &str) -> Result<Vec<String>> {
    let base = async {
        let name = "terminal_backends.config:home_profile_name";
        let name: Value = any.function(name, ()).await?;
        let key = "terminal_backends.config:profile_container_key";
        any.function::<String>(key, [name]).await
    };
    let Ok(base) = caught(base.await)? else {
        return Ok(vec!["default".to_owned()]);
    };
    let mut names = Vec::new();
    let shared = word(any, SHARED).await?;
    if !shared.is_empty() {
        names.push(folder_name(any, format!("shared:{shared}")).await?);
    } else if is_key(key) && has_folder_of_user(any).await? {
        names.push(folder_name(any, format!("{base}:ws:{key}")).await?);
    }
    if base != "default" {
        names.push(folder_name(any, base).await?);
    }
    names.push("default".to_owned());
    if !chat.is_empty() {
        names.push(folder_name(any, format!("session:{chat}")).await?);
    }
    Ok(names)
}

/// The folders `leaf` of the containers that are there.
async fn in_boxes(
    any: &Live<'_>,
    chat: &str,
    leaf: &str,
    key: &str,
    only_own: bool,
) -> Result<Vec<PathBuf>> {
    if !is_kept(any).await? {
        return Ok(Vec::new());
    }
    let work = async {
        let folder = "terminal_backends.environment:get_sandbox_dir";
        let folder: HermesPath = any.function(folder, ()).await?;
        let mut names = boxes(any, chat, key).await?;
        if only_own {
            names.truncate(1);
        }
        let folders = names.iter().map(|name| {
            let folder = folder.path.join("docker").join(name).join(leaf);
            resolve(&folder)
        });
        Ok(folders.filter(|folder| folder.is_dir()).collect())
    };
    Ok(caught(work.await)?.unwrap_or_default())
}

/// The folder where the user works, if the terminal gives it to the container. It does not give a home.
async fn folder_of_user(any: &Live<'_>, folder: &str) -> Result<Vec<PathBuf>> {
    let mut folder = folder.to_owned();
    if folder.is_empty() {
        folder = setting(any, "TERMINAL_CWD", "").await?;
    }
    if folder.is_empty() {
        folder = any.function("os:getcwd", ()).await?;
    }
    let full = async {
        let folder = with_home(any, folder).await?;
        any.function::<String>("os.path:abspath", [folder]).await
    };
    let full = match full.await {
        Err(error) if is_bad_path(&error) => return Ok(Vec::new()),
        full => full?,
    };
    let Some(path) = real(any, PathBuf::from(&full), false, false).await? else {
        return Ok(Vec::new());
    };
    let refuse = any.other("terminal_backends.docker_mount_guard:host_cwd_mount_refusal");
    if !path.is_dir() || refuse.says("", [full]).await? {
        return Ok(Vec::new());
    }
    Ok(vec![path])
}

/// The folder where the work of one chat is. `key` is made from its path, so another folder does not fit.
async fn folder_of_chat(any: &Live<'_>, key: &str, folder: &str) -> Result<Vec<PathBuf>> {
    let folder = strip(folder);
    if folder.is_empty()
        || folder.contains('\0')
        || !with_home(any, folder.to_owned()).await?.starts_with('/')
    {
        return Ok(Vec::new());
    }
    let own: Option<String> = any
        .function("tools.terminal_tool:workspace_key_for", [folder])
        .await?;
    if own.as_deref() != Some(key) {
        return Ok(Vec::new());
    }
    folder_of_user(any, folder).await
}

/// All chats can share one container. Nobody knows which folder it has, so this is only a guess.
async fn folder_of_shared(any: &Live<'_>, key: &str) -> Result<Vec<PathBuf>> {
    if !is_kept(any).await?
        || !is_key(key)
        || !has_folder_of_user(any).await?
        || word(any, SHARED).await?.is_empty()
    {
        return Ok(Vec::new());
    }
    folder_of_user(any, "").await
}

/// Whether a volume of the user is at `/workspace`.
async fn is_taken(any: &Live<'_>) -> Result<bool> {
    let mut list = setting(any, VOLUMES, "").await?;
    if list.is_empty() {
        "[]".clone_into(&mut list);
    }
    let Ok(list) = serde_json::from_str::<Value>(&list) else {
        return Ok(false);
    };
    let entries = list.as_array().into_iter().flatten();
    let entries: Vec<&str> = entries.filter_map(Value::as_str).collect();
    let check = "terminal_backends.docker:_container_mount_taken";
    any.function(check, (entries, WORK)).await
}

/// The folder of the terminal of this work.
async fn folder_of_task(any: &Live<'_>, task: &Value) -> Result<Vec<PathBuf>> {
    let start = "tools.terminal_tool:_resolve_config_cwd";
    let start: Tuple<(Value, Value)> = any.function(start, ("docker", true)).await?;
    let settings = json!({
        "env_type": "docker", "docker_mount_cwd_to_workspace": true, "host_cwd": start.items.1,
    });
    let source = "tools.terminal_tool:_resolve_task_host_cwd";
    let source: Option<String> = any.function(source, (settings, task)).await?;
    if let Some(source) = source.filter(|source| !source.is_empty()) {
        let folders = folder_of_user(any, &source).await?;
        if !folders.is_empty() {
            return Ok(folders);
        }
    }
    let name = "tools.terminal_tool:_resolve_container_task_id";
    let name = folder_name(any, any.function(name, [task]).await?).await?;
    let folder = "terminal_backends.environment:get_sandbox_dir";
    let folder: HermesPath = match any.function(folder, ()).await {
        Err(error) if error.has("errno") => return Ok(Vec::new()),
        folder => folder?,
    };
    let folder = folder.path.join("docker").join(name).join("workspace");
    let folder = real(any, folder, false, false).await?;
    Ok(folder.into_iter().filter(|path| path.is_dir()).collect())
}

/// What the caller knows about the container.
struct About {
    chat: String,
    /// A number that is made from the folder where the work of the chat is.
    key: String,
    folder: String,
    task: Option<String>,
}

impl About {
    /// The folders here that can be `/workspace` in the container.
    async fn work_folders(&self, any: &Live<'_>) -> Result<Vec<PathBuf>> {
        let mut folders = Vec::new();
        if !is_kept(any).await? || is_taken(any).await? {
            return Ok(folders);
        }
        if has_folder_of_user(any).await? {
            if !is_key(&self.key) {
                let now = "gateway.platforms.docker_media_paths:bound_terminal_task";
                let now: Option<String> = any.function(now, ()).await?;
                if let Some(now) = now.filter(|now| !now.is_empty()) {
                    if self.task.as_ref().is_some_and(|task| *task != now) {
                        return Ok(folders);
                    }
                    return folder_of_task(any, &now.into()).await;
                }
                let folder = folder_of_user(any, "").await?;
                if !folder.is_empty() {
                    return Ok(folder);
                }
                return in_boxes(any, "", "workspace", "", true).await;
            }
            folders = if word(any, SHARED).await?.is_empty() {
                folder_of_chat(any, &self.key, &self.folder).await?
            } else {
                folder_of_shared(any, &self.key).await?
            };
        }
        for folder in in_boxes(any, &self.chat, "workspace", &self.key, false).await? {
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        Ok(folders)
    }

    /// All folders of the container, in the order of the search.
    async fn places(&self, any: &Live<'_>, path: &Path) -> Result<Vec<Place>> {
        // A program that is no gateway can have the settings of the terminal only in its config file.
        let settings = any.other("tools.terminal_tool:_ensure_terminal_env_bridged");
        caught(settings.run("", ()).await)?.ok();
        let mut places = volumes(any).await?;
        places.extend(cache_folders(any).await?);
        let inside: Vec<PathBuf> = places
            .iter()
            .map(|place| place.items.1.path.clone())
            .collect();
        let has = |path: &str| inside.iter().any(|inside| inside == Path::new(path));
        let mut add = |folders: Vec<PathBuf>, inside: &str| {
            let inside = HermesPath {
                path: PathBuf::from(inside),
            };
            places.extend(folders.into_iter().map(|path| Tuple {
                items: (HermesPath { path }, inside.clone()),
            }));
        };
        if !has(WORK) {
            add(self.work_folders(any).await?, WORK);
        }
        // The home of Hermes in the container has its passwords.
        let is_secret = path.to_string_lossy().starts_with("/root/.hermes");
        if !has("/root") && !is_secret {
            let folders = in_boxes(any, &self.chat, "home", &self.key, false).await?;
            add(folders, "/root");
        }
        Ok(places)
    }
}

/// Copies of the files of a container. The container can change its files while the chat app reads them.
#[derive(Default)]
struct Copies {
    paths: HashMap<String, String>,
    /// The files that changed after the check. They do not go.
    changed: Vec<String>,
}

impl Copies {
    fn of(&self, path: String) -> String {
        self.paths.get(&path).cloned().unwrap_or(path)
    }

    async fn make(call: &Call, cleanup: &Live<'_>, names: Vec<String>) -> Result<Self> {
        let mut copies = Self::default();
        if !is_docker(cleanup).await? {
            return Ok(copies);
        }
        let system: String = cleanup.other("sys:platform").field("").await?;
        let mut done: Vec<String> = Vec::new();
        let mut order = Vec::new();
        for path in names {
            if done.contains(&path) {
                continue;
            }
            done.push(path.clone());
            let is_readable = access(&path, Access::READ_OK).is_ok();
            if system == "linux" {
                let in_place = "terminal_backends.docker_ownership:regular_file_in_place";
                if is_readable || !cleanup.function::<bool>(in_place, [&path]).await? {
                    copies.changed.push(path.clone());
                }
            } else if is_readable && !path.split('/').any(|part| part == "docker") {
                continue;
            }
            match copy(call, cleanup, &path).await {
                Ok(Some(new)) => {
                    copies.changed.retain(|changed| *changed != path);
                    order.push(new.clone());
                    copies.paths.insert(path, new);
                }
                Ok(None) => {}
                Err(error) if error.has("errno") || error.class_name() == "TimeoutExpired" => {
                    let error = error.text();
                    tracing::debug!("Docker MEDIA staging failed: {error}");
                }
                Err(error) => return Err(error),
            }
        }
        if !copies.changed.is_empty() {
            let count = copies.changed.len();
            tracing::warn!("Skipping {count} attachment(s) that changed after validation");
        }
        if !order.is_empty() {
            // The adapter knows from this list that these files may go.
            let known = "gateway.platforms.base:BasePlatformAdapter.staged_media_paths";
            let known = cleanup.other(known);
            let old = known.part_of("get", ()).await?;
            let more = old.part_of("union", [order]).await?;
            let old = known.part_of("set", [more]).await?;
            let reset = known.part("reset").await?;
            cleanup.run("callback", (reset, old)).await?;
        }
        Ok(copies)
    }
}

/// Copies one file to a folder that goes away with `cleanup`.
async fn copy(call: &Call, cleanup: &Live<'_>, path: &str) -> Result<Option<String>> {
    let folder = cleanup.other("tempfile:TemporaryDirectory");
    let folder = folder.part_of_named("", (), json!({"prefix": "hermes-attachment-"}));
    let folder: String = cleanup.call("enter_context", [folder.await?]).await?;
    let name = Path::new(path).file_name().unwrap_or_default();
    let to = resolve(&Path::new(&folder).join(name));
    let mut new = OpenOptions::new();
    let new = new.write(true).create_new(true).mode(0o600).open(&to);
    drop(new.map_err(|error| HermesError::os(&error))?);
    let text = to.to_string_lossy().into_owned();
    let work = "gateway.platforms.docker_media_paths:_stage_file";
    let is_done: Value = in_thread(call, work, json!([path, HermesPath { path: to }])).await?;
    Ok(is_true(&is_done).then_some(text))
}
