//! The Python that runs the worker of the package tool. It is `pm/runtime.py`.
//!
//! The worker has a small Python environment of its own, so it works when the environment of Hermes is broken. An
//! installation that a package brought has it in its files. In the other ones, the first use of the worker makes it.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::process::Command;

use crate::{
    Step,
    environments::{payload_root, python_in, stamp_of, state_dir, store_root},
    facts::Lockfile,
    index,
    installed::Look,
    locks::MovedLock,
    near::{Fields, failed, hermes_home, install_error, read_json, real, repo_root, sent, text},
    packages::package,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Items, Plain, Tuple},
    },
    target,
};

const MODULE: &str = "pm.runtime";
const NAME: &str = "pm-runtime";
const MARKER: &str = "pm-runtime.json";
/// The Python of Hermes. The name `sys` alone is the one of the gateway.
pub(crate) const PYTHON: &str = "site:sys";

macro_rules! named {
    ($name:literal) => {
        concat!("pm.runtime:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(named!("runtime_environment"), |call| async {
        let all = environment(&Live::name(call, MODULE)).await?;
        Ok::<_, HermesError>(Plain(all.into()))
    })
    .alone(),
    flow!(named!("is_runtime"), |call| async {
        is_runtime(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!(
        named!("_install_stamp"),
        |call, project: HermesPath| async {
            let near = Live::name(call, MODULE);
            Ok::<_, HermesError>(
                stamp(&near, &project.path)
                    .await?
                    .map(|stamp| Plain(stamp.into())),
            )
        }
    )
    .alone(),
    flow!(named!("_resident_runtime"), |call| async {
        let resident = resident(&Live::name(call, MODULE)).await?;
        Ok::<_, HermesError>(resident.map(|resident| Tuple {
            items: (sent(resident.python), sent(resident.packages)),
        }))
    })
    .alone(),
    inner!(
        named!("runtime_python"),
        |call, bootstrap: bool, cache: Option<HermesPath>| async {
            let near = Live::name(call, MODULE);
            python(&near, bootstrap, cache).await.map(sent)
        }
    )
    .alone(),
    inner!(
        named!("runtime_command"),
        |call,
         script: HermesPath,
         args: Items<String>,
         bootstrap: bool,
         cache: Option<HermesPath>| async {
            let near = Live::name(call, MODULE);
            command(&near, &script.path, args.0, bootstrap, cache).await
        }
    )
    .alone(),
];

/// The variables of the worker. Those that change the Python of its caller do not reach it.
pub(crate) async fn environment(near: &Live<'_>) -> Step<Fields> {
    let mut all = index::base(near).await?;
    let store = store_root(near, &repo_root(near).await?, true).await?;
    let home = text(&hermes_home(near).await?);
    all.insert("HERMES_HOME".into(), home.into());
    all.insert("HERMES_RUNTIME_DIR".into(), text(&store).into());
    Ok(all)
}

/// The Python of the worker that came with the installation.
struct Resident {
    python: PathBuf,
    packages: PathBuf,
}

fn broken(cause: &str) -> HermesError {
    install_error(NAME, cause, "reinstall this application")
}

/// The file that says how this Hermes was installed.
async fn stamp(near: &Live<'_>, project: &Path) -> Step<Option<Fields>> {
    let own = repo_root(near).await?;
    match read_json(&stamp_of(near, project, &own).await?) {
        Ok(Value::Object(stamp)) => Ok(Some(stamp)),
        Ok(_) => Ok(None),
        Err(error) if error.is("builtins:FileNotFoundError") => Ok(None),
        Err(error) => Err(broken("invalid package install stamp").because(&error)),
    }
}

async fn resident(near: &Live<'_>) -> Step<Option<Resident>> {
    let project = repo_root(near).await?;
    let parent = project.parent().unwrap_or(&project).to_owned();
    let mut payload = payload_root(&project).filter(|root| *root == parent);
    let stamp = match payload {
        Some(_) => None,
        None => stamp(near, &project).await?,
    };
    let word = |name: &str| stamp.as_ref()?.get(name).filter(|value| !value.is_null());
    // The files of a package can say what they are when its manifest is damaged.
    let is_packaged = word("payload").is_some_and(|payload| payload != "bootstrap");
    if is_packaged && parent.join("manifest.json").is_file() {
        payload = Some(parent);
    }
    let folder = match (&payload, word("distribution").and_then(Value::as_str)) {
        (Some(payload), _) => payload.join(NAME),
        (None, Some("nix" | "docker")) => {
            let folder = word("pmRuntime").and_then(Value::as_str).map(PathBuf::from);
            let folder = folder.filter(|folder| folder.is_absolute());
            folder.ok_or_else(|| broken("packaged PM runtime is missing"))?
        }
        _ => return Ok(None),
    };
    let marker = read_json(&folder.join(MARKER));
    let path = |name: &str| {
        let path = marker.as_ref().ok()?.get(name)?.as_str()?;
        Some(real(&folder.join(path)))
    };
    let (Some(python), Some(packages)) = (path("python"), path("sitePackages")) else {
        return Err(broken("packaged PM runtime is missing or invalid"));
    };
    let is_inside =
        payload.is_none_or(|payload| python.starts_with(payload) && packages.starts_with(&folder));
    if !python.is_file() || !packages.is_dir() || !is_inside {
        return Err(broken(
            "packaged PM paths are missing or escape the payload",
        ));
    }
    Ok(Some(Resident { python, packages }))
}

/// Whether the Python of Hermes is the one of the worker.
pub(crate) async fn is_runtime(near: &Live<'_>) -> Step<bool> {
    let own = near.other(PYTHON);
    let prefix: PathBuf = own.field("prefix").await?;
    if prefix.join(MARKER).is_file() {
        return Ok(true);
    }
    let Some(resident) = resident(near).await? else {
        return Ok(false);
    };
    let places: Vec<String> = own.field("path").await?;
    Ok(places.contains(&text(&resident.packages)))
}

/// The Python of the worker. With `may_make`, it is made when it is not there.
async fn python(near: &Live<'_>, may_make: bool, cache: Option<HermesPath>) -> Step<PathBuf> {
    if is_runtime(near).await? {
        return near.other(PYTHON).field("executable").await;
    }
    if let Some(resident) = resident(near).await? {
        return Ok(resident.python);
    }
    let project = repo_root(near).await?;
    let root = state_dir(near, &project).await?.join(NAME);
    let tools = toolchain(near).await?;
    if let Some((_, own)) = &tools
        && let Some(python) = made_before(near, &project, &root, own).await?
    {
        return Ok(python);
    }
    if !may_make {
        let cause = match tools {
            Some(_) => "not installed or outdated and lazy installs are disabled",
            None => "not installed and lazy installs are disabled",
        };
        let remedy = "run `hermes pm install` to prepare the independent PM runtime";
        return Err(install_error(NAME, cause, remedy));
    }
    let (uv, own) = match tools {
        Some(tools) => tools,
        None => first_tools(near, &store_root(near, &project, true).await?).await?,
    };
    // The worker is a program in Python, and so is the maker of its environment.
    let prepare = near.other("pm.runtime:prepare_runtime");
    let named = json!({"bootstrap": true, "cache": cache});
    let python: HermesPath = prepare
        .call_named("", (sent(uv), sent(own), sent(root)), named)
        .await?;
    Ok(python.path)
}

/// The programs `uv` and Python in the store of Hermes.
type Tools = (PathBuf, PathBuf);

async fn toolchain(near: &Live<'_>) -> Step<Option<Tools>> {
    let mut look = Look::new(near).await?;
    let mut programs = Vec::new();
    for name in ["uv", "python"] {
        let found = look.find(near, package(name)?, false).await?;
        let program = found.and_then(|found| found.program);
        programs.extend(program.filter(|program| program.is_file()));
    }
    let programs = <[PathBuf; 2]>::try_from(programs);
    Ok(programs.ok().map(|[uv, python]| (uv, python)))
}

/// The same for an installation that has no packages yet.
async fn first_tools(near: &Live<'_>, store: &Path) -> Step<Tools> {
    let lock = Lockfile::read(near).await?;
    if let Some(version) = lock.version("uv") {
        // The installer of Hermes unpacks `uv`, and only later the store gets its list.
        let target = target::current(near).await?;
        let uv = near
            .other("pm.registry:get_package")
            .part_of("", ["uv"])
            .await?;
        let folder: String = uv.call("store_entry", (version, &target)).await?;
        let program = package("uv")?.program(&store.join(folder), &target);
        if let Some(uv) = program.filter(|program| program.is_file()) {
            let python: PathBuf = near.other(PYTHON).field("executable").await?;
            return Ok((uv, python));
        }
    }
    let install = near.other("pm._uv:_toolchain");
    let named = json!({"explicit": true});
    let tools: Option<Tuple<(HermesPath, HermesPath)>> = install.call_named("", (), named).await?;
    let missing = || install_error(NAME, "pinned uv and Python are unavailable", "");
    let (uv, python) = tools.ok_or_else(missing)?.items;
    Ok((uv.path, python.path))
}

/// The environment of the worker that is there, when it has the right packages and works.
async fn made_before(
    near: &Live<'_>,
    project: &Path,
    root: &Path,
    own: &Path,
) -> Step<Option<PathBuf>> {
    let selected = root.join("selected.json");
    if !selected.is_file() {
        return Ok(None);
    }
    let old = root.join(".prepare.lock");
    let new = root.with_file_name("locks").join("prepare.lock");
    let lock = MovedLock::take(&old, &new).await;
    let _lock = lock.map_err(|error| failed(&error, &new))?;
    let fact = read_json(&selected)?;
    let folder = project.join("pm");
    let folder_of_python = own.parent().map_or_default(real);
    let name = own.file_name().unwrap_or_default();
    // Older versions wrote the path as somebody spelled it, so both are right.
    let sums = [folder_of_python.join(name), own.to_owned()]
        .iter()
        .map(|python| inputs(&folder, python))
        .collect::<Step<Vec<_>>>()?;
    let word = |name: &str| fact.get(name).and_then(Value::as_str);
    let (Some(known), Some(generation)) = (word("inputs"), word("generation")) else {
        return Ok(None);
    };
    let place = root.join(generation);
    let python = python_in(&place, false);
    if !sums.iter().any(|sum| sum == known) || !place.join(MARKER).is_file() {
        return Ok(None);
    }
    if !works(&python, &environment(near).await?).await {
        return Ok(None);
    }
    // Nobody may delete the environment while a worker can start in it.
    let hold = near.other("pm.runtime:_hold_for_children");
    hold.call::<()>("", [sent(place)]).await?;
    Ok(Some(python))
}

/// The check sum of all that an environment of the worker depends on.
fn inputs(project: &Path, python: &Path) -> Step<String> {
    let mut sum = Sha256::new();
    for name in ["pyproject.toml", "uv.lock"] {
        let path = project.join(name);
        sum.update(fs::read(&path).map_err(|error| failed(&error, &path))?);
        sum.update(b"\0");
    }
    sum.update(text(python));
    Ok(base16ct::lower::encode_string(&sum.finalize()))
}

/// Whether this Python has the packages of the worker.
async fn works(python: &Path, variables: &Fields) -> bool {
    let code = "import packaging, tomli_w, truststore; from ruamel.yaml import YAML";
    let mut check = Command::new(python);
    check
        .args(["-I", "-B", "-c", code])
        .env_clear()
        .envs(pairs(variables))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let done = tokio::time::timeout(Duration::from_secs(30), check.status()).await;
    matches!(done, Ok(Ok(status)) if status.success())
}

/// The variables in the form of the standard library.
pub(crate) fn pairs(variables: &Fields) -> impl Iterator<Item = (&str, &str)> {
    let pairs = variables.iter();
    pairs.filter_map(|(name, value)| Some((name.as_str(), value.as_str()?)))
}

/// The command that starts a script of the package tool.
pub(crate) async fn command(
    near: &Live<'_>,
    script: &Path,
    args: Vec<String>,
    may_make: bool,
    cache: Option<HermesPath>,
) -> Step<Vec<String>> {
    let words = |words: &[&str]| {
        words
            .iter()
            .map(|&word| word.to_owned())
            .collect::<Vec<_>>()
    };
    let mut command = match resident(near).await? {
        None => {
            let python = python(near, may_make, cache).await?;
            words(&[&text(&python), "-I", "-B", &text(script)])
        }
        // This Python knows no packages of its own, so the first line tells it where they are.
        Some(Resident { python, packages }) => {
            let start = "import runpy,sys; sys.path.insert(0,sys.argv.pop(1)); script=sys.argv.pop(1); \
                         sys.argv[0]=script; runpy.run_path(script,run_name='__main__')";
            let (python, packages) = (text(&python), text(&packages));
            words(&[
                &python,
                "-I",
                "-S",
                "-B",
                "-c",
                start,
                &packages,
                &text(script),
            ])
        }
    };
    command.extend(args);
    Ok(command)
}
