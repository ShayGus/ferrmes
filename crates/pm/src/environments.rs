//! Where the parts of an installed Hermes are: its Python environments, the state of the installation and the store
//! with programs. It is `pm/environments.py`.
//!
//! An installation is a folder with the code of Hermes. Its state is in the home of Hermes, under a key that comes
//! from the path of that folder. A payload is an installation that a package brought in one piece, with a
//! `manifest.json` that says where its parts are.

use std::{
    collections::BTreeSet,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    Step,
    near::{
        Fields, global, install_error, read_json, read_text, real, repo_root, runtime_error, sent,
        set_global, text, var, word,
    },
    python::{self, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, HermesPath, Set, Tuple},
    },
};

const MODULE: &str = "pm.environments";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.environments:", $name)
    };
}

/// A function of the folder of the installation that gives a path, or an error.
macro_rules! of_root {
    ($name:literal, $work:expr) => {
        flow!(named!($name), |call, project_root: AnyPath| async {
            let near = Live::name(call, MODULE);
            let found: Step<_> = ($work)(near, project_root.0).await;
            Ok(sent(found?))
        })
        .alone()
    };
    ($name:literal, optional $work:expr) => {
        flow!(named!($name), |call, project_root: AnyPath| async {
            let near = Live::name(call, MODULE);
            let found: Step<Option<PathBuf>> = ($work)(near, project_root.0).await;
            Ok(found?.map(sent))
        })
        .alone()
    };
}

