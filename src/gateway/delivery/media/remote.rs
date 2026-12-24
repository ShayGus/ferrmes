//! The files of an agent that works on another computer. Hermes gets a copy of such a file first, and then the copy can
//! go. The same places are closed there as here: no passwords, no keys and no old chats.

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use serde_json::{Value, json};

use super::{Result, logs::safe_path};
use crate::gateway::{
    delivery::{caught, values::is_true},
    pattern::Pattern,
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{HermesPath, members},
    },
};

const PROFILES: [&str; 2] = [".hermes", "profiles"];

static STRANGE_LETTER: Pattern = Pattern::new(r"[^\w.\-]", "");

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.media_fetch:_without_profile_dirs",
        &[],
        |_call, target: HermesPath| {
            let paths = without_profile(&target.path).into_iter();
            let paths = paths.map(|path| HermesPath { path });
            paths.collect::<Vec<_>>()
        }
    ),
    flow!(
        "gateway.media_fetch:remote_path_is_denied",
        &[],
        |call, path: String, remote_home: Option<Value>| async {
            let any = Live::argument(call, "path");
            is_closed(&any, &path, home_of(remote_home).as_deref()).await
        }
    ),
    flow!(
        "gateway.media_fetch:_is_denied",
        &[],
        |call, target: HermesPath, remote_home: Option<Value>| async {
            let places = Places::read(&Live::argument(call, "target")).await?;
            Ok(places.have(&target.path, home_of(remote_home).as_deref()))
        }
    ),
    flow!(
        "gateway.media_fetch:_active_remote_env",
        &[],
        |call| async {
            let any = Live::name(call, "builtins:str");
            let kind = ("TERMINAL_ENV", "local");
            let kind: String = any.function("gateway.platforms.base:_tenv", kind).await?;
            let kind = strip(&kind).to_lowercase();
            let remote = any.other("agent.prompt_builder:_REMOTE_TERMINAL_BACKENDS");
            let is_plugin = any.other("agent.prompt_builder:_plugin_backend_is_remote");
            if !remote.says("__contains__", [&kind]).await? && !is_plugin.says("", [&kind]).await? {
                return Ok(None);
            }
            let mut session = Value::Null;
            for name in ["HERMES_SESSION_ID", "HERMES_SESSION_KEY"] {
                if !is_true(&session) {
                    let setting = "gateway.session_context:get_session_env";
                    session = any.function(setting, [name]).await?;
                }
            }
            if !is_true(&session) {
                session = "default".into();
            }
            let find = any.other("terminal_backends.lifecycle:get_active_env");
            find.make("", [session]).await
        }
    ),
    flow!(
        "gateway.media_fetch:fetch_remote_media",
        &[],
        |call, path: Value| async {
            let any = Live::argument(call, "path");
            let is_strict = any.other("gateway.media_policy:media_delivery_strict");
            if is_strict.says("", ()).await? {
                return Ok(None);
            }
            let computer = "gateway.media_fetch:_active_remote_env";
            let Some(computer) = any.made_by(computer, ()).await? else {
                return Ok(None);
            };
            copy(&computer, &path).await
        }
    ),
];

/// The home on the other computer. It is not known for each kind of computer.
fn home_of(home: Option<Value>) -> Option<String> {
    let home = home?.as_str()?.to_owned();
    Some(home).filter(|home| !home.is_empty())
}

/// `posixpath.normpath`: the path without `.` and `..`, and without a look at the disk.
fn tidy(path: &str) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if clean.file_name().is_some_and(|name| name != "..") => {
                clean.pop();
            }
            Component::ParentDir if clean.has_root() => {}
            part => clean.push(part),
        }
    }
    if clean.as_os_str().is_empty() {
        clean.push(".");
    }
    clean
}

fn parts_of(path: &Path) -> Vec<&std::ffi::OsStr> {
    path.components().map(Component::as_os_str).collect()
}

/// The path without `profiles/<name>` after each home of Hermes. A named profile has the same secret files as the home.
fn without_profile(path: &Path) -> Vec<PathBuf> {
    let parts = parts_of(path);
    let found = parts.windows(3).enumerate();
    let found = found.filter(|(_, part)| part[..2] == PROFILES);
    let found = found.map(|(place, _)| parts[..=place].iter().chain(&parts[place + 3..]).collect());
    found.collect()
}

async fn is_closed(any: &Live<'_>, path: &str, home: Option<&str>) -> Result<bool> {
    let path = tidy(path);
    if !path.is_absolute() {
        return Ok(true);
    }
    let places = Places::read(any).await?;
    let mut paths = without_profile(&path);
    paths.push(path);
    Ok(paths.iter().any(|path| places.have(path, home)))
}

/// The places on the other computer that never go.
struct Places {
    closed: Vec<PathBuf>,
    in_home: Vec<PathBuf>,
}

