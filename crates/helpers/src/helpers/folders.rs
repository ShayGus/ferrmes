//! The folders in the home of Hermes, who may read them, and the home that a program gets which Hermes starts. It is
//! the second half of `hermes_constants.py`.

use std::{
    collections::HashSet,
    env::temp_dir,
    fs::{self, DirBuilder, Permissions},
    io::{self, ErrorKind},
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, chown},
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};

use super::{
    env::{var, word},
    homes::{MODULE, active, bound, key as key_of, of_process},
    machine::{has_container, is_container},
    paths::{
        account_home, expand, expand_user, has_parent_part, path, sent, text, tidy,
        without_parent_parts,
    },
};
use crate::{
    files::is_deleted,
    python::{is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, HermesPath},
    },
    step::{Step, except},
};

macro_rules! home {
    ($name:literal) => {
        concat!("hermes_constants:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        home!("assert_named_profile_home_live"),
        |call, path: AnyPath| async {
            let home = living(&Live::name(call, MODULE), &tidy(&path.0)).await?;
            Ok::<_, HermesError>(home.map(sent))
        }
    )
    .alone(),
    flow!(
        home!("mkdir_under_hermes_home"),
        |call, path: AnyPath| async {
            let path = tidy(&path.0);
            make(&Live::name(call, MODULE), &path).await?;
            Ok::<_, HermesError>(sent(path))
        }
    )
    .alone(),
    flow!(
        "hermes_dir_acl:make_user_dir",
        |call, path: AnyPath, mode: u32, parents: bool, exist_ok: bool| async {
            let path = tidy(&path.0);
            make_one(&path, mode, parents, exist_ok).map_err(|error| failed(&error, &path))?;
            Ok(sent(path))
        }
    ),
    plain!("hermes_dir_acl:repair_user_dir", &[], || ()),
    plain!(
        "hermes_dir_acl:unusable_dir_remedy",
        &[],
        |call, windows: Option<bool>| {
            let path = str_of(&call.get::<Value>("path")?);
            let path = path_text(call.get("path")?).unwrap_or(path);
            if windows == Some(true) {
                format!("from an elevated prompt run: icacls \"{path}\" /reset /t")
            } else {
                format!("run: sudo chown -R \"$(id -un)\" \"{path}\"")
            }
        }
    ),
    flow!(
        home!("get_hermes_dir"),
        |call, new_subpath: String, old_name: String, home: Option<HermesPath>| async {
            let home = match home {
                Some(home) => home.path,
                None => active(&Live::name(call, MODULE)).await?,
            };
            Ok::<_, HermesError>(given_folder(&home, &new_subpath, &old_name))
        }
    )
    .alone(),
    flow!(home!("get_optional_skills_dir"), |call,
                                             default: Option<
        HermesPath,
    >| async {
        packaged(
            &Live::name(call, MODULE),
            "HERMES_OPTIONAL_SKILLS",
            default,
            "optional-skills",
        )
        .await
    })
    .alone(),
    flow!(home!("get_bundled_skills_dir"), |call,
                                            default: Option<
        HermesPath,
    >| async {
        packaged(
            &Live::name(call, MODULE),
            "HERMES_BUNDLED_SKILLS",
            default,
            "skills",
        )
        .await
    })
    .alone(),
    flow!(home!("get_config_path"), |call| async {
        in_home(&Live::name(call, MODULE), "config.yaml").await
    })
    .alone(),
    flow!(home!("get_skills_dir"), |call| async {
        in_home(&Live::name(call, MODULE), "skills").await
    })
    .alone(),
    flow!(home!("get_env_path"), |call| async {
        in_home(&Live::name(call, MODULE), ".env").await
    })
    .alone(),
    flow!(
        home!("normalize_scope"),
        |call, scope: Option<AnyPath>| async {
            match scope {
                Some(AnyPath(home)) => key_of(&Live::name(call, MODULE), &tidy(&home))
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    )
    .alone(),
    flow!(
        home!("get_managed_system"),
        |call, home: Option<AnyPath>, use_process_env: bool| async {
            manager(
                &Live::name(call, MODULE),
                home.map(|home| home.0),
                use_process_env,
            )
            .await
        }
    )
    .alone(),
    flow!(home!("_container_or_chmod_skipped"), |call| async {
        is_shared(&Live::name(call, MODULE)).await
    })
    .alone(),
    flow!(
        home!("apply_secure_dir_policy"),
        |call, path: AnyPath, home: Option<AnyPath>| async {
            close(&Live::name(call, MODULE), &path.0, home.map(|home| home.0)).await
        }
    )
    .alone(),
    flow!(
        home!("ensure_private_store"),
        |call, path: AnyPath, home: Option<AnyPath>| async {
            let near = Live::name(call, MODULE);
            let is_private = manager(&near, home.map(|home| home.0), true)
                .await?
                .is_none()
                && !is_shared(&near).await?;
            let path = tidy(&path.0);
            let mode = if is_private { 0o700 } else { 0o777 };
            make_one(&path, mode, true, true).map_err(|error| failed(&error, &path))?;
            if !is_private {
                return Ok(-1);
            }
            // A disk that has no rights keeps the ones that it has.
            fs::set_permissions(&path, Permissions::from_mode(0o700)).ok();
            Ok(0o077)
        }
    )
    .alone(),
    flow!(
        home!("get_scratch_dir"),
        |call, home: Option<AnyPath>, prune: bool| async {
            let near = Live::name(call, MODULE);
            let home = match home {
                Some(AnyPath(home)) => tidy(&home),
                None => active(&near).await?,
            };
            scratch(&near, &home, prune).await.map(sent)
        }
    )
    .alone(),
    flow!(
        home!("get_real_home"),
        |call, env: Option<Map<String, Value>>| async {
            real_home(&Live::name(call, MODULE), &env.unwrap_or_default()).await
        }
    )
    .alone(),
    flow!(home!("get_subprocess_home"), |call,
                                         env: Option<
        Map<String, Value>,
    >| async {
        home_for_program(&Live::name(call, MODULE), &env.unwrap_or_default()).await
    })
    .alone(),
    flow!(home!("apply_subprocess_home_env"), |call,
                                               env: Map<
        String,
        Value,
    >| async {
        let (near, target) = (Live::name(call, MODULE), Live::argument(call, "env"));
        let mut env = env;
        let mut set = Vec::new();
        let real = real_home(&near, &env).await?;
        if !real.is_empty() {
            set.push(("HERMES_REAL_HOME", real));
        }
        for (name, value) in &set {
            env.insert((*name).to_owned(), value.clone().into());
        }
        if let Some(home) = home_for_program(&near, &env)
            .await?
            .filter(|home| !home.is_empty())
        {
            env.insert("HOME".to_owned(), home.clone().into());
            set.push(("HOME", home));
        }
        set.extend(scratch_variables(&near, &env).await?);
        for (name, value) in set {
            target.put("", name, value).await?;
        }
        Ok::<_, HermesError>(())
    })
    .alone(),
    flow!(home!("apply_scratch_tmp_env"), |call| async {
        let (near, target) = (Live::name(call, MODULE), Live::argument(call, "env"));
        let env: Value = near.function("builtins:dict", [&target]).await?;
        let env = env.as_object().cloned().unwrap_or_default();
        let set = scratch_variables(&near, &env).await?;
        let is_new = !set.is_empty();
        for (name, value) in set {
            target.put("", name, value).await?;
        }
        Ok::<_, HermesError>(is_new)
    })
    .alone(),
];

fn path_text(value: Value) -> Option<String> {
    let AnyPath(path) = serde_json::from_value(value).ok()?;
    Some(text(&path))
}

/// The error of Python for a step with this file.
pub(crate) fn failed(error: &io::Error, path: &Path) -> HermesError {
    HermesError::os(error).with("filename", text(path))
}

async fn in_home(near: &Live<'_>, name: &str) -> Step<HermesPath> {
    Ok(sent(active(near).await?.join(name)))
}

async fn packaged(
    near: &Live<'_>,
    variable: &str,
    default: Option<HermesPath>,
    name: &str,
) -> Step<HermesPath> {
    let given = word(near, variable).await?;
    Ok(match default {
        _ if !given.is_empty() => sent(path(&given)),
        Some(default) => default,
        None => sent(active(near).await?.join(name)),
    })
}

/// The folder of an older version of Hermes, while it has something in it, or the new one.
pub(crate) fn given_folder(home: &Path, now: &str, before: &str) -> HermesPath {
    let old = home.join(before);
    sent(if has_content(&old) {
        old
    } else {
        path(&text(&home.join(now)))
    })
}

/// The home of the profile that has this path. A profile that is not there must not come back with a new folder.
pub(crate) async fn living(near: &Live<'_>, path: &Path) -> Step<Option<PathBuf>> {
    let home = super::homes::named_home(near, path).await?;
    if let Some(home) = &home
        && (is_deleted(home) || !home.exists())
    {
        let text = format!(
            "Named profile home does not exist: {}. Create the profile explicitly before using it.",
            home.display()
        );
        return Err(HermesError::new("builtins:FileNotFoundError", text));
    }
    Ok(home)
}

/// `path.mkdir(mode, parents, exist_ok)`.
fn make_one(path: &Path, mode: u32, parents: bool, exist_ok: bool) -> io::Result<()> {
    match DirBuilder::new().mode(mode).create(path) {
        Err(error) if error.kind() == ErrorKind::NotFound && parents => {
            if let Some(folder) = path.parent().filter(|folder| *folder != path) {
                // The folders above it get the usual rights.
                make_one(folder, 0o777, true, true)?;
            }
            make_one(path, mode, false, exist_ok)
        }
        Err(_) if exist_ok && path.is_dir() => Ok(()),
        made => made,
    }
}

/// Makes a folder and the ones above it, but never the home of a named profile.
pub(crate) async fn make(near: &Live<'_>, path: &Path) -> Step<()> {
    let home = living(near, path).await?;
    let made = match home {
        // The system reads `..` itself, one folder after the other.
        home if has_parent_part(path) => {
            let landed = without_parent_parts(path);
            if home.as_ref() == Some(&landed) {
                Ok(())
            } else {
                make_through(home.as_deref(), path)
            }
        }
        None => make_one(path, 0o777, true, true),
        Some(home) if home == path => match fs::metadata(&home) {
            Ok(facts) if !facts.is_dir() => Err(io::Error::from_raw_os_error(nix::libc::EEXIST)),
            _ => Ok(()),
        },
        Some(home) => make_below(&home, path),
    };
    made.map_err(|error| failed(&error, path))
}

fn make_below(home: &Path, path: &Path) -> io::Result<()> {
    match (make_one(path, 0o777, false, true), path.parent()) {
        (Err(error), Some(folder)) if error.kind() == ErrorKind::NotFound && folder != home => {
            make_below(home, folder)?;
            make_one(path, 0o777, false, true)
        }
        (made, _) => made,
    }
}

fn make_through(home: Option<&Path>, path: &Path) -> io::Result<()> {
    match (make_one(path, 0o777, false, true), path.parent()) {
        (Err(error), Some(folder))
            if error.kind() == ErrorKind::NotFound && Some(folder) != home && folder != path =>
        {
            make_through(home, folder)?;
            if path.ends_with("..") {
                Ok(())
            } else {
                make_one(path, 0o777, false, true)
            }
        }
        (made, _) => made,
    }
}

/// Whether an old folder still holds something. When nobody can say it, it does.
fn has_content(path: &Path) -> bool {
    match fs::metadata(path) {
        Err(error) => error.kind() != ErrorKind::NotFound,
        Ok(facts) if facts.is_dir() => {
            fs::read_dir(path).map_or(true, |mut files| files.next().is_some())
        }
        Ok(_) => true,
    }
}

/// The package manager that owns this installation. NixOS leaves a file in the home.
pub(crate) async fn manager(
    near: &Live<'_>,
    home: Option<PathBuf>,
    with_environment: bool,
) -> Step<Option<String>> {
    let given = if with_environment {
        word(near, "HERMES_MANAGED").await?.to_lowercase()
    } else {
        String::new()
    };
    let name = if given.is_empty() {
        let home = match home {
            Some(home) => home,
            None => active(near).await?,
        };
        let file = home.join(".managed");
        if !file.exists() {
            return Ok(None);
        }
        let note = fs::read(file).unwrap_or_default();
        strip(&String::from_utf8_lossy(&note)).to_lowercase()
    } else {
        given
    };
    Ok(match name.as_str() {
        "brew" | "homebrew" | "false" | "0" | "no" | "off" => None,
        "" | "true" | "1" | "yes" => Some("nixos".to_owned()),
        _ => Some(name),
    })
}

/// Whether other programs with another user can need the files: in a container, or when the user says so.
pub(crate) async fn is_shared(near: &Live<'_>) -> Step<bool> {
    for name in ["HERMES_CONTAINER", "HERMES_SKIP_CHMOD"] {
        if var(near, name)
            .await?
            .is_some_and(|value| !value.is_empty())
        {
            return Ok(true);
        }
    }
    has_container(near).await
}

/// The user and the group that a container names for the files of Hermes.
async fn owner(near: &Live<'_>) -> Step<(Option<u32>, Option<u32>)> {
    let number = |text: String| text.parse().ok();
    let user = number(word(near, "HERMES_UID").await?);
    Ok((user, number(word(near, "HERMES_GID").await?)))
}

/// Lets only this user read a folder of the home, or gives it the rights that the user asked for.
pub(crate) async fn close(near: &Live<'_>, path: &Path, home: Option<PathBuf>) -> Step<()> {
    if manager(near, home, true).await?.is_some() {
        return Ok(());
    }
    let wanted = word(near, "HERMES_HOME_MODE").await?;
    let owner = owner(near).await?;
    let is_done = || fs::metadata(path).is_ok_and(|facts| facts.mode() & 0o7777 == 0o700);
    if wanted.is_empty() && owner == (None, None) && is_done() {
        return Ok(());
    }
    if !wanted.is_empty() || !is_shared(near).await? {
        let digits = wanted.trim_start_matches("0o").replace('_', "");
        let mode = u32::from_str_radix(&digits, 8).unwrap_or(0o700);
        // The rights are a wish: a disk can have none.
        fs::set_permissions(path, Permissions::from_mode(mode)).ok();
    }
    if owner != (None, None) {
        // The next start of a container gives all files to this user again.
        chown(path, owner.0, owner.1).ok();
    }
    Ok(())
}

/// The folder for files that Hermes needs for a short time.
async fn scratch(near: &Live<'_>, home: &Path, prune: bool) -> Step<PathBuf> {
    let folder = home.join("cache/scratch");
    if make_one(&folder, 0o777, true, true).is_ok() {
        close(near, &folder, Some(home.to_owned())).await?;
    }
    if prune {
        near.function::<Value>(home!("_prune_scratch_dir_once"), [sent(folder.clone())])
            .await?;
    }
    Ok(folder)
}

const TEMPORARY: [&str; 3] = ["TMPDIR", "TMP", "TEMP"];
const MARK: &str = "HERMES_SCRATCH_DIR";

/// What a program gets as the folder for its temporary files. It is empty when the user chose another one.
async fn scratch_variables(
    near: &Live<'_>,
    env: &Map<String, Value>,
) -> Step<Vec<(&'static str, String)>> {
    let word = |name: &str| env.get(name).and_then(Value::as_str).map_or("", strip);
    let ours = env.get(MARK).and_then(Value::as_str).unwrap_or_default();
    if TEMPORARY
        .iter()
        .any(|name| !word(name).is_empty() && word(name) != ours)
    {
        return Ok(Vec::new());
    }
    let home = match word("HERMES_HOME") {
        "" => of_process(near).await?,
        home => expand(near, home).await?,
    };
    let folder = match except(scratch(near, &home, true).await)? {
        Ok(folder) => text(&folder),
        Err(_) => return Ok(Vec::new()),
    };
    let mut set: Vec<_> = TEMPORARY
        .iter()
        .map(|name| (*name, folder.clone()))
        .collect();
    set.push((MARK, folder));
    Ok(set)
}

/// A variable for the new program, or else one of this program.
async fn given(
    near: &Live<'_>,
    env: &Map<String, Value>,
    name: &str,
    default: &str,
) -> Step<String> {
    if let Some(value) = env.get(name).filter(|value| is_true(value)) {
        return Ok(strip(&str_of(value)).to_owned());
    }
    let value = var(near, name).await?;
    Ok(strip(value.as_deref().unwrap_or(default)).to_owned())
}

/// The path as a text that can be compared.
async fn full(near: &Live<'_>, path: &str) -> Step<String> {
    let path = strip(path);
    if path.is_empty() {
        return Ok(String::new());
    }
    let path = expand_user(near, path).await?;
    let path = std::path::absolute(&path).unwrap_or(path);
    let mut plain = PathBuf::new();
    for part in path.components() {
        if part == std::path::Component::ParentDir {
            plain.pop();
        } else {
            plain.push(part);
        }
    }
    Ok(text(&plain))
}

/// The folder `home` of a profile. A program can use it as its own home.
async fn profile_home(near: &Live<'_>, env: &Map<String, Value>) -> Step<Option<String>> {
    let home = match bound(near).await? {
        Some(home) => home,
        None => match env
            .get("HERMES_HOME")
            .and_then(Value::as_str)
            .filter(|home| !home.is_empty())
        {
            Some(home) => home.to_owned(),
            None => var(near, "HERMES_HOME").await?.unwrap_or_default(),
        },
    };
    if home.is_empty() {
        return Ok(None);
    }
    let home = expand(near, &home).await?.join("home");
    Ok(home.is_dir().then(|| text(&home)))
}

/// The home of the user, also when this program has the home of a profile as `HOME`.
async fn real_home(near: &Live<'_>, env: &Map<String, Value>) -> Step<String> {
    let of_profile = match profile_home(near, env).await? {
        Some(home) => full(near, &home).await?,
        None => String::new(),
    };
    let mut candidates = vec![
        given(near, env, "HERMES_REAL_HOME", "").await?,
        given(near, env, "HOME", "").await?,
    ];
    candidates.extend(account_home().map(|home| text(&home)));
    candidates.push(given(near, env, "USERPROFILE", "").await?);
    let drive = given(near, env, "HOMEDRIVE", "").await?;
    let on_drive = given(near, env, "HOMEPATH", "").await?;
    if !drive.is_empty() && !on_drive.is_empty() {
        candidates.push(if on_drive.starts_with(['\\', '/']) {
            format!("{drive}{on_drive}")
        } else {
            format!("{drive}/{on_drive}")
        });
    }
    candidates.push(text(&expand_user(near, "~").await?));
    let mut seen = HashSet::new();
    for candidate in candidates
        .into_iter()
        .filter(|home| !home.is_empty() && home != "~")
    {
        let key = full(near, &candidate).await?;
        if !key.is_empty() && seen.insert(key.clone()) && key != of_profile {
            return Ok(candidate);
        }
    }
    Ok(text(&temp_dir()))
}

/// What the settings of the profile say about the home of a program: `auto`, `real` or `profile`.
async fn home_mode(near: &Live<'_>, env: &Map<String, Value>) -> Step<String> {
    let policy = near.other("terminal_backends.terminal_scope:get_terminal_scope");
    let bound: Value = match policy.make("", ()).await? {
        Some(policy) => policy.call("get", ["TERMINAL_HOME_MODE"]).await?,
        None => Value::Null,
    };
    let mode = if bound.is_null() {
        given(near, env, "TERMINAL_HOME_MODE", "auto").await?
    } else {
        strip(&str_of(&bound)).to_owned()
    };
    let mode = mode.to_lowercase();
    Ok(match mode.as_str() {
        "" => "auto".to_owned(),
        "isolated" | "profile_home" | "profile-home" => "profile".to_owned(),
        "host" | "user" | "real_home" | "real-home" => "real".to_owned(),
        _ => mode,
    })
}

/// Another `HOME` for a program that Hermes starts, or `None` when it keeps the one that it has.
async fn home_for_program(near: &Live<'_>, env: &Map<String, Value>) -> Step<Option<String>> {
    let of_profile = profile_home(near, env).await?;
    let mode = home_mode(near, env).await?;
    if mode == "profile" {
        return Ok(of_profile);
    }
    let real = real_home(near, env).await?;
    let current = given(near, env, "HOME", "").await?;
    let current_key = full(near, &current).await?;
    let repaired = (full(near, &real).await? != current_key).then_some(real);
    if mode == "real" {
        return Ok(repaired);
    }
    if of_profile.is_some() && is_container(near).await? {
        return Ok(of_profile);
    }
    let is_of_profile = match &of_profile {
        Some(home) => !current.is_empty() && full(near, home).await? == current_key,
        None => false,
    };
    Ok(if current.is_empty() || is_of_profile {
        repaired
    } else {
        None
    })
}