pub(super) const RULES: &[Rule] = &[
    plain!(named!("install_key"), &[], |call, project_root: AnyPath| {
        install_key(&project_root.0)
    }),
    flow!(named!("dependency_home_root"), |call| async {
        dependency_home(&Live::name(call, MODULE)).await.map(sent)
    })
    .alone(),
    flow!(named!("installs_root"), |call| async {
        let home = dependency_home(&Live::name(call, MODULE)).await?;
        Ok(sent(home.join("installs")))
    })
    .alone(),
    flow!(named!("named_install_state_dir"), |call| async {
        named_state(&Live::name(call, MODULE))
            .await
            .map(|state| state.map(sent))
    })
    .alone(),
    of_root!("install_state_dir", async |near, root: PathBuf| {
        state_dir(&near, &root).await
    }),
    of_root!("own_install_state_dir", async |near, root: PathBuf| {
        own_state_dir(&near, &root).await
    }),
    of_root!("runtime_facts_path", async |near, root: PathBuf| {
        Ok(state_dir(&near, &root).await?.join("facts.json"))
    }),
    flow!(named!("refuse_dependency_change"), |call| async {
        refuse_change(&Live::name(call, MODULE)).await
    })
    .alone(),
    of_root!("owning_home_root", optional async |near, root: PathBuf| {
        owning_home(&near, &real(&root)).await
    }),
    plain!(
        named!("_payload_manifest"),
        &[],
        |call, root: HermesPath| {
            Payload::of(&root.path).map(|payload| Tuple {
                items: (
                    crate::rules::values::Plain(payload.manifest.into()),
                    sent(payload.root),
                ),
            })
        }
    ),
    plain!(
        named!("payload_root"),
        &[],
        |call, project_root: AnyPath| { payload_root(&project_root.0).map(sent) }
    ),
    of_root!("payload_venv", optional async |_, root: PathBuf| payload_venv(&root)),
    of_root!("payload_command_dir", optional async |_, root: PathBuf| {
        command_dir(&root)
    }),
    flow!(
        named!("cli_command_name"),
        |call, project_root: AnyPath| async { command_name(&project_root.0) }
    )
    .alone(),
    flow!(named!("own_cli_command_name"), |call| async {
        own_command_name(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!(named!("cli_launcher_names"), |call| async {
        let name = own_command_name(&Live::name(call, MODULE)).await?;
        let name = name.to_lowercase();
        let program = format!("{name}.exe");
        let names = ["hermes".into(), "hermes.exe".into(), name, program];
        Ok::<_, HermesError>(Set {
            items: BTreeSet::from(names).into_iter().collect(),
            is_frozen: true,
        })
    })
    .alone(),
    of_root!("base_venv", async |near, root: PathBuf| {
        base_venv(&near, &root).await
    }),
    flow!(
        named!("store_root"),
        |call, project_root: AnyPath, honor_runtime_override: bool| async {
            let near = Live::name(call, MODULE);
            store_root(&near, &project_root.0, honor_runtime_override)
                .await
                .map(sent)
        }
    )
    .alone(),
    of_root!("selected_venv", async |near, root: PathBuf| {
        selected_venv(&near, &root).await
    }),
    of_root!("committed_venv", optional async |near, root: PathBuf| {
        committed_venv(&near, &root).await
    }),
    of_root!("own_state_committed_venv", optional async |near, root: PathBuf| {
        match recorded_venv(&own_state_dir(&near, &root).await?)? {
            Some(venv) => Ok(Some(venv)),
            None => payload_venv(&root),
        }
    }),
    flow!(
        named!("committed_venv_under"),
        |call, project_root: AnyPath, home: AnyPath| async {
            let near = Live::name(call, MODULE);
            let home = default_root(&near, Some(text(&home.0))).await?;
            let state = home.join("installs").join(install_key(&project_root.0));
            let venv = match recorded_venv(&state)? {
                Some(venv) => Some(venv),
                None => payload_venv(&project_root.0)?,
            };
            Ok::<_, HermesError>(venv.map(sent))
        }
    )
    .alone(),
    plain!(
        named!("venv_bin_dir"),
        &[],
        |call, venv: AnyPath, windows: Option<bool>| {
            sent(bin_dir(&venv.0, windows == Some(true)))
        }
    ),
    plain!(
        named!("venv_python"),
        &[],
        |call, venv: AnyPath, windows: Option<bool>| {
            sent(python_in(&venv.0, windows == Some(true)))
        }
    ),
    of_root!("project_python", async |near, root: PathBuf| {
        Ok(python_in(&selected_venv(&near, &root).await?, false))
    }),
    flow!(
        named!("venv_python_version"),
        |call, venv: HermesPath| async {
            let version = python_version(&venv.path)?;
            Ok::<_, HermesError>(version.map(|items| Tuple { items }))
        }
    )
    .alone(),
    flow!(named!("site_packages"), |call, venv: HermesPath| async {
        site_packages(&Live::name(call, MODULE), &venv.path)
            .await
            .map(sent)
    })
    .alone(),
    flow!(
        named!("running_from_selected_environment"),
        |call, project_root: AnyPath| async {
            runs_from_selected(&Live::name(call, MODULE), &project_root.0).await
        }
    )
    .alone(),
    flow!(named!("remember_inherited_path"), |call| async {
        let near = Live::name(call, MODULE);
        if inherited_path(&near).await?.is_none() {
            let path = var(&near, "PATH").await?.unwrap_or_default();
            set_global(&near, MODULE, INHERITED_PATH, path).await?;
        }
        Ok::<_, HermesError>(())
    })
    .alone(),
    flow!(named!("inherited_path"), |call| async {
        let near = Live::name(call, MODULE);
        match inherited_path(&near).await? {
            Some(path) => Ok(path),
            None => Ok::<_, HermesError>(var(&near, "PATH").await?.unwrap_or_default()),
        }
    })
    .alone(),
];

const INHERITED_PATH: &str = "_inherited_path";

/// `PATH` before Hermes put its own folders in front.
async fn inherited_path(near: &Live<'_>) -> Step<Option<String>> {
    global(near, MODULE, INHERITED_PATH).await
}

/// The first letters of the check sum of this path.
pub(crate) fn install_key(root: &Path) -> String {
    let sum = Sha256::digest(text(&real(root)));
    let mut key = base16ct::lower::encode_string(&sum);
    key.truncate(16);
    key
}

/// The home of all profiles: the one of this process, or the one that `home` belongs to.
async fn default_root(near: &Live<'_>, home: Option<String>) -> Step<PathBuf> {
    let named = serde_json::json!({"home": home});
    let root = near.other("hermes_constants:get_default_hermes_root");
    let root: HermesPath = root.call_named("", (), named).await?;
    Ok(root.path)
}

/// The home that has the state of the installations.
pub(crate) async fn dependency_home(near: &Live<'_>) -> Step<PathBuf> {
    let name = "hermes_constants:get_hermes_home_override";
    let home: Option<AnyPath> = near.function(name, ()).await?;
    let home = home.map(|AnyPath(home)| text(&home));
    default_root(near, home.filter(|home| !home.is_empty())).await
}

/// The state folder that the program that started this one gave it. Such a process changes no environment.
async fn named_state(near: &Live<'_>) -> Step<Option<PathBuf>> {
    let folder = PathBuf::from(word(near, "HERMES_INSTALL_STATE_DIR").await?);
    Ok(folder.is_absolute().then_some(folder))
}

async fn own_state_dir(near: &Live<'_>, root: &Path) -> Step<PathBuf> {
    let home = dependency_home(near).await?;
    Ok(home.join("installs").join(install_key(root)))
}

/// The folder with the state of an installation.
pub(crate) async fn state_dir(near: &Live<'_>, root: &Path) -> Step<PathBuf> {
    match named_state(near).await? {
        Some(folder) => Ok(folder),
        None => own_state_dir(near, root).await,
    }
}

pub(crate) async fn refuse_change(near: &Live<'_>) -> Step<()> {
    if named_state(near).await?.is_none() {
        return Ok(());
    }
    Err(install_error(
        "venv",
        "this Hermes runs on the Python environment its launcher chose (HERMES_INSTALL_STATE_DIR \
         is set), and an environment built from here would never be used",
        "run the command from Hermes started outside that launcher",
    ))
}

/// The home that owns this installation, when the home of this process only borrows it.
async fn owning_home(near: &Live<'_>, root: &Path) -> Step<Option<PathBuf>> {
    let key = install_key(root);
    let usual = "hermes_constants:_get_platform_default_hermes_home";
    let usual: HermesPath = near.function(usual, ()).await?;
    let mut homes: Vec<PathBuf> = root.parent().map(Path::to_owned).into_iter().collect();
    if !homes.contains(&usual.path) {
        homes.push(usual.path);
    }
    homes.retain(|home| {
        let facts = home.join("installs").join(&key).join("facts.json");
        facts.is_file()
    });
    let Some(first) = homes.first() else {
        return Ok(None);
    };
    let owner = home_of_launcher(root, &homes).unwrap_or(first).to_owned();
    let is_own = real(&owner.join("installs").join(&key)) == real(&state_dir(near, root).await?);
    Ok((!is_own).then_some(owner))
}

/// The home with the Python that the script `hermes` of the installation starts.
fn home_of_launcher<'a>(root: &Path, homes: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let python = launcher_python(&root.join(".hermes/bin/hermes"))?;
    if !python.is_file() {
        return None;
    }
    homes.iter().find(|home| {
        let store = real(&home.join("tools"));
        let mut folders = python.ancestors().skip(1);
        folders.any(|folder| real(folder) == store)
    })
}

/// The Python that a script of the installer starts. Its line is `exec <python> -I -c ...`.
fn launcher_python(script: &Path) -> Option<PathBuf> {
    let script = read_text(script).ok()?;
    let line = script.lines().find_map(|line| line.strip_prefix("exec "))?;
    // The rest of the line opens a text with many lines, so only the first word is whole.
    let python = shlex::Shlex::new(line).next()?;
    (!python.is_empty()).then(|| python.into())
}

/// An installation that a package brought in one piece.
struct Payload {
    manifest: Fields,
    root: PathBuf,
}

impl Payload {
    /// `root` has no links. A `manifest.json` of another tool, or one with a wrong field, is no payload.
    fn of(root: &Path) -> Option<Self> {
        let beside = root.parent().unwrap_or(root).join("manifest.json");
        [beside, root.join("manifest.json")]
            .iter()
            .find_map(|file| {
                let Value::Object(manifest) = read_json(file).ok()? else {
                    return None;
                };
                let folder = file.parent()?;
                let repo = manifest.get("repo")?.as_str()?;
                let is_ours = is_well_formed(&manifest) && real(&folder.join(repo)) == root;
                is_ours.then(|| Self {
                    root: folder.to_owned(),
                    manifest,
                })
            })
    }

    fn word(&self, name: &str) -> Option<&str> {
        let word = self.manifest.get(name)?.as_str()?;
        (!word.is_empty()).then_some(word)
    }

    /// A path of the manifest. It must stay in the folder of the payload.
    fn path(&self, inside: &str, what: &str) -> Step<PathBuf> {
        let path = real(&self.root.join(inside));
        if path.starts_with(&self.root) {
            Ok(path)
        } else {
            Err(runtime_error(format!("payload {what} escapes its root")))
        }
    }

    /// The script `hermes` of the payload.
    fn command(&self) -> Step<Option<PathBuf>> {
        let runtime = self.manifest.get("runtime");
        let command = runtime.and_then(|runtime| runtime["commands"]["hermes"].as_str());
        let command = command.filter(|command| !command.is_empty());
        command
            .map(|command| self.path(command, "launcher"))
            .transpose()
    }
}

fn is_well_formed(manifest: &Fields) -> bool {
    let is_text = |value: Option<&Value>| value.is_none_or(Value::is_string);
    let commands = match manifest.get("runtime") {
        None => None,
        Some(Value::Object(runtime)) => runtime.get("commands"),
        Some(_) => return false,
    };
    let has_command = match commands {
        None => true,
        Some(Value::Object(commands)) => is_text(commands.get("hermes")),
        Some(_) => false,
    };
    has_command && is_text(manifest.get("venv")) && is_text(manifest.get("store"))
}

pub(crate) fn payload_root(root: &Path) -> Option<PathBuf> {
    Payload::of(&real(root)).map(|payload| payload.root)
}

fn payload_venv(root: &Path) -> Step<Option<PathBuf>> {
    let Some(payload) = Payload::of(&real(root)) else {
        return Ok(None);
    };
    let venv = payload.word("venv");
    venv.map(|venv| payload.path(venv, "environment"))
        .transpose()
}

fn payload_command(root: &Path) -> Step<Option<PathBuf>> {
    match Payload::of(&real(root)) {
        Some(payload) => payload.command(),
        None => Ok(None),
    }
}

/// The folder with the scripts of a payload.
fn command_dir(root: &Path) -> Step<Option<PathBuf>> {
    let command = payload_command(root)?;
    Ok(command.and_then(|command| command.parent().map(Path::to_owned)))
}

/// The name of the command that starts this Hermes in a terminal.
fn command_name(root: &Path) -> Step<String> {
    let command = payload_command(root)?;
    let name = command.as_deref().and_then(Path::file_name);
    Ok(name.map_or_else(
        || "hermes".to_owned(),
        |name| {
            let name = name.to_string_lossy();
            name.strip_suffix(".exe").unwrap_or(&name).to_owned()
        },
    ))
}

/// The same for the Hermes that runs now. A path that cannot be right counts as none.
async fn own_command_name(near: &Live<'_>) -> Step<String> {
    let root = near.function::<String>("hermes_cli._startup_fast:project_root_str", ());
    let name = root.await.and_then(|root| command_name(Path::new(&root)));
    match name {
        Err(error) if error.is_cancel() => Err(error),
        name => Ok(name.unwrap_or_else(|_| "hermes".into())),
    }
}

/// The environment that an installation has before the package tool makes one.
async fn base_venv(near: &Live<'_>, root: &Path) -> Step<PathBuf> {
    if let Some(venv) = payload_venv(root)? {
        return Ok(venv);
    }
    let root = real(root);
    let in_project = "hermes_constants:project_venv_dir";
    let venv: Option<HermesPath> = near.function(in_project, [sent(root.clone())]).await?;
    Ok(venv.map_or_else(|| root.join("venv"), |venv| venv.path))
}

/// The folder with the programs that Hermes keeps.
pub(crate) async fn store_root(near: &Live<'_>, root: &Path, with_variable: bool) -> Step<PathBuf> {
    if with_variable {
        let folder = var(near, "HERMES_RUNTIME_DIR").await?;
        if let Some(folder) = folder.filter(|folder| !folder.is_empty()) {
            return Ok(real(Path::new(&folder)));
        }
    }
    let root = real(root);
    if let Some(payload) = Payload::of(&root)
        && let Some(store) = payload.word("store")
    {
        return payload.path(store, "store");
    }
    let own = repo_root(near).await?;
    for folder in root.ancestors() {
        let stamp = stamp_of(near, folder, &own).await?;
        if !stamp.is_file() {
            continue;
        }
        let named = match read_json(&stamp) {
            Ok(Value::Object(stamp)) => stamp.get("runtimeDir").cloned(),
            _ => None,
        };
        return match named {
            Some(Value::String(folder)) if !folder.is_empty() => Ok(real(Path::new(&folder))),
            Some(other) if python::is_true(&other) => Err(no_path(&other)),
            _ => unstamped_store(near, &root).await,
        };
    }
    Ok(default_root(near, None).await?.join("tools"))
}

/// The error of `Path(value)` for something that is not a text.
fn no_path(value: &Value) -> HermesError {
    let class = match value {
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        _ => "int",
    };
    let text = "argument should be a str or an os.PathLike object where __fspath__ returns a str";
    HermesError::new("builtins:TypeError", format!("{text}, not '{class}'"))
}

/// The store of an installation that names none: the one of the home that owns it.
async fn unstamped_store(near: &Live<'_>, root: &Path) -> Step<PathBuf> {
    let home = match owning_home(near, root).await? {
        Some(home) => home,
        None => default_root(near, None).await?,
    };
    Ok(home.join("tools"))
}

/// The file that says how this Hermes was installed. `own` is the folder of the Hermes that runs.
pub(crate) async fn stamp_of(near: &Live<'_>, root: &Path, own: &Path) -> Step<PathBuf> {
    let mut folder = root.to_owned();
    if real(root) == own {
        let install = var(near, "HERMES_INSTALL_ROOT").await?;
        let install = install.filter(|install| !install.is_empty());
        folder = install.map_or_else(|| own.to_owned(), PathBuf::from);
    }
    Ok(folder.join("install-stamp.json"))
}

/// The environment that the next process of Hermes starts with.
pub(crate) async fn selected_venv(near: &Live<'_>, root: &Path) -> Step<PathBuf> {
    match recorded(near, root).await? {
        Some(venv) => Ok(venv),
        None => base_venv(near, root).await,
    }
}

/// The environment that the package tool made for this installation, or the one of the payload.
async fn committed_venv(near: &Live<'_>, root: &Path) -> Step<Option<PathBuf>> {
    match recorded(near, root).await? {
        Some(venv) => Ok(Some(venv)),
        None => payload_venv(root),
    }
}

async fn recorded(near: &Live<'_>, root: &Path) -> Step<Option<PathBuf>> {
    if named_state(near).await?.is_some() {
        return Ok(None);
    }
    recorded_venv(&own_state_dir(near, root).await?)
}

/// The environment that `facts.json` of this state folder names. One that is not there any more is an error.
fn recorded_venv(state: &Path) -> Step<Option<PathBuf>> {
    let path = state.join("facts.json");
    if fs::metadata(&path).is_err_and(|error| error.kind() == ErrorKind::NotFound) {
        return Ok(None);
    }
    let facts = read_json(&path).map_err(|error| {
        let text = format!("cannot read dependency environment: {}", path.display());
        runtime_error(text).because(&error)
    })?;
    let invalid = || {
        let text = format!("invalid dependency environment record: {}", path.display());
        runtime_error(text)
    };
    let mut place = &facts;
    for name in ["packages", "venv"] {
        let fields = place.as_object().ok_or_else(invalid)?;
        let Some(next) = fields.get(name) else {
            return Ok(None);
        };
        place = next;
    }
    let venv = match place.as_object().ok_or_else(invalid)?.get("environment") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(venv)) => real(Path::new(venv)),
        Some(_) => return Err(runtime_error("invalid dependency environment path")),
    };
    if venv.starts_with(real(&state.join("environments"))) && venv.join("pyvenv.cfg").is_file() {
        return Ok(Some(venv));
    }
    Err(runtime_error(format!(
        "dependency environment is missing or outside this install: {}",
        venv.display()
    )))
}