impl Places {
    async fn read(any: &Live<'_>) -> Result<Self> {
        let list = async |name: &str| {
            let paths: Value = any.other(name).field("").await?;
            let paths = members(&paths).into_iter().flatten();
            let paths =
                paths.filter_map(|path| serde_json::from_value::<HermesPath>(path.clone()).ok());
            Result::Ok(paths.map(|path| path.path).collect::<Vec<_>>())
        };
        Ok(Self {
            closed: list("gateway.media_fetch:_DENIED_PREFIXES").await?,
            in_home: list("gateway.media_fetch:_DENIED_HOME_RELATIVE").await?,
        })
    }

    fn have(&self, path: &Path, home: Option<&str>) -> bool {
        let home = home.map(tidy);
        // `/root` is closed, but it can be the home there. Then only the secret places in it are closed.
        let mut closed = self
            .closed
            .iter()
            .filter(|place| Some(*place) != home.as_ref());
        if closed.any(|place| path.starts_with(place)) {
            return true;
        }
        if let Some(home) = home {
            let mut places = self.in_home.iter().map(|place| home.join(place));
            return places.any(|place| path.starts_with(place));
        }
        let parts = parts_of(path);
        self.in_home.iter().any(|place| {
            let place = parts_of(place);
            parts.windows(place.len()).any(|part| part == place)
        })
    }
}

/// Gets a copy of the file into the folder for documents.
async fn copy(computer: &Live<'_>, path: &Value) -> Result<Option<Value>> {
    let home: Option<Value> = computer.known_field("_remote_home").await?;
    let home = home_of(home);
    let clean = "gateway.platforms.base:_normalize_media_tag_path";
    let path = crate::gateway::python::str_of(path);
    let path: Option<String> = computer.function(clean, [path]).await?;
    let mut path = tidy(&path.unwrap_or_default());
    if let Ok(rest) = path.strip_prefix("~") {
        let Some(home) = &home else {
            return Ok(None);
        };
        path = tidy(&Path::new(home).join(rest).to_string_lossy());
    }
    let path = path.to_string_lossy();
    let denied = "gateway.media_fetch:remote_path_is_denied";
    if !path.starts_with('/') || computer.function(denied, (&path, &home)).await? {
        return Ok(None);
    }
    let place = match caught(fetch(computer, &path, home.as_deref()).await)? {
        Ok(Some(place)) => place,
        Ok(None) => return Ok(None),
        Err(error) if error.is("terminal_backends.environment:FileFetchError") => {
            let (path, error) = (safe_path(&path), error.text());
            tracing::warn!("Remote media fetch of {path} skipped: {error}");
            return Ok(None);
        }
        Err(_) => {
            let path = safe_path(&path);
            tracing::warn!("Remote media fetch of {path} failed");
            return Ok(None);
        }
    };
    let check = "gateway.platforms.base:validate_media_delivery_path";
    let checked: Value = computer.function(check, [&place]).await?;
    if !is_true(&checked) {
        let gone = fs::remove_file(&place);
        let is_gone = |error: &std::io::Error| error.kind() == std::io::ErrorKind::NotFound;
        return match gone {
            Err(error) if !is_gone(&error) => Err(HermesError::os(&error)),
            _ => Ok(None),
        };
    }
    let kind = computer
        .other("builtins:type")
        .part_of("", [computer])
        .await?;
    let kind: String = kind.field("__name__").await?;
    let path = safe_path(&path);
    tracing::info!("Fetched remote media {path} from the {kind} sandbox");
    Ok(Some(checked))
}

/// Brings the file here. `None` for a place that is closed: the path can be a link to it.
async fn fetch(computer: &Live<'_>, path: &str, home: Option<&str>) -> Result<Option<PathBuf>> {
    let real: Option<String> = computer.call("fetch_realpath", [path]).await?;
    let Some(real) = real else {
        return Ok(None);
    };
    let denied = "gateway.media_fetch:remote_path_is_denied";
    if computer.function(denied, (&real, home)).await? {
        return Ok(None);
    }
    let name = real.rsplit('/').next().unwrap_or_default();
    // The copy has another name, so that the check of the copy does not see a file with settings.
    let settings = "gateway.media_fetch:is_project_env_basename";
    if computer.function(settings, [name]).await? {
        return Ok(None);
    }
    let name = STRANGE_LETTER.replace(name, |_| "_".to_owned());
    let name = if name.is_empty() { "file" } else { &name };
    let folder = computer.other("gateway.platforms.base:DOCUMENT_CACHE_DIR");
    let HermesPath { path: folder } = folder.field("").await?;
    let mark = uuid::Uuid::new_v4().simple().to_string();
    let place = folder.join(format!("remote_{}_{name}", &mark[..12]));
    fs::create_dir_all(&folder).map_err(|error| HermesError::os(&error))?;
    let most: Value = computer
        .other("gateway.media_fetch:_FETCH_MAX_BYTES")
        .field("")
        .await?;
    let args = (
        &real,
        HermesPath {
            path: place.clone(),
        },
    );
    computer
        .run_named("fetch_file", args, json!({"max_bytes": most}))
        .await?;
    Ok(Some(place))
}