fn bin_dir(venv: &Path, is_windows: bool) -> PathBuf {
    venv.join(if is_windows { "Scripts" } else { "bin" })
}

/// The Python in an environment. It does not have to be there.
pub(crate) fn python_in(venv: &Path, is_windows: bool) -> PathBuf {
    let folder = bin_dir(venv, is_windows);
    folder.join(if is_windows { "python.exe" } else { "python" })
}

/// The version of the Python in an environment, from its settings or from the names of its folders.
fn python_version(venv: &Path) -> Step<Option<(u32, u32)>> {
    match read_text(&venv.join("pyvenv.cfg")) {
        Ok(settings) => {
            let version = settings.lines().find_map(|line| {
                let (key, value) = line.split_once('=').unwrap_or((line, ""));
                ["version", "version_info"]
                    .contains(&strip(key))
                    .then(|| version_of(strip(value)))
                    .flatten()
            });
            if version.is_some() {
                return Ok(version);
            }
        }
        Err(error) if error.is("builtins:ValueError") => return Err(error),
        Err(_) => {}
    }
    let Ok(folders) = fs::read_dir(venv.join("lib")) else {
        return Ok(None);
    };
    let mut names: Vec<String> = folders
        .flatten()
        .filter_map(|folder| folder.file_name().into_string().ok())
        .filter(|name| name.starts_with("python3"))
        .collect();
    names.sort_unstable();
    Ok(names
        .iter()
        .find_map(|name| version_of(name.strip_prefix("python")?)))
}

/// The first two numbers of a version.
fn version_of(text: &str) -> Option<(u32, u32)> {
    let (major, rest) = text.split_once('.')?;
    let minor = rest.split('.').next()?;
    // `parse` takes a sign too, and `isdigit` does not.
    let number = |text: &str| {
        let is_number = text.bytes().all(|letter| letter.is_ascii_digit());
        is_number.then(|| text.parse().ok()).flatten()
    };
    Some((number(major)?, number(minor)?))
}

/// The folder with the Python packages of an environment.
pub(crate) async fn site_packages(near: &Live<'_>, venv: &Path) -> Step<PathBuf> {
    let (major, minor) = if let Some(version) = python_version(venv)? {
        version
    } else {
        let own = near.other("sys:version_info");
        (own.field("major").await?, own.field("minor").await?)
    };
    Ok(venv.join(format!("lib/python{major}.{minor}/site-packages")))
}

/// Whether this process has the packages of the selected environment. Only such a process may change the selection
/// when nobody asked for it.
pub(crate) async fn runs_from_selected(near: &Live<'_>, root: &Path) -> Step<bool> {
    let packages = match selected_venv(near, root).await {
        Ok(venv) => site_packages(near, &venv).await,
        Err(error) => Err(error),
    };
    let packages = match packages {
        Ok(packages) => real(&packages),
        Err(error) if error.is_cancel() => return Err(error),
        Err(_) => return Ok(false),
    };
    let places: Vec<String> = near.other("sys:path").field("").await?;
    Ok(places
        .iter()
        .any(|place| !place.is_empty() && real(Path::new(place)) == packages))
}
